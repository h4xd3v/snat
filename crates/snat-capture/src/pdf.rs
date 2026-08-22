//! Exportación a PDF, de una o varias páginas (HU-29).
//!
//! # Por qué se escribe el PDF a mano
//!
//! Un PDF con imágenes es un subconjunto diminuto del formato: un catálogo, una
//! lista de páginas y, por página, una imagen y tres órdenes de dibujo. Las
//! bibliotecas generales traen composición de texto, silabación y HTML, que aquí
//! no se usarían ni una vez.
//!
//! El resultado son unas pocas decenas de líneas cuyo contenido byte a byte se
//! entiende y se puede comprobar, en vez de una dependencia grande de la que se
//! aprovecharía el 1 %.
//!
//! # Cómo se traducen los píxeles a la página
//!
//! Un PDF mide en puntos, que son 1/72 de pulgada. Una captura no lleva densidad
//! propia, así que hay que elegir una: se toman **96 píxeles por pulgada**, la
//! densidad lógica de Windows. Así una captura de 1920 px de ancho sale en una
//! página de 1440 pt y el visor la reduce al imprimir, en vez de recortarla.
//!
//! # Lo que se pierde
//!
//! El PDF pinta en `DeviceRGB`, que no tiene canal alfa. Las zonas transparentes
//! se componen sobre blanco, que es el color del papel.

use std::io::Write as _;
use std::path::Path;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use image::RgbaImage;

use crate::error::{CaptureError, Result};
use crate::screenshot::Screenshot;

/// Píxeles por pulgada con los que se interpreta una captura al maquetarla.
const PIXELS_PER_INCH: f64 = 96.0;

/// Puntos por pulgada del formato PDF. No es configurable: lo fija el estándar.
const POINTS_PER_INCH: f64 = 72.0;

/// Objetos que ocupa cada página: la página, su contenido y su imagen.
const OBJECTS_PER_PAGE: usize = 3;

/// Medida de la página, en puntos, para un tamaño en píxeles.
#[must_use]
pub fn points_for(pixels: u32) -> f64 {
    f64::from(pixels) * POINTS_PER_INCH / PIXELS_PER_INCH
}

/// Escribe varias capturas como un PDF, una por página (HU-29).
///
/// El orden de las páginas es el de la lista.
///
/// # Errors
///
/// Devuelve [`CaptureError::EmptyRegion`] si no se pasó ninguna página o alguna
/// no tiene píxeles, y [`CaptureError::Io`] si el archivo no se puede escribir.
pub fn write(pages: &[&Screenshot], path: &Path) -> Result<()> {
    let bytes = encode(pages)?;

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| CaptureError::io(parent, source))?;
    }
    std::fs::write(path, bytes).map_err(|source| CaptureError::io(path, source))?;

    tracing::info!(path = %path.display(), pages = pages.len(), "PDF escrito");
    Ok(())
}

