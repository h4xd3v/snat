//! La imagen resultante de una captura y su codificación a disco.

use std::io::Cursor;
use std::path::Path;

use chrono::{DateTime, Local};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::webp::WebPEncoder;
use image::{ExtendedColorType, ImageFormat as EncoderFormat, RgbaImage, imageops};
use snat_core::{ImageFormat, Rect};

use crate::error::{CaptureError, Result};

/// De dónde salió una captura. Sirve para nombrar el archivo y para la biblioteca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureSource {
    /// Un monitor concreto.
    Monitor {
        /// Identificador del monitor.
        id: u32,
        /// Nombre legible del monitor.
        name: String,
    },
    /// Todos los monitores compuestos en una sola imagen.
    VirtualDesktop,
    /// Una región arbitraria del escritorio.
    Region,
    /// Una ventana concreta.
    Window {
        /// Identificador de la ventana.
        id: u32,
        /// Nombre de la aplicación propietaria.
        app: String,
    },
    /// Una captura que pasó por el editor y trae anotaciones (HU-15).
    Edited,
    /// Varias capturas cosidas siguiendo el desplazamiento (HU-04, HU-05).
    Scrolling,
    /// Varias capturas puestas juntas en un mismo lienzo (HU-21).
    Combined,
    /// Una imagen que Snat no capturó: la trajo el usuario desde el disco.
    ///
    /// Va aparte de las demás porque no lo es: no hay monitor, ni ventana, ni
    /// región. Reutilizar `Region` o `Edited` para colarla haría que la galería
    /// dijera de dónde salió una imagen que no salió de ahí.
    Imported,
    /// Una imagen fabricada a partir de código, no capturada (HU-39).
    ///
    /// Va aparte por lo mismo que [`Self::Imported`]: no hay monitor, ni
    /// ventana, ni región de la que venga. Y además su etiqueta es lo que la
    /// galería enseña como origen, así que llamarla «Editada» o «Importada»
    /// sería decir que salió de un sitio del que no salió.
    Code,
}

impl CaptureSource {
    /// Etiqueta legible, apta para la plantilla `{app}` del nombre de archivo.
    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Self::Monitor { name, .. } => name,
            Self::VirtualDesktop => "Escritorio",
            Self::Region => "Región",
            Self::Window { app, .. } => app,
            Self::Edited => "Edición",
            Self::Scrolling => "Página",
            Self::Combined => "Combinada",
            Self::Imported => "Importada",
            Self::Code => "Código",
        }
    }
}

/// Una captura ya en memoria, con sus metadatos.
#[derive(Debug, Clone)]
pub struct Screenshot {
    image: RgbaImage,
    bounds: Rect,
    source: CaptureSource,
    captured_at: DateTime<Local>,
}

impl Screenshot {
    /// Envuelve una imagen recién capturada.
    #[must_use]
    pub fn new(image: RgbaImage, bounds: Rect, source: CaptureSource) -> Self {
        Self { image, bounds, source, captured_at: Local::now() }
    }

