//! Cosido de capturas solapadas (HU-04, HU-05).
//!
//! Es la mitad difícil de la captura con desplazamiento: tomar varios
//! fotogramas de la misma ventana mientras su contenido se mueve y reconstruir
//! la página entera sin repetir ni perder nada.
//!
//! # Cómo se detecta el desplazamiento
//!
//! Comparar píxel a píxel todas las posiciones posibles de un fotograma dentro
//! de otro cuesta, para 1080p, más de dos mil millones de operaciones por par.
//! En vez de eso se resume **cada fila en un número** y se buscan coincidencias
//! entre las dos listas de números: el problema pasa a ser de un millón de
//! comparaciones de enteros, que es instantáneo.
//!
//! Funciona porque las capturas de pantalla no llevan ruido: dos fotogramas del
//! mismo contenido dan filas idénticas bit a bit. Con fotos o vídeo comprimido
//! haría falta correlación tolerante; aquí sería gastar por nada.
//!
//! # Por qué no todas las filas valen
//!
//! Una fila de un solo color —el margen blanco de un documento— coincide con
//! cualquier otra fila del mismo color, y aceptarla como prueba daría
//! desplazamientos falsos en cuanto la página tuviera márgenes. Solo se cuentan
//! como prueba las filas **informativas**, las que tienen más de un color.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash as _, Hasher as _};

use image::RgbaImage;
use snat_core::Rect;

use crate::error::{CaptureError, Result};
use crate::screenshot::{CaptureSource, Screenshot};

/// Filas informativas que deben coincidir para dar por buen un desplazamiento.
///
/// Con menos, un encabezado repetido bastaría para engañar a la detección.
const MIN_MATCHING_ROWS: usize = 12;

/// Proporción de filas solapadas que deben coincidir.
///
/// No se exige el 100 % porque en el borde del solapamiento suele haber una
/// franja de contenido a medio dibujar, y una barra de desplazamiento que se
/// mueve cambia unos píxeles en cada fila.
const MIN_MATCH_RATIO: f64 = 0.9;

/// Proporción central de la anchura que se usa para identificar cada fila.
///
/// Las barras de desplazamiento viven en los bordes y se mueven a su propio
/// ritmo. Como las firmas de fila son **exactas**, una sola columna que cambie
/// invalida la fila entera: con la barra dentro, ninguna fila coincidiría nunca
/// y la detección fallaría siempre. Ceñirse al centro las deja fuera y conserva
/// de sobra lo que distingue una fila de otra.
///
/// Se descubrió probando contra el Explorador de Windows, donde la barra
/// bastaba para que no se encontrara ningún solapamiento.
const IDENTIFYING_BAND: f64 = 0.7;

/// Franja central de columnas con la que se identifican las filas.
#[must_use]
pub fn identifying_band(width: u32) -> (u32, u32) {
    if width == 0 {
        return (0, 0);
    }

    let band = ((f64::from(width) * IDENTIFYING_BAND).round() as u32).clamp(1, width);
    ((width - band) / 2, band)
}

/// Resumen de un fotograma: una firma por fila.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint {
    /// Firma de cada fila, de arriba abajo.
    hashes: Vec<u64>,
    /// `true` en las filas con más de un color.
    informative: Vec<bool>,
}

impl Fingerprint {
    /// Resume una imagen fila a fila, usando la franja que mejor las identifica.
    ///
    /// No mira la anchura completa a propósito; ver [`identifying_band`].
    #[must_use]
    pub fn of(image: &RgbaImage) -> Self {
        let (left, width) = identifying_band(image.width());
        Self::of_columns(image, left, width)
    }