/// Genera el PDF en memoria.
///
/// # Errors
///
/// Devuelve [`CaptureError::EmptyRegion`] si no hay páginas o alguna está vacía.
pub fn encode(pages: &[&Screenshot]) -> Result<Vec<u8>> {
    if pages.is_empty() {
        return Err(CaptureError::EmptyRegion);
    }
    if pages.iter().any(|page| page.width() == 0 || page.height() == 0) {
        return Err(CaptureError::EmptyRegion);
    }

    let mut out = Vec::new();
    // Dónde empieza cada objeto, para la tabla de referencias cruzadas. La
    // posición 0 es el objeto libre que todo PDF declara y no se usa.
    let mut offsets: Vec<usize> = vec![0];

    out.extend_from_slice(b"%PDF-1.7\n");
    // Un comentario con bytes altos avisa a las herramientas de que el archivo
    // es binario y no deben convertirle los finales de línea.
    out.extend_from_slice(b"%\xE2\xE3\xCF\xD3\n");

    let page_ids: Vec<usize> = (0..pages.len()).map(|index| 3 + index * OBJECTS_PER_PAGE).collect();

    // --- 1: catálogo ---
    offsets.push(out.len());
    out.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    // --- 2: lista de páginas ---
    offsets.push(out.len());
    let kids: Vec<String> = page_ids.iter().map(|id| format!("{id} 0 R")).collect();
    write!(
        out,
        "2 0 obj\n<< /Type /Pages /Kids [{}] /Count {} >>\nendobj\n",
        kids.join(" "),
        pages.len()
    )
    .map_err(memory_error)?;

    for (index, page) in pages.iter().enumerate() {
        let page_id = page_ids[index];
        let content_id = page_id + 1;
        let image_id = page_id + 2;

        let (width, height) = (page.width(), page.height());
        let (page_width, page_height) = (points_for(width), points_for(height));

        // --- Página ---
        offsets.push(out.len());
        write!(
            out,
            "{page_id} 0 obj\n<< /Type /Page /Parent 2 0 R \
             /MediaBox [0 0 {page_width:.2} {page_height:.2}] \
             /Resources << /XObject << /Im0 {image_id} 0 R >> >> \
             /Contents {content_id} 0 R >>\nendobj\n"
        )
        .map_err(memory_error)?;

        // --- Contenido: estira la imagen hasta ocupar la página ---
        //
        // `cm` fija la matriz de transformación. Una imagen se dibuja siempre en
        // un cuadrado de lado uno, así que la escala *es* el tamaño de la página.
        let content = format!("q\n{page_width:.2} 0 0 {page_height:.2} 0 0 cm\n/Im0 Do\nQ\n");
        offsets.push(out.len());
        write!(out, "{content_id} 0 obj\n<< /Length {} >>\nstream\n", content.len())
            .map_err(memory_error)?;
        out.extend_from_slice(content.as_bytes());
        out.extend_from_slice(b"endstream\nendobj\n");

        // --- Imagen ---
        let rgb = flatten_onto_white(page.image());
        let compressed = deflate(&rgb)?;

        offsets.push(out.len());
        write!(
            out,
            "{image_id} 0 obj\n<< /Type /XObject /Subtype /Image \
             /Width {width} /Height {height} /ColorSpace /DeviceRGB \
             /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
            compressed.len()
        )
        .map_err(memory_error)?;
        out.extend_from_slice(&compressed);
        out.extend_from_slice(b"\nendstream\nendobj\n");
    }

    // --- Tabla de referencias cruzadas ---
    //
    // Cada entrada mide exactamente veinte bytes, relleno incluido: los lectores
    // saltan a una entrada multiplicando, no buscando.
    let xref_at = out.len();
    let total = offsets.len();

    write!(out, "xref\n0 {total}\n").map_err(memory_error)?;
    out.extend_from_slice(b"0000000000 65535 f \n");
    for offset in offsets.iter().skip(1) {
        // El salto que emite `writeln!` es siempre simple, nunca el doble de
        // Windows, de modo que la entrada conserva los veinte bytes exactos que
        // exige el formato: diez dígitos, espacio, cinco dígitos, espacio, la
        // letra ene, espacio y el salto.
        writeln!(out, "{offset:010} 00000 n ").map_err(memory_error)?;
    }

    write!(out, "trailer\n<< /Size {total} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
        .map_err(memory_error)?;

    Ok(out)
}

/// Compone la imagen sobre blanco y devuelve RGB sin canal alfa.
///
/// El papel es blanco, así que es el fondo que menos sorprende. Sin componer,
/// las zonas transparentes saldrían del color que hubiera bajo el alfa, que en
/// una captura suele ser negro.
fn flatten_onto_white(image: &RgbaImage) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(image.as_raw().len() / 4 * 3);

    for pixel in image.as_raw().chunks_exact(4) {
        let alpha = u32::from(pixel[3]);
        let inverse = 255 - alpha;

        for channel in &pixel[..3] {
            let over_paper = (u32::from(*channel) * alpha + 255 * inverse) / 255;
            rgb.push(over_paper as u8);
        }
    }

    rgb
}

/// Comprime con zlib, que es lo que espera el filtro `FlateDecode`.
fn deflate(data: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data).map_err(memory_error)?;
    encoder.finish().map_err(memory_error)
}

/// Envuelve un fallo de escritura en memoria, que no debería ocurrir nunca.
fn memory_error(source: std::io::Error) -> CaptureError {
    CaptureError::io("<pdf en memoria>", source)
}

#[cfg(test)]
mod tests {
    use flate2::read::ZlibDecoder;
    use snat_core::Rect;
    use std::io::Read as _;

    use super::*;
    use crate::screenshot::CaptureSource;

    fn page(width: u32, height: u32, colour: [u8; 4]) -> Screenshot {
        let pixels = RgbaImage::from_pixel(width, height, image::Rgba(colour));
        Screenshot::new(pixels, Rect::new(0, 0, width, height), CaptureSource::Region)
    }