    /// Anchura en píxeles de la imagen capturada.
    ///
    /// Puede diferir de `bounds.width` cuando el monitor tiene escalado de Windows.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.image.width()
    }

    /// Altura en píxeles de la imagen capturada.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.image.height()
    }

    /// Posición y tamaño de la captura en el escritorio virtual.
    #[must_use]
    pub const fn bounds(&self) -> Rect {
        self.bounds
    }

    /// Origen de la captura.
    #[must_use]
    pub const fn source(&self) -> &CaptureSource {
        &self.source
    }

    /// Instante en que se tomó.
    #[must_use]
    pub const fn captured_at(&self) -> DateTime<Local> {
        self.captured_at
    }

    /// Píxeles en RGBA de 8 bits por canal.
    #[must_use]
    pub const fn image(&self) -> &RgbaImage {
        &self.image
    }

    /// Reconstruye una captura a partir de un PNG codificado.
    ///
    /// Es la vuelta del editor: el lienzo del WebView aplana la imagen con sus
    /// anotaciones y devuelve un PNG que aquí vuelve a ser una [`Screenshot`],
    /// de modo que la entrega —guardar, portapapeles, conversión de formato— es
    /// exactamente la misma que la de una captura recién tomada.
    ///
    /// Los límites se declaran en el origen porque una imagen editada ya no
    /// corresponde a ninguna posición del escritorio.
    ///
    /// # Errors
    ///
    /// Devuelve [`CaptureError::Decode`] si los bytes no son un PNG legible.
    pub fn from_png(bytes: &[u8], source: CaptureSource) -> Result<Self> {
        let decoded = image::load_from_memory_with_format(bytes, EncoderFormat::Png)
            .map_err(CaptureError::Decode)?;

        let image = decoded.into_rgba8();
        let bounds = Rect::new(0, 0, image.width(), image.height());
        Ok(Self::new(image, bounds, source))
    }

    /// Medidas de una imagen del disco, sin decodificarla entera.
    ///
    /// Lee solo la cabecera. Es lo que hace falta para listar una carpeta de
    /// logos o de capturas: decodificar cada archivo completo para enseñar «800
    /// × 600» sería pagar megas de trabajo por un par de números.
    ///
    /// # Errors
    ///
    /// Devuelve [`CaptureError::Decode`] si el archivo no es una imagen que se
    /// reconozca.
    pub fn dimensions_of(path: &Path) -> Result<(u32, u32)> {
        image::image_dimensions(path).map_err(CaptureError::Decode)
    }

    /// Carga una captura ya guardada en disco.
    ///
    /// El formato se deduce del contenido y no de la extensión, para que un PNG
    /// llamado `.jpg` —cosa que pasa— se abra igual. Los límites se declaran en
    /// el origen: un archivo no sabe de qué parte del escritorio salió.
    ///
    /// # Errors
    ///
    /// Devuelve [`CaptureError::Io`] si el archivo no se puede leer y
    /// [`CaptureError::Decode`] si no es una imagen reconocible.
    pub fn from_file(path: &Path, source: CaptureSource) -> Result<Self> {
        let bytes = std::fs::read(path).map_err(|err| CaptureError::io(path, err))?;

        let decoded = image::load_from_memory(&bytes).map_err(CaptureError::Decode)?;
        let image = decoded.into_rgba8();
        let bounds = Rect::new(0, 0, image.width(), image.height());

        Ok(Self::new(image, bounds, source))
    }

    /// Píxeles modificables, para componer encima de la captura.
    ///
    /// Lo usa el puntero del ratón (ver [`crate::cursor`]); las anotaciones del
    /// editor no pasan por aquí, porque son no destructivas y viven en el canvas.
    pub const fn image_mut(&mut self) -> &mut RgbaImage {
        &mut self.image
    }

    /// Versión reducida de la captura para la galería (HU-25).
    ///
    /// El lado mayor pasa a medir `max_side` y el otro se ajusta manteniendo la
    /// proporción. Una captura que ya sea más pequeña se devuelve tal cual: no
    /// tiene sentido ampliarla para luego mostrarla reducida.
    ///
    /// Se usa un filtro triangular en vez de uno de mayor calidad porque una
    /// miniatura de 320 px no llega a lucirlo y sí se nota el tiempo: esto corre
    /// después de cada captura.
    #[must_use]
    pub fn thumbnail(&self, max_side: u32) -> Self {
        let (width, height) = (self.image.width(), self.image.height());
        let longest = width.max(height);

        if max_side == 0 || longest <= max_side {
            return self.clone();
        }

        // El redondeo puede dar cero en imágenes muy alargadas; una imagen de
        // cero píxeles no se puede codificar.
        let scale = f64::from(max_side) / f64::from(longest);
        let scaled = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);

        let resized = imageops::resize(
            &self.image,
            scaled(width),
            scaled(height),
            imageops::FilterType::Triangle,
        );

        Self {
            image: resized,
            bounds: self.bounds,
            source: self.source.clone(),
            captured_at: self.captured_at,
        }
    }

    /// Consume la captura y devuelve solo los píxeles.
    #[must_use]
    pub fn into_image(self) -> RgbaImage {
        self.image
    }

    /// Codifica la imagen al formato indicado.
    ///
    /// `jpeg_quality` va de 1 a 100 y solo se usa con [`ImageFormat::Jpeg`]; los
    /// valores fuera de rango se recortan en lugar de fallar, porque la
    /// validación de la configuración ya ocurrió antes.
    ///
    /// # Errors
    ///
    /// Devuelve [`CaptureError::UnsupportedFormat`] para formatos sin codificador
    /// y [`CaptureError::Encode`] si la codificación falla.
    pub fn encode(&self, format: ImageFormat, jpeg_quality: u8) -> Result<Vec<u8>> {
        let mut buffer = Cursor::new(Vec::new());

        match format {
            ImageFormat::Png => self.image.write_to(&mut buffer, EncoderFormat::Png)?,
            ImageFormat::Bmp => self.image.write_to(&mut buffer, EncoderFormat::Bmp)?,
            ImageFormat::Jpeg => {
                // JPEG no tiene canal alfa: hay que aplanar a RGB antes de codificar.
                let rgb = image::DynamicImage::ImageRgba8(self.image.clone()).into_rgb8();
                let quality = jpeg_quality.clamp(1, 100);
                JpegEncoder::new_with_quality(&mut buffer, quality).encode_image(&rgb)?;
            }
            ImageFormat::Webp => {
                // El codificador de `image` es solo sin pérdida (VP8L), así que
                // `jpeg_quality` no pinta nada aquí. Para capturas es lo que se
                // quiere: el texto no se ensucia y aun así pesa menos que PNG.
                // La variante con pérdida exigiría libwebp en C.
                WebPEncoder::new_lossless(&mut buffer).encode(
                    self.image.as_raw(),
                    self.image.width(),
                    self.image.height(),
                    ExtendedColorType::Rgba8,
                )?;
            }
        }

        Ok(buffer.into_inner())
    }

    /// Guarda la captura en disco, creando el directorio padre si hace falta.
    ///
    /// # Errors
    ///
    /// Igual que [`Screenshot::encode`], más [`CaptureError::Io`] si la escritura falla.
    pub fn save_to(&self, path: &Path, format: ImageFormat, jpeg_quality: u8) -> Result<()> {
        let bytes = self.encode(format, jpeg_quality)?;

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| CaptureError::io(parent, source))?;
        }
        std::fs::write(path, bytes).map_err(|source| CaptureError::io(path, source))?;

        tracing::info!(path = %path.display(), "captura guardada");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(width: u32, height: u32) -> Screenshot {
        let image = RgbaImage::from_pixel(width, height, image::Rgba([230, 57, 70, 255]));
        Screenshot::new(image, Rect::new(0, 0, width, height), CaptureSource::Region)
    }

    #[test]
    fn dimensions_come_from_the_image() {
        let shot = sample(320, 240);
        assert_eq!((shot.width(), shot.height()), (320, 240));
    }

    #[test]
    fn monitor_source_is_labelled_with_its_name() {
        let source = CaptureSource::Monitor { id: 1, name: "DELL U2720Q".to_owned() };
        assert_eq!(source.label(), "DELL U2720Q");
    }

    #[test]
    fn png_encoding_starts_with_the_png_signature() {
        let bytes = sample(4, 4).encode(ImageFormat::Png, 90).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn jpeg_encoding_starts_with_the_jfif_marker() {
        let bytes = sample(8, 8).encode(ImageFormat::Jpeg, 90).unwrap();
        assert_eq!(&bytes[..2], &[0xFF, 0xD8]);
    }

    #[test]
    fn bmp_encoding_starts_with_the_bitmap_marker() {
        let bytes = sample(4, 4).encode(ImageFormat::Bmp, 90).unwrap();
        assert_eq!(&bytes[..2], b"BM");
    }

    #[test]
    fn webp_encoding_starts_with_the_riff_marker() {
        let bytes = sample(8, 8).encode(ImageFormat::Webp, 90).unwrap();

        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WEBP");
    }

    #[test]
    fn webp_survives_the_round_trip_pixel_for_pixel() {
        // Es sin pérdida: lo que sale tiene que ser exactamente lo que entró.
        // Con un codificador con pérdida esta prueba fallaría, y así queda
        // amarrado que no se cambie a uno sin darse cuenta.
        let original = sample(17, 11);
        let bytes = original.encode(ImageFormat::Webp, 90).unwrap();

        let decoded = image::load_from_memory(&bytes).unwrap().to_rgba8();

        assert_eq!(decoded.dimensions(), (17, 11));
        assert_eq!(decoded.as_raw(), original.image().as_raw());
    }

    #[test]
    fn webp_keeps_transparency() {
        let mut pixels = RgbaImage::from_pixel(6, 6, image::Rgba([230, 57, 70, 255]));
        pixels.put_pixel(0, 0, image::Rgba([0, 0, 0, 0]));
        let shot = Screenshot::new(pixels, Rect::new(0, 0, 6, 6), CaptureSource::Region);

        let bytes = shot.encode(ImageFormat::Webp, 90).unwrap();
        let decoded = image::load_from_memory(&bytes).unwrap().to_rgba8();

        assert_eq!(decoded.get_pixel(0, 0).0[3], 0, "el píxel transparente se perdió");
    }

    #[test]
    fn webp_is_not_a_lossy_format() {
        // Lo declara la configuración y aquí se comprueba que sigue siendo cierto.
        assert!(!ImageFormat::Webp.is_lossy());
    }

    #[test]
    fn webp_beats_png_on_a_screenshot_like_image() {
        // El argumento para ofrecerlo: mismas garantías que PNG y menos bytes.
        // Una imagen de un solo color no valdría; se usa algo con estructura.
        let pixels = RgbaImage::from_fn(200, 200, |x, y| {
            let text_like = (y % 14) < 9 && (x % 7) < 4;
            if text_like {
                image::Rgba([20, 20, 25, 255])
            } else {
                image::Rgba([245, 245, 245, 255])
            }
        });
        let shot = Screenshot::new(pixels, Rect::new(0, 0, 200, 200), CaptureSource::Region);

        let png = shot.encode(ImageFormat::Png, 100).unwrap().len();
        let webp = shot.encode(ImageFormat::Webp, 100).unwrap().len();

        assert!(webp < png, "webp = {webp} B, png = {png} B");
    }

    #[test]
    fn an_out_of_range_jpeg_quality_is_clamped_instead_of_failing() {
        assert!(sample(8, 8).encode(ImageFormat::Jpeg, 0).is_ok());
    }

    #[test]
    fn lower_jpeg_quality_produces_a_smaller_file() {
        let shot = sample(64, 64);
        let low = shot.encode(ImageFormat::Jpeg, 10).unwrap();
        let high = shot.encode(ImageFormat::Jpeg, 95).unwrap();
        assert!(
            low.len() < high.len(),
            "calidad 10 = {} B, calidad 95 = {} B",
            low.len(),
            high.len()
        );
    }

    #[test]
    fn encoded_png_can_be_decoded_back_to_the_same_size() {
        let bytes = sample(37, 19).encode(ImageFormat::Png, 90).unwrap();
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (37, 19));
    }

    #[test]
    fn a_png_survives_the_round_trip_through_the_editor() {
        let original = sample(12, 7);
        let bytes = original.encode(ImageFormat::Png, 100).unwrap();

        let returned = Screenshot::from_png(&bytes, CaptureSource::Edited).unwrap();

        assert_eq!((returned.width(), returned.height()), (12, 7));
        assert_eq!(returned.image().as_raw(), original.image().as_raw());
    }

    #[test]
    fn a_decoded_png_is_placed_at_the_origin() {
        let bytes = sample(8, 8).encode(ImageFormat::Png, 100).unwrap();
        let returned = Screenshot::from_png(&bytes, CaptureSource::Edited).unwrap();

        assert_eq!(returned.bounds(), Rect::new(0, 0, 8, 8));
    }

    #[test]
    fn an_edited_capture_is_labelled_as_such() {
        assert_eq!(CaptureSource::Edited.label(), "Edición");
    }

    #[test]
    fn bytes_that_are_not_a_png_are_rejected() {
        let err = Screenshot::from_png(b"esto no es un PNG", CaptureSource::Edited).unwrap_err();
        assert!(matches!(err, CaptureError::Decode(_)));
    }

    #[test]
    fn an_empty_payload_is_rejected() {
        let err = Screenshot::from_png(&[], CaptureSource::Edited).unwrap_err();
        assert!(matches!(err, CaptureError::Decode(_)));
    }

    #[test]
    fn a_thumbnail_fits_inside_the_requested_side() {
        let small = sample(1600, 900).thumbnail(320);
        assert_eq!(small.width().max(small.height()), 320);
    }

    #[test]
    fn a_thumbnail_keeps_the_proportions() {
        let small = sample(1600, 900).thumbnail(320);
        assert_eq!((small.width(), small.height()), (320, 180));
    }

    #[test]
    fn a_tall_capture_is_reduced_by_its_height() {
        let small = sample(600, 1200).thumbnail(300);
        assert_eq!((small.width(), small.height()), (150, 300));
    }

    #[test]
    fn a_capture_smaller_than_the_thumbnail_is_left_alone() {
        let small = sample(100, 80).thumbnail(320);
        assert_eq!((small.width(), small.height()), (100, 80));
    }

    #[test]
    fn a_very_long_capture_never_collapses_to_zero() {
        // 4000×3: el lado corto redondearía a cero sin el mínimo.
        let small = sample(4000, 3).thumbnail(320);
        assert!(small.height() >= 1, "alto {} no vale", small.height());
    }

    #[test]
    fn a_thumbnail_keeps_the_metadata_of_its_capture() {
        let original = sample(800, 600);
        let small = original.thumbnail(100);

        assert_eq!(small.bounds(), original.bounds());
        assert_eq!(small.captured_at(), original.captured_at());
    }

    #[test]
    fn a_thumbnail_can_be_encoded() {
        assert!(sample(1600, 900).thumbnail(320).encode(ImageFormat::Png, 100).is_ok());
    }

    #[test]
    fn a_saved_capture_can_be_loaded_back() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("captura.png");
        sample(21, 13).save_to(&path, ImageFormat::Png, 100).unwrap();

        let loaded = Screenshot::from_file(&path, CaptureSource::Region).unwrap();

        assert_eq!((loaded.width(), loaded.height()), (21, 13));
        assert_eq!(*loaded.image().get_pixel(0, 0), image::Rgba([230, 57, 70, 255]));
    }

    #[test]
    fn loading_a_jpeg_works_regardless_of_its_name() {
        // El formato sale del contenido: un JPEG llamado «.png» debe abrirse.
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("mentiroso.png");
        std::fs::write(&path, sample(16, 16).encode(ImageFormat::Jpeg, 90).unwrap()).unwrap();

        assert!(Screenshot::from_file(&path, CaptureSource::Region).is_ok());
    }

    #[test]
    fn loading_a_missing_file_reports_the_path() {
        let err = Screenshot::from_file(
            Path::new(
                r"C:
o\existe.png",
            ),
            CaptureSource::Region,
        )
        .unwrap_err();
        assert!(matches!(err, CaptureError::Io { .. }));
    }

    #[test]
    fn loading_something_that_is_not_an_image_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("notas.txt");
        std::fs::write(&path, "esto no es una imagen").unwrap();

        let err = Screenshot::from_file(&path, CaptureSource::Region).unwrap_err();
        assert!(matches!(err, CaptureError::Decode(_)));
    }

    #[test]
    fn save_to_writes_the_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("captura.png");
        sample(8, 8).save_to(&path, ImageFormat::Png, 90).unwrap();

        assert!(path.is_file());
    }

    #[test]
    fn save_to_creates_missing_directories() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("2026").join("julio").join("captura.png");
        sample(8, 8).save_to(&path, ImageFormat::Png, 90).unwrap();

        assert!(path.is_file());
    }

    #[test]
    fn save_to_reports_the_offending_path_on_failure() {
        let tmp = tempfile::tempdir().unwrap();
        // Un directorio no se puede sobrescribir con un archivo.
        let path = tmp.path().to_path_buf();

        let err = sample(8, 8).save_to(&path, ImageFormat::Png, 90).unwrap_err();
        assert!(matches!(err, CaptureError::Io { .. }));
    }
}
