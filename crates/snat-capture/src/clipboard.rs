//! Copia de capturas al portapapeles de Windows (HU-30).

use std::borrow::Cow;

use arboard::{Clipboard, ImageData};

use crate::error::{CaptureError, Result};
use crate::screenshot::Screenshot;

/// Copia la captura al portapapeles del sistema.
///
/// La imagen se entrega en RGBA sin comprimir, que es lo que `arboard` convierte
/// al formato `CF_DIBV5` que esperan Word, Paint y los navegadores.
///
/// # Errors
///
/// Devuelve [`CaptureError::Clipboard`] si el portapapeles está bloqueado por
/// otra aplicación o si el sistema rechaza el formato.
pub fn copy_image(shot: &Screenshot) -> Result<()> {
    let image = shot.image();

    let data = ImageData {
        width: image.width() as usize,
        height: image.height() as usize,
        // `arboard` acepta un `Cow`, así que los píxeles se prestan sin copiar.
        bytes: Cow::Borrowed(image.as_raw()),
    };

    let mut clipboard =
        Clipboard::new().map_err(|err| CaptureError::Clipboard { reason: err.to_string() })?;

    clipboard.set_image(data).map_err(|err| CaptureError::Clipboard { reason: err.to_string() })?;

    tracing::info!(
        width = image.width(),
        height = image.height(),
        "captura copiada al portapapeles"
    );
    Ok(())
}

/// Copia un texto al portapapeles del sistema.
///
/// Lo usa el enlace de HU-28: lo que se quiere de un enlace es pegarlo en algún
/// sitio, no leerlo en un aviso.
///
/// # Errors
///
/// Devuelve [`CaptureError::Clipboard`] si el portapapeles está bloqueado por
/// otra aplicación.
pub fn copy_text(text: &str) -> Result<()> {
    let mut clipboard =
        Clipboard::new().map_err(|err| CaptureError::Clipboard { reason: err.to_string() })?;

    clipboard
        .set_text(text.to_owned())
        .map_err(|err| CaptureError::Clipboard { reason: err.to_string() })?;

    // El texto no se anota: puede ser un enlace privado a una captura del
    // usuario, y el registro se comparte al informar de un fallo.
    tracing::info!(caracteres = text.chars().count(), "texto copiado al portapapeles");
    Ok(())
}

#[cfg(test)]
mod tests {
    use image::RgbaImage;
    use snat_core::Rect;

    use super::*;
    use crate::screenshot::CaptureSource;

    fn sample() -> Screenshot {
        let image = RgbaImage::from_pixel(4, 4, image::Rgba([230, 57, 70, 255]));
        Screenshot::new(image, Rect::new(0, 0, 4, 4), CaptureSource::Region)
    }

    #[test]
    #[ignore = "toca el portapapeles real del usuario"]
    fn an_image_can_be_copied() {
        copy_image(&sample()).unwrap();
    }

    #[test]
    #[ignore = "toca el portapapeles real del usuario"]
    fn the_copied_image_keeps_its_dimensions() {
        copy_image(&sample()).unwrap();

        let mut clipboard = Clipboard::new().unwrap();
        let read_back = clipboard.get_image().unwrap();
        assert_eq!((read_back.width, read_back.height), (4, 4));
    }
}