    /// Resume solo una franja de columnas de cada fila.
    ///
    /// Es lo que permite ignorar el marco de la ventana y fijarse únicamente en
    /// la zona que se desplaza; ver [`detect_viewport`].
    #[must_use]
    pub fn of_columns(image: &RgbaImage, left: u32, width: u32) -> Self {
        let stride = image.width() as usize * 4;

        // Una imagen sin anchura no se resume: se devuelve vacía.
        //
        // No es un caso rebuscado. El recorte a la zona que se desplaza usa un
        // encuadre medido en el **primer** fotograma; si el usuario estrecha la
        // ventana a mitad de una panorámica, `crop_imm` recorta en silencio y
        // puede dejarla en cero de ancho. Con `chunks_exact(0)` eso era un
        // pánico, y en release un pánico cerraba Snat entero sin decir nada.
        //
        // Vacía es además la respuesta correcta: una huella sin filas no casa
        // con ninguna otra, así que el fotograma se descarta y la panoramica
        // sigue con el siguiente.
        if stride == 0 || image.height() == 0 {
            tracing::debug!(
                width = image.width(),
                height = image.height(),
                "imagen sin superficie; no se resume"
            );
            return Self { hashes: Vec::new(), informative: Vec::new() };
        }

        let right = left.saturating_add(width).min(image.width());
        let left = left.min(right);

        let band = (left as usize * 4)..(right as usize * 4);

        let mut hashes = Vec::with_capacity(image.height() as usize);
        let mut informative = Vec::with_capacity(image.height() as usize);

        for full_row in image.as_raw().chunks_exact(stride) {
            let row = &full_row[band.clone()];

            let mut hasher = DefaultHasher::new();
            row.hash(&mut hasher);
            hashes.push(hasher.finish());

            // Una fila es informativa si no es toda del mismo color.
            let first = row.get(..4);
            informative.push(row.chunks_exact(4).any(|pixel| Some(pixel) != first));
        }

        Self { hashes, informative }
    }

    /// Construye una huella a partir de firmas ya calculadas.
    ///
    /// Existe para poder probar la detección sin fabricar imágenes.
    #[must_use]
    pub fn from_parts(hashes: Vec<u64>, informative: Vec<bool>) -> Self {
        Self { hashes, informative }
    }

    /// Número de filas.
    #[must_use]
    pub fn height(&self) -> usize {
        self.hashes.len()
    }

    /// `true` si no hay ninguna fila.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.hashes.is_empty()
    }
}

/// Proporción de píxeles de una fila o columna que deben cambiar para
/// considerarla parte de la zona que se mueve.
///
/// No vale con «algún píxel»: el reloj de una barra de estado o el resaltado
/// bajo el puntero cambian unos pocos y estirarían la zona hasta abarcar la
/// ventana entera.
const MOVING_RATIO: f64 = 0.02;

/// Zona de la ventana que se mueve al desplazar (HU-04).
///
/// Una ventana no se desplaza entera: la lista de archivos del Explorador baja
/// mientras la cinta, la barra lateral y la de estado se quedan quietas. Si se
/// comparan filas completas, ninguna coincide en ningún desplazamiento —cada
/// fila mezcla contenido que se movió con marco que no— y la detección falla
/// justo en el caso que importa.
///
/// Esto lo resuelve deduciendo la zona a partir de dos fotogramas: lo que
/// cambió es el contenido, lo que no, el marco.
///
/// Devuelve `None` si no cambió nada apreciable, que es como decir que la
/// ventana no se movió.
#[must_use]
pub fn detect_viewport(before: &RgbaImage, after: &RgbaImage) -> Option<Rect> {
    let (width, height) = before.dimensions();
    if after.dimensions() != (width, height) || width == 0 || height == 0 {
        return None;
    }

    let mut changed_in_row = vec![0_u32; height as usize];
    let mut changed_in_column = vec![0_u32; width as usize];

    for (x, y, pixel) in before.enumerate_pixels() {
        if pixel != after.get_pixel(x, y) {
            changed_in_row[y as usize] += 1;
            changed_in_column[x as usize] += 1;
        }
    }

    let row_threshold = (f64::from(width) * MOVING_RATIO).ceil() as u32;
    let column_threshold = (f64::from(height) * MOVING_RATIO).ceil() as u32;

    let rows = span(&changed_in_row, row_threshold)?;
    let columns = span(&changed_in_column, column_threshold)?;

    Some(Rect::from_corners(
        columns.0 as i32,
        rows.0 as i32,
        columns.1 as i32 + 1,
        rows.1 as i32 + 1,
    ))
}

/// Primer y último índice cuyo recuento llega al umbral.
fn span(counts: &[u32], threshold: u32) -> Option<(usize, usize)> {
    let first = counts.iter().position(|count| *count >= threshold)?;
    let last = counts.iter().rposition(|count| *count >= threshold)?;
    Some((first, last))
}

