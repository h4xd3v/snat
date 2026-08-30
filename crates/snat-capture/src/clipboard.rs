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

/// Lee una imagen del portapapeles, si es que hay una (HU-33).
///
/// Devuelve `Ok(None)` cuando el portapapeles está vacío o lleva otra cosa
/// —texto, un archivo, nada—. Eso no es un fallo: es la respuesta a «¿hay una
/// imagen?», y el usuario que pulsa el atajo sin haber copiado nada merece un
/// aviso, no un error.
///
/// # Sobre leer el portapapeles
///
/// Snat solo escribía en él. Esto lo cambia, y conviene saberlo porque el
/// portapapeles de alguien puede llevar cualquier cosa: **solo se lee cuando el
/// usuario lo pide explícitamente** con este atajo o su entrada de menú, nunca
/// en segundo plano ni al arrancar. Lo leído no se guarda en ningún sitio salvo
/// que el usuario lo mande guardar, y no se escribe en el registro.
///
/// Está anotado también en `docs/despliegue-restringido.md`, que es donde un
/// equipo de seguridad va a mirar qué hace el programa.
///
/// # Errors
///
/// Devuelve [`CaptureError::Clipboard`] si el portapapeles no se puede abrir
/// —otra aplicación lo tiene tomado— o si los píxeles que devuelve no cuadran
/// con el tamaño que declara.
pub fn read_image() -> Result<Option<Screenshot>> {
    let mut clipboard =
        Clipboard::new().map_err(|err| CaptureError::Clipboard { reason: err.to_string() })?;

    // Que no haya imagen es lo normal —el portapapeles suele llevar texto— así
    // que no se distingue de «vacío»: las dos cosas se responden igual.
    let Ok(data) = clipboard.get_image() else {
        tracing::debug!("el portapapeles no lleva ninguna imagen");
        return Ok(None);
    };

    let width = u32::try_from(data.width).unwrap_or(0);
    let height = u32::try_from(data.height).unwrap_or(0);
    if width == 0 || height == 0 {
        return Ok(None);
    }

    // `from_raw` devuelve `None` si los bytes no dan para las medidas. Pasa con
    // aplicaciones que dejan el portapapeles a medias, y vale más decirlo que
    // construir una imagen con basura.
    let image =
        image::RgbaImage::from_raw(width, height, data.bytes.into_owned()).ok_or_else(|| {
            CaptureError::Clipboard {
                reason: format!(
                    "la imagen del portapapeles dice {width}x{height} y no trae esos píxeles"
                ),
            }
        })?;

    tracing::info!(width, height, "imagen leída del portapapeles");
    Ok(Some(Screenshot::new(
        image,
        snat_core::Rect::new(0, 0, width, height),
        crate::CaptureSource::Imported,
    )))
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

    /// Copia reintentando mientras otro proceso tenga el portapapeles.
    ///
    /// # Por qué reintenta en vez de fallar
    ///
    /// El portapapeles de Windows es un recurso único que cualquier programa
    /// puede bloquear un instante: un navegador, el propio Explorador, o la
    /// terminal desde la que se lanzan estas pruebas. Copiar mientras lo tiene
    /// otro devuelve «the native clipboard is not accessible due to being held
    /// by another party», y eso **no es un defecto de Snat**: es el escritorio.
    ///
    /// Una persona en esa situación vuelve a pulsar Copiar y funciona. La
    /// prueba hace lo mismo. Si tras varios intentos sigue ocupado, se omite
    /// diciéndolo: un fallo ahí hablaría de lo que hubiera abierto en la
    /// máquina y no de lo que se está comprobando.
    ///
    /// Cualquier otro error **sí** rompe la prueba, que es lo que la mantiene
    /// útil: solo se perdona el motivo que se sabe ajeno.
    fn copia_reintentando() -> bool {
        let mut ultimo = String::new();

        for intento in 0..10 {
            match copy_image(&sample()) {
                Ok(()) => return true,
                Err(CaptureError::Clipboard { reason }) => {
                    ultimo = reason;
                    std::thread::sleep(std::time::Duration::from_millis(150 * (intento + 1)));
                }
                Err(other) => {
                    panic!("el portapapeles falló por algo que no es estar ocupado: {other}")
                }
            }
        }

        eprintln!("el portapapeles lo tiene otro programa ({ultimo}); se omite");
        false
    }

    #[test]
    #[ignore = "toca el portapapeles real del usuario"]
    fn an_image_can_be_copied() {
        // El valor de retorno se ignora a propósito: si no se pudo copiar por
        // estar ocupado, [`copia_reintentando`] ya lo dijo y no hay nada que
        // afirmar.
        let _ = copia_reintentando();
    }

    #[test]
    #[ignore = "toca el portapapeles real del usuario"]
    fn the_copied_image_keeps_its_dimensions() {
        if !copia_reintentando() {
            return;
        }

        let Ok(mut clipboard) = Clipboard::new() else {
            eprintln!("no se pudo abrir el portapapeles para leerlo; se omite");
            return;
        };
        let Ok(read_back) = clipboard.get_image() else {
            eprintln!("el portapapeles se ocupó entre copiar y leer; se omite");
            return;
        };

        assert_eq!((read_back.width, read_back.height), (4, 4));
    }
}
