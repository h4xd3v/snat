//! Exportación de la imagen anotada que devuelve el editor (HU-15).
//!
//! # Por qué aquí sí viajan bytes por el puente
//!
//! El resto de Snat evita mandar imágenes por IPC: un escritorio 4K son ~30 MB
//! en crudo y el WebView se atraganta, así que las capturas van por disco y solo
//! viaja la ruta (ver [`crate::preview`]). La exportación es la excepción
//! justificada: los píxeles ya anotados solo existen dentro del lienzo del
//! editor y no hay otra forma de sacarlos de ahí.
//!
//! Se hace con el cuerpo binario de la petición (`InvokeBody::Raw`) y no con
//! base64 ni con un array JSON de números, que multiplicarían el tamaño por
//! cuatro o por diez.
//!
//! # La alternativa que se descartó
//!
//! Mandar solo las anotaciones en JSON —que son diminutas— y volver a dibujarlas
//! en Rust sobre la captura original habría respetado la regla anterior. Se
//! descartó porque obliga a mantener dos motores de dibujo: el del lienzo, que
//! produce lo que el usuario ve mientras edita, y el de Rust, que produce el
//! archivo. La menor diferencia entre ambos —una tipografía, un antialias, el
//! grosor de una punta de flecha— haría que el archivo no fuese lo que el
//! usuario vio, y eso en una herramienta de captura es un fallo grave.

use tauri::http::HeaderMap;

use crate::error::{AppError, Result};
use crate::flow::Delivery;

/// Tamaño máximo aceptado para una imagen exportada, en bytes.
///
/// Un PNG de un escritorio 4K con anotaciones no llega a 20 MB. Este tope queda
/// muy por encima de cualquier caso legítimo y solo está para que una petición
/// corrupta falle con un mensaje en vez de intentar reservar memoria a lo bruto.
const MAX_BYTES: usize = 64 * 1024 * 1024;

/// Cabecera con la que el editor pide guardar el archivo.
const HEADER_SAVE: &str = "x-snat-save";

/// Cabecera con la que el editor pide copiar al portapapeles.
const HEADER_CLIPBOARD: &str = "x-snat-clipboard";

/// Comprueba que el cuerpo recibido puede ser una imagen.
///
/// Solo mira el tamaño; que los bytes sean un PNG legible lo decide
/// [`snat_capture::Screenshot::from_png`], que es quien sabe de formatos.
///
/// # Errors
///
/// Devuelve [`AppError::Export`] si el cuerpo está vacío o pasa de [`MAX_BYTES`].
pub fn validate(bytes: &[u8]) -> Result<()> {
    if bytes.is_empty() {
        return Err(AppError::Export { reason: "el editor no envió ninguna imagen".to_owned() });
    }

    if bytes.len() > MAX_BYTES {
        return Err(AppError::Export {
            reason: format!(
                "la imagen ocupa {} MB y el máximo son {} MB",
                bytes.len() / 1024 / 1024,
                MAX_BYTES / 1024 / 1024
            ),
        });
    }

    Ok(())
}

/// Destinos que el editor declara en las cabeceras de la petición.
///
/// Van en cabeceras y no como argumentos con nombre porque el cuerpo entero es
/// la imagen: una petición con `InvokeBody::Raw` no admite además un objeto de
/// argumentos.
///
/// Sin ninguna cabecera reconocible se guarda el archivo y no se toca el
/// portapapeles: es lo que espera quien pulsa «Guardar», y es el destino que no
/// pierde trabajo si algo va mal.
#[must_use]
pub fn delivery_from(headers: &HeaderMap) -> Delivery {
    let save = flag(headers, HEADER_SAVE);
    let clipboard = flag(headers, HEADER_CLIPBOARD);

    // El editor ya está delante del usuario; traerlo al frente no significa nada.
    let show_window = false;

    if save || clipboard {
        Delivery { save, clipboard, show_window }
    } else {
        Delivery { save: true, clipboard: false, show_window }
    }
}

/// Lee una cabecera booleana. Solo «1» y «true» cuentan como sí.
fn flag(headers: &HeaderMap, name: &str) -> bool {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
}

#[cfg(test)]
mod tests {
    use tauri::http::HeaderValue;