/// Cuánto se desplazó el contenido entre dos fotogramas consecutivos.
///
/// Devuelve las filas que el contenido subió: `Some(0)` significa que no se
/// movió nada y `None` que no se encontró un solapamiento en el que confiar,
/// normalmente porque el usuario saltó de golpe a otra parte del documento.
///
/// El desplazamiento elegido es **el menor** que cumple el criterio: si un
/// documento repite un bloque, el solapamiento real es siempre el más cercano.
#[must_use]
pub fn detect_scroll(previous: &Fingerprint, next: &Fingerprint) -> Option<u32> {
    let height = previous.height();
    if height == 0 || next.height() != height {
        return None;
    }

    for shift in 0..height {
        let overlap = height - shift;
        let mut matching = 0_usize;
        let mut informative = 0_usize;

        for row in 0..overlap {
            if !previous.informative[row + shift] {
                continue;
            }
            informative += 1;
            if previous.hashes[row + shift] == next.hashes[row] {
                matching += 1;
            }
        }

        // Un solapamiento sin filas informativas no prueba nada, por muy
        // grande que sea: podría ser todo margen en blanco.
        if informative < MIN_MATCHING_ROWS.min(overlap) {
            continue;
        }

        let ratio = matching as f64 / informative.max(1) as f64;
        if ratio >= MIN_MATCH_RATIO {
            return u32::try_from(shift).ok();
        }
    }

    None
}