    fn text_of(pdf: &[u8]) -> String {
        String::from_utf8_lossy(pdf).into_owned()
    }

    // --- Medidas ---

    #[test]
    fn ninety_six_pixels_make_an_inch() {
        assert!((points_for(96) - 72.0).abs() < 0.001);
    }

    #[test]
    fn a_full_hd_width_becomes_a_wide_page() {
        assert!((points_for(1920) - 1440.0).abs() < 0.001);
    }

    // --- Estructura ---

    #[test]
    fn a_pdf_with_no_pages_is_refused() {
        assert!(matches!(encode(&[]), Err(CaptureError::EmptyRegion)));
    }

    #[test]
    fn a_page_without_pixels_is_refused() {
        let empty =
            Screenshot::new(RgbaImage::new(0, 0), Rect::new(0, 0, 0, 0), CaptureSource::Region);
        assert!(matches!(encode(&[&empty]), Err(CaptureError::EmptyRegion)));
    }

    #[test]
    fn a_pdf_declares_its_version() {
        let pdf = encode(&[&page(8, 8, [255, 0, 0, 255])]).unwrap();
        assert_eq!(&pdf[..8], b"%PDF-1.7");
    }

    #[test]
    fn a_pdf_ends_where_readers_expect() {
        // Los lectores buscan `%%EOF` desde el final; sin él no abren el archivo.
        let pdf = encode(&[&page(8, 8, [255, 0, 0, 255])]).unwrap();
        assert!(text_of(&pdf).trim_end().ends_with("%%EOF"));
    }

    #[test]
    fn one_capture_makes_one_page() {
        let pdf = encode(&[&page(8, 8, [255, 0, 0, 255])]).unwrap();
        assert!(text_of(&pdf).contains("/Count 1"));
    }

    #[test]
    fn several_captures_make_several_pages() {
        let first = page(8, 8, [255, 0, 0, 255]);
        let second = page(8, 8, [0, 255, 0, 255]);
        let third = page(8, 8, [0, 0, 255, 255]);

        let text = text_of(&encode(&[&first, &second, &third]).unwrap());

        assert!(text.contains("/Count 3"));
        assert!(text.contains("/Kids [3 0 R 6 0 R 9 0 R]"), "hijos inesperados");
    }

    #[test]
    fn the_page_is_the_size_of_the_capture() {
        let pdf = encode(&[&page(192, 96, [255, 0, 0, 255])]).unwrap();
        // 192 px y 96 px a 96 ppp son 144 pt y 72 pt.
        assert!(text_of(&pdf).contains("/MediaBox [0 0 144.00 72.00]"));
    }

    #[test]
    fn each_page_keeps_its_own_size() {
        let wide = page(192, 96, [255, 0, 0, 255]);
        let tall = page(96, 192, [0, 255, 0, 255]);

        let text = text_of(&encode(&[&wide, &tall]).unwrap());

        assert!(text.contains("/MediaBox [0 0 144.00 72.00]"), "falta la apaisada");
        assert!(text.contains("/MediaBox [0 0 72.00 144.00]"), "falta la vertical");
    }