    use super::*;

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.insert(*name, HeaderValue::from_str(value).unwrap());
        }
        map
    }

    #[test]
    fn an_empty_body_is_rejected() {
        let err = validate(&[]).unwrap_err();
        assert!(matches!(err, AppError::Export { .. }));
    }

    #[test]
    fn a_plausible_body_is_accepted() {
        assert!(validate(&[0_u8; 1024]).is_ok());
    }

    #[test]
    fn an_oversized_body_is_rejected() {
        let err = validate(&vec![0_u8; MAX_BYTES + 1]).unwrap_err();
        assert!(matches!(err, AppError::Export { .. }));
    }

    #[test]
    fn the_size_limit_names_both_numbers() {
        let err = validate(&vec![0_u8; MAX_BYTES + 1]).unwrap_err();
        assert!(err.to_string().contains("64 MB"), "mensaje inesperado: {err}");
    }

    #[test]
    fn saving_is_the_default_without_headers() {
        let delivery = delivery_from(&HeaderMap::new());
        assert!(delivery.save && !delivery.clipboard);
    }

    #[test]
    fn the_save_header_asks_for_the_file() {
        let delivery = delivery_from(&headers(&[(HEADER_SAVE, "1")]));
        assert!(delivery.save && !delivery.clipboard);
    }

    #[test]
    fn the_clipboard_header_asks_only_for_the_clipboard() {
        let delivery = delivery_from(&headers(&[(HEADER_CLIPBOARD, "1")]));
        assert!(!delivery.save && delivery.clipboard);
    }

    #[test]
    fn both_headers_ask_for_both_destinations() {
        let delivery = delivery_from(&headers(&[(HEADER_SAVE, "1"), (HEADER_CLIPBOARD, "true")]));
        assert!(delivery.save && delivery.clipboard);
    }

    #[test]
    fn a_zero_header_is_not_a_yes() {
        // Con las dos a cero no queda destino, y se cae al de por defecto.
        let delivery = delivery_from(&headers(&[(HEADER_SAVE, "0"), (HEADER_CLIPBOARD, "0")]));
        assert!(delivery.save && !delivery.clipboard);
    }

    #[test]
    fn exporting_never_pops_the_window_to_the_front() {
        let delivery = delivery_from(&headers(&[(HEADER_SAVE, "1")]));
        assert!(!delivery.show_window);
    }

    /// Recorre el camino completo de una exportación menos el lienzo: los bytes
    /// que mandaría el editor, la decodificación y la entrega a disco.
    ///
    /// Es la prueba que cubre el punto donde más fácil es equivocarse —que lo
    /// guardado no sea lo que se mandó—, y lo hace sin necesitar un navegador.
    #[test]
    fn a_png_from_the_editor_reaches_the_disk_intact() {
        use snat_capture::{CaptureSource, Screenshot};
        use snat_core::{Config, ImageFormat, Rect};

        let pixels = image::RgbaImage::from_pixel(23, 11, image::Rgba([230, 57, 70, 255]));
        let original = Screenshot::new(pixels, Rect::new(0, 0, 23, 11), CaptureSource::Edited);
        let png = original.encode(ImageFormat::Png, 100).unwrap();

        validate(&png).unwrap();

        let folder = tempfile::tempdir().unwrap();
        let mut config = Config::with_defaults();
        config.output.directory = folder.path().to_path_buf();

        let delivery = delivery_from(&headers(&[(HEADER_SAVE, "1")]));
        let decoded = Screenshot::from_png(&png, CaptureSource::Edited).unwrap();
        let outcome = crate::flow::deliver(&decoded, &config, delivery).unwrap();

        let saved = outcome.saved_path.expect("con x-snat-save debe quedar un archivo");
        let written = image::open(&saved).unwrap().to_rgba8();

        assert_eq!(written.dimensions(), (23, 11));
        assert_eq!(*written.get_pixel(0, 0), image::Rgba([230, 57, 70, 255]));
        assert!(!outcome.copied_to_clipboard, "no se pidió el portapapeles");
    }

    #[test]
    fn an_exported_file_is_named_after_the_editor() {
        use snat_capture::CaptureSource;
        use snat_core::Config;

        // La plantilla `{app}` sale de la etiqueta del origen; una edición no
        // viene de ninguna aplicación concreta.
        let mut config = Config::with_defaults();
        config.output.filename_template = "{app}".to_owned();

        let name = config
            .output
            .resolve_filename(chrono::Local::now(), Some(CaptureSource::Edited.label()));
        assert_eq!(name, "Edición.png");
    }
}