/// Une una secuencia de capturas solapadas en una sola imagen (HU-04, HU-05).
///
/// Los fotogramas van en el orden en que se tomaron, desplazándose hacia abajo.
/// Los que no aporten contenido nuevo —porque la página ya no baja más— se
/// descartan, así que llegar al final del documento y seguir capturando no
/// estropea el resultado.
///
/// # Errors
///
/// Devuelve [`CaptureError::EmptyRegion`] si no se pasó ningún fotograma y
/// [`CaptureError::Stitch`] si los fotogramas no tienen todos el mismo tamaño o
/// si dos consecutivos no se solapan.
pub fn stitch(frames: &[RgbaImage]) -> Result<Screenshot> {
    let Some(first) = frames.first() else {
        return Err(CaptureError::EmptyRegion);
    };

    let (width, height) = (first.width(), first.height());
    if width == 0 || height == 0 {
        return Err(CaptureError::EmptyRegion);
    }
    if frames.iter().any(|frame| frame.dimensions() != (width, height)) {
        return Err(CaptureError::Stitch {
            reason: "los fotogramas no tienen todos el mismo tamaño".to_owned(),
        });
    }

    // Cuánto aporta cada fotograma respecto al anterior.
    let mut shifts = Vec::with_capacity(frames.len());
    let mut previous = Fingerprint::of(first);

    for frame in &frames[1..] {
        let next = Fingerprint::of(frame);
        let shift = detect_scroll(&previous, &next).ok_or_else(|| CaptureError::Stitch {
            reason: "dos fotogramas consecutivos no se solapan; \
                     ¿se desplazó demasiado de golpe?"
                .to_owned(),
        })?;

        shifts.push(shift);
        previous = next;
    }

    let total_height = u32::try_from(
        u64::from(height) + shifts.iter().map(|shift| u64::from(*shift)).sum::<u64>(),
    )
    .map_err(|_| CaptureError::Stitch {
        reason: "la página cosida no cabe en una imagen".to_owned(),
    })?;

    let mut canvas = RgbaImage::new(width, total_height);
    image::imageops::replace(&mut canvas, first, 0, 0);

    // Cada fotograma solo aporta sus últimas `shift` filas: el resto ya está.
    let mut top = 0_u32;
    for (frame, shift) in frames[1..].iter().zip(&shifts) {
        top += shift;
        if *shift == 0 {
            continue;
        }

        let fresh = image::imageops::crop_imm(frame, 0, height - shift, width, *shift).to_image();
        image::imageops::replace(&mut canvas, &fresh, 0, i64::from(top + height - shift));
    }

    tracing::info!(
        frames = frames.len(),
        width,
        height = total_height,
        "capturas cosidas en una sola imagen"
    );

    Ok(Screenshot::new(canvas, Rect::new(0, 0, width, total_height), CaptureSource::Scrolling))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Documento sintético alto: cada fila lleva su número codificado en color,
    /// de modo que dos filas distintas nunca son iguales.
    fn document(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_fn(width, height, |x, y| {
            let tint = (y % 251) as u8;
            image::Rgba([tint, (y / 251) as u8, (x % 7) as u8, 255])
        })
    }

    /// Recorta la ventana visible del documento a partir de la fila `top`.
    fn viewport(document: &RgbaImage, top: u32, height: u32) -> RgbaImage {
        image::imageops::crop_imm(document, 0, top, document.width(), height).to_image()
    }

    fn uniform(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_pixel(width, height, image::Rgba([255, 255, 255, 255]))
    }

    // --- Huellas ---

    #[test]
    fn a_fingerprint_has_one_entry_per_row() {
        assert_eq!(Fingerprint::of(&document(40, 25)).height(), 25);
    }

    #[test]
    fn identical_rows_hash_the_same() {
        let first = Fingerprint::of(&uniform(40, 3));
        assert_eq!(first.hashes[0], first.hashes[1]);
    }

    #[test]
    fn different_rows_hash_differently() {
        let print = Fingerprint::of(&document(40, 10));
        assert_ne!(print.hashes[0], print.hashes[1]);
    }

    #[test]
    fn a_single_colour_row_is_not_informative() {
        assert!(!Fingerprint::of(&uniform(40, 2)).informative[0]);
    }

    #[test]
    fn a_row_with_several_colours_is_informative() {
        // El documento sintético varía el azul con la columna.
        assert!(Fingerprint::of(&document(40, 2)).informative[0]);
    }

    // --- Detección del desplazamiento ---

    #[test]
    fn two_identical_frames_report_no_scroll() {
        let frame = Fingerprint::of(&document(40, 100));
        assert_eq!(detect_scroll(&frame, &frame), Some(0));
    }

    #[test]
    fn a_scrolled_frame_reports_how_far_it_moved() {
        let page = document(40, 400);
        let previous = Fingerprint::of(&viewport(&page, 0, 100));
        let next = Fingerprint::of(&viewport(&page, 30, 100));

        assert_eq!(detect_scroll(&previous, &next), Some(30));
    }

    #[test]
    fn a_large_scroll_is_detected_while_something_still_overlaps() {
        let page = document(40, 400);
        let previous = Fingerprint::of(&viewport(&page, 0, 100));
        let next = Fingerprint::of(&viewport(&page, 85, 100));

        assert_eq!(detect_scroll(&previous, &next), Some(85));
    }

    #[test]
    fn frames_that_do_not_overlap_are_refused() {
        let page = document(40, 800);
        let previous = Fingerprint::of(&viewport(&page, 0, 100));
        let next = Fingerprint::of(&viewport(&page, 600, 100));

        assert_eq!(detect_scroll(&previous, &next), None);
    }

    #[test]
    fn blank_frames_prove_nothing() {
        // Todo margen en blanco: cualquier desplazamiento «encajaría».
        let blank = Fingerprint::of(&uniform(40, 100));
        assert_eq!(detect_scroll(&blank, &blank), None);
    }

    #[test]
    fn frames_of_different_heights_are_refused() {
        let short = Fingerprint::of(&document(40, 50));
        let tall = Fingerprint::of(&document(40, 100));

        assert_eq!(detect_scroll(&short, &tall), None);
    }

    #[test]
    fn an_empty_fingerprint_is_refused() {
        let empty = Fingerprint::from_parts(Vec::new(), Vec::new());
        assert!(empty.is_empty());
        assert_eq!(detect_scroll(&empty, &empty), None);
    }

    #[test]
    fn repeated_headers_do_not_fool_the_detector() {
        // El caso de una página con un encabezado fijo cada tanto: la franja
        // repetida coincide en muchos desplazamientos, pero el contenido de
        // alrededor no, y es ese el que manda.
        let page = RgbaImage::from_fn(40, 300, |x, y| {
            if y % 50 < 5 {
                image::Rgba([200, 200, (x % 3) as u8, 255])
            } else {
                image::Rgba([(y % 251) as u8, (y / 251) as u8, (x % 7) as u8, 255])
            }
        });

        let previous = Fingerprint::of(&viewport(&page, 0, 100));
        let next = Fingerprint::of(&viewport(&page, 50, 100));

        assert_eq!(detect_scroll(&previous, &next), Some(50));
    }

    #[test]
    fn perfectly_repeating_content_reports_the_safest_answer() {
        // Un patrón que se repite cada 50 filas visto por una ventana de 100 da
        // dos fotogramas *idénticos*: es imposible saber si se desplazó o no.
        // Decir «no se movió» no inventa contenido; decir «50» lo duplicaría.
        let repeating = RgbaImage::from_fn(40, 200, |x, y| {
            let block = (y % 50) as u8;
            image::Rgba([block, block, (x % 5) as u8, 255])
        });

        let previous = Fingerprint::of(&viewport(&repeating, 0, 100));
        let next = Fingerprint::of(&viewport(&repeating, 50, 100));

        assert_eq!(detect_scroll(&previous, &next), Some(0));
    }

    // --- Franja identificadora ---

    #[test]
    fn the_identifying_band_leaves_both_edges_out() {
        let (left, width) = identifying_band(1000);
        assert!(left > 0, "el borde izquierdo debe quedar fuera");
        assert!(left + width < 1000, "el borde derecho debe quedar fuera");
    }

    #[test]
    fn the_identifying_band_is_centred() {
        let (left, width) = identifying_band(1000);
        assert_eq!(left, 1000 - (left + width));
    }

    #[test]
    fn a_very_narrow_image_still_yields_a_band() {
        assert_eq!(identifying_band(1), (0, 1));
    }

    #[test]
    fn an_empty_image_yields_an_empty_band() {
        assert_eq!(identifying_band(0), (0, 0));
    }

    #[test]
    fn a_moving_scrollbar_no_longer_breaks_the_detection() {
        // El caso real: contenido que baja y una barra en el borde derecho que
        // cambia en todas las filas. Antes de acotar la franja, esto daba `None`.
        let page = document(200, 400);
        let with_bar = |top: u32, thumb: u32| {
            let mut frame = viewport(&page, top, 150);
            for y in 0..150 {
                let lit = y >= thumb && y < thumb + 40;
                let shade = if lit { 250 } else { 40 };
                for x in 196..200 {
                    frame.put_pixel(x, y, image::Rgba([shade, shade, shade, 255]));
                }
            }
            frame
        };

        let previous = Fingerprint::of(&with_bar(0, 0));
        let next = Fingerprint::of(&with_bar(30, 12));

        assert_eq!(detect_scroll(&previous, &next), Some(30));
    }

    // --- Zona desplazable ---

    /// Ventana sintética: marco fijo alrededor y una zona que se desplaza.
    fn window_with_chrome(page: &RgbaImage, top: u32) -> RgbaImage {
        let mut frame = RgbaImage::from_pixel(200, 200, image::Rgba([20, 20, 20, 255]));

        // Marco: 40 px arriba, 30 a la izquierda, 10 abajo. No cambia nunca.
        let content = viewport(page, top, 150);
        image::imageops::replace(&mut frame, &content, 30, 40);
        frame
    }

    #[test]
    fn the_moving_area_is_found_between_the_static_chrome() {
        let page = document(170, 500);
        let viewport_rect =
            detect_viewport(&window_with_chrome(&page, 0), &window_with_chrome(&page, 25)).unwrap();

        assert_eq!(viewport_rect.x, 30);
        assert_eq!(viewport_rect.y, 40);
    }

    #[test]
    fn a_window_that_does_not_move_has_no_moving_area() {
        let page = document(170, 500);
        let still = window_with_chrome(&page, 0);

        assert_eq!(detect_viewport(&still, &still), None);
    }

    #[test]
    fn frames_of_different_sizes_have_no_moving_area() {
        let page = document(170, 500);
        assert_eq!(detect_viewport(&window_with_chrome(&page, 0), &document(50, 50)), None);
    }

    #[test]
    fn a_single_changed_pixel_does_not_count_as_movement() {
        // El reloj de una barra de estado no debe estirar la zona desplazable.
        let page = document(170, 500);
        let mut nudged = window_with_chrome(&page, 0);
        nudged.put_pixel(5, 195, image::Rgba([255, 0, 0, 255]));

        assert_eq!(detect_viewport(&window_with_chrome(&page, 0), &nudged), None);
    }

    // --- Cosido ---

    #[test]
    fn stitching_nothing_is_refused() {
        assert!(matches!(stitch(&[]), Err(CaptureError::EmptyRegion)));
    }

    #[test]
    fn stitching_one_frame_returns_it_unchanged() {
        let only = document(40, 60);
        let stitched = stitch(std::slice::from_ref(&only)).unwrap();

        assert_eq!(stitched.image().as_raw(), only.as_raw());
    }

    #[test]
    fn frames_of_different_sizes_are_refused() {
        let err = stitch(&[document(40, 60), document(50, 60)]).unwrap_err();
        assert!(matches!(err, CaptureError::Stitch { .. }));
    }

    #[test]
    fn frames_that_do_not_overlap_cannot_be_stitched() {
        let page = document(40, 900);
        let frames = [viewport(&page, 0, 100), viewport(&page, 700, 100)];

        assert!(matches!(stitch(&frames), Err(CaptureError::Stitch { .. })));
    }

    /// La prueba que de verdad importa: trocear un documento en ventanas
    /// solapadas y volver a montarlo debe devolver el documento original.
    #[test]
    fn a_sliced_document_is_rebuilt_exactly() {
        let page = document(60, 500);
        let (window, step) = (120_u32, 80_u32);

        let frames: Vec<RgbaImage> = (0..)
            .map(|n| n * step)
            .take_while(|top| top + window <= 500)
            .map(|top| viewport(&page, top, window))
            .collect();

        let stitched = stitch(&frames).unwrap();
        let covered = frames.len() as u32 * step - step + window;

        assert_eq!(stitched.height(), covered);
        assert_eq!(
            stitched.image().as_raw(),
            viewport(&page, 0, covered).as_raw(),
            "lo cosido no coincide con el documento original"
        );
    }

    #[test]
    fn a_document_rebuilt_from_tiny_steps_is_still_exact() {
        // Solapamiento grande: el caso de una rueda de ratón que avanza poco.
        let page = document(60, 300);
        let frames: Vec<RgbaImage> = (0..10).map(|n| viewport(&page, n * 10, 150)).collect();

        let stitched = stitch(&frames).unwrap();

        assert_eq!(stitched.height(), 240);
        assert_eq!(stitched.image().as_raw(), viewport(&page, 0, 240).as_raw());
    }

    #[test]
    fn frames_that_add_nothing_are_absorbed() {
        // Llegar al final de la página y seguir capturando: los últimos
        // fotogramas son idénticos y no deben alargar el resultado.
        let page = document(60, 300);
        let frames = [
            viewport(&page, 0, 100),
            viewport(&page, 50, 100),
            viewport(&page, 50, 100),
            viewport(&page, 50, 100),
        ];

        let stitched = stitch(&frames).unwrap();

        assert_eq!(stitched.height(), 150);
        assert_eq!(stitched.image().as_raw(), viewport(&page, 0, 150).as_raw());
    }

    #[test]
    fn a_stitched_capture_is_labelled_as_scrolling() {
        let page = document(40, 200);
        let frames = [viewport(&page, 0, 100), viewport(&page, 40, 100)];

        assert_eq!(*stitch(&frames).unwrap().source(), CaptureSource::Scrolling);
    }

    #[test]
    fn a_stitched_capture_starts_at_the_origin() {
        let page = document(40, 200);
        let frames = [viewport(&page, 0, 100), viewport(&page, 40, 100)];

        assert_eq!(stitch(&frames).unwrap().bounds(), Rect::new(0, 0, 40, 140));
    }

    #[test]
    fn una_imagen_sin_anchura_no_cierra_el_programa() {
        // Pasaba de verdad: el recorte a la zona que se desplaza usa el encuadre
        // del primer fotograma, y estrechar la ventana a mitad de una
        // panorámica dejaba un recorte de cero de ancho. `chunks_exact(0)` es un
        // pánico, y en release un pánico cerraba Snat sin decir nada.
        let vacia = RgbaImage::new(0, 40);

        let huella = Fingerprint::of(&vacia);

        assert_eq!(huella.height(), 0, "una imagen sin anchura no tiene filas que resumir");
    }

    #[test]
    fn una_imagen_sin_altura_tampoco() {
        let vacia = RgbaImage::new(40, 0);

        assert_eq!(Fingerprint::of(&vacia).height(), 0);
    }

    #[test]
    fn una_huella_vacia_no_casa_con_nada() {
        // Es lo que hace que el fotograma se descarte y la panorámica siga con
        // el siguiente, en vez de coserlo mal.
        let vacia = Fingerprint::of(&RgbaImage::new(0, 40));
        let normal = Fingerprint::of(&RgbaImage::from_pixel(20, 20, image::Rgba([1, 2, 3, 255])));

        assert!(detect_scroll(&vacia, &normal).is_none());
        assert!(detect_scroll(&normal, &vacia).is_none());
    }
}
