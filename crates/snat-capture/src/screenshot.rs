//! La imagen resultante de una captura y su codificación a disco.

use std::io::Cursor;
use std::path::Path;

use chrono::{DateTime, Local};
use image::codecs::jpeg::JpegEncoder;
use image::{ImageFormat as EncoderFormat, RgbaImage};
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

    /// Píxeles modificables, para componer encima de la captura.
    ///
    /// Lo usa el puntero del ratón (ver [`crate::cursor`]); las anotaciones del
    /// editor no pasan por aquí, porque son no destructivas y viven en el canvas.
    pub const fn image_mut(&mut self) -> &mut RgbaImage {
        &mut self.image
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
            // La codificación WebP salió del crate `image` en la 0.25; llegará en
            // la Fase 2 con un codificador dedicado.
            ImageFormat::Webp => return Err(CaptureError::UnsupportedFormat("webp")),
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
    fn webp_is_reported_as_unsupported() {
        let err = sample(4, 4).encode(ImageFormat::Webp, 90).unwrap_err();
        assert!(matches!(err, CaptureError::UnsupportedFormat("webp")));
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