    /// Posición de la primera aparición de una secuencia de bytes.
    ///
    /// Las búsquedas van sobre bytes y no sobre texto a propósito: el flujo de
    /// la imagen es binario, y convertirlo a `String` con reemplazos desplaza
    /// las posiciones —tres bytes por cada secuencia inválida— con lo que los
    /// desplazamientos del PDF dejarían de cuadrar. Fue exactamente lo que
    /// rompió la primera versión de estas pruebas.
    fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack.windows(needle.len()).position(|window| window == needle)
    }

    /// Entradas de la tabla de referencias cruzadas, en bruto.
    fn cross_references(pdf: &[u8]) -> Vec<&[u8]> {
        let table = find(pdf, b"\nxref\n").expect("falta la tabla") + 6;
        let after_count =
            table + find(&pdf[table..], b"\n").expect("tabla sin cabecera de recuento") + 1;

        pdf[after_count..].chunks_exact(20).take_while(|entry| entry.ends_with(b" \n")).collect()
    }

    /// La prueba que de verdad valida el archivo: cada desplazamiento de la
    /// tabla tiene que caer justo en la cabecera de su objeto. Si uno está mal,
    /// el PDF abre en unos lectores y en otros no, que es el peor fallo posible.
    #[test]
    fn every_cross_reference_points_at_its_object() {
        let first = page(16, 9, [255, 0, 0, 255]);
        let second = page(9, 16, [0, 255, 0, 255]);
        let pdf = encode(&[&first, &second]).unwrap();

        let entries = cross_references(&pdf);

        // La entrada libre, más el catálogo, la lista y tres objetos por página.
        assert_eq!(entries.len(), 1 + 2 + 2 * OBJECTS_PER_PAGE);

        for (number, entry) in entries.iter().enumerate().skip(1) {
            let offset: usize = std::str::from_utf8(&entry[..10])
                .ok()
                .and_then(|digits| digits.parse().ok())
                .expect("desplazamiento ilegible");

            let header = format!("{number} 0 obj");
            assert!(
                pdf[offset..].starts_with(header.as_bytes()),
                "el objeto {number} dice estar en {offset}, pero ahí pone «{}»",
                String::from_utf8_lossy(&pdf[offset..(offset + 16).min(pdf.len())])
            );
        }
    }

    #[test]
    fn the_free_entry_opens_the_table() {
        // El objeto 0 es siempre la cabeza de la lista de libres. Sin él la
        // numeración se desplaza y todo lo demás apunta a un objeto de menos.
        let pdf = encode(&[&page(8, 8, [255, 0, 0, 255])]).unwrap();
        assert_eq!(cross_references(&pdf)[0], b"0000000000 65535 f \n");
    }

    #[test]
    fn the_table_is_where_the_trailer_says() {
        let pdf = encode(&[&page(8, 8, [255, 0, 0, 255])]).unwrap();

        let marker = find(&pdf, b"startxref\n").expect("falta startxref") + 10;
        let end = marker + find(&pdf[marker..], b"\n").expect("startxref sin cerrar");
        let declared: usize = std::str::from_utf8(&pdf[marker..end])
            .ok()
            .and_then(|digits| digits.trim().parse().ok())
            .expect("startxref ilegible");

        assert!(pdf[declared..].starts_with(b"xref"), "startxref no apunta a la tabla");
    }

    // --- Píxeles ---

    /// Extrae y descomprime el flujo de la primera imagen del PDF.
    fn first_image_stream(pdf: &[u8]) -> Vec<u8> {
        let marker = b"/Subtype /Image";
        let at = pdf.windows(marker.len()).position(|w| w == marker).expect("no hay imagen");

        let opens = pdf[at..].windows(7).position(|w| w == b"stream\n").expect("no hay flujo");
        let start = at + opens + 7;
        let end = start
            + pdf[start..].windows(9).position(|w| w == b"endstream").expect("flujo sin cerrar");

        let mut raw = Vec::new();
        ZlibDecoder::new(&pdf[start..end - 1]).read_to_end(&mut raw).expect("zlib ilegible");
        raw
    }

    #[test]
    fn the_embedded_pixels_are_the_capture() {
        let pdf = encode(&[&page(4, 3, [230, 57, 70, 255])]).unwrap();
        let rgb = first_image_stream(&pdf);

        assert_eq!(rgb.len(), 4 * 3 * 3, "esperaba RGB sin alfa");
        assert_eq!(&rgb[..3], &[230, 57, 70]);
    }

    #[test]
    fn transparent_areas_land_on_white_paper() {
        let mut pixels = RgbaImage::from_pixel(2, 1, image::Rgba([0, 0, 0, 0]));
        pixels.put_pixel(1, 0, image::Rgba([0, 0, 0, 255]));
        let shot = Screenshot::new(pixels, Rect::new(0, 0, 2, 1), CaptureSource::Region);

        let rgb = first_image_stream(&encode(&[&shot]).unwrap());

        assert_eq!(&rgb[..3], &[255, 255, 255], "lo transparente debería ser papel");
        assert_eq!(&rgb[3..6], &[0, 0, 0], "lo opaco debería seguir negro");
    }

    #[test]
    fn a_half_transparent_pixel_is_mixed_with_the_paper() {
        let pixels = RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 128]));
        let shot = Screenshot::new(pixels, Rect::new(0, 0, 1, 1), CaptureSource::Region);

        let rgb = first_image_stream(&encode(&[&shot]).unwrap());

        // Negro al 50 % sobre blanco da un gris medio.
        assert!((120..=135).contains(&rgb[0]), "gris inesperado: {}", rgb[0]);
    }

    #[test]
    fn writing_a_pdf_creates_its_folder() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("informes").join("captura.pdf");

        write(&[&page(8, 8, [255, 0, 0, 255])], &path).unwrap();

        assert!(path.is_file());
    }
}
