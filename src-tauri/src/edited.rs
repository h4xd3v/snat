//! La imagen aplanada de una edición guardada (HU-34).
//!
//! # Por qué existe, si la edición ya es un documento
//!
//! Desde la HU-15 editar no toca el archivo: lo dibujado se guarda como
//! documento del editor y la imagen sigue siendo la original. Eso deja una
//! pregunta sin respuesta fuera del editor: «copia la versión editada». La
//! galería y la vista de resultado no saben dibujar el documento —solo el lienzo
//! del editor sabe, y [`crate::export`] explica por qué no se quiere un segundo
//! motor de dibujo en Rust—, así que la única forma de tener esa imagen es que
//! el propio editor la mande **cuando guarda la edición**.
//!
//! Eso es lo que hay aquí: al pulsar «Guardar edición» el editor manda, además
//! del documento, el PNG ya aplanado; se escribe en `%APPDATA%\snat\editadas` y
//! su ruta queda en la ficha de la captura. Es una copia derivada, como la
//! miniatura: no sustituye al documento, que sigue siendo lo que se reabre, y se
//! borra con la edición.
//!
//! # Qué no lleva
//!
//! La marca de agua. El lienzo del editor no la pinta —es una capa HTML sobre
//! el escenario— y por tanto tampoco está en lo que exporta. Se compone al
//! copiar, exactamente igual que con el archivo original, para que la versión
//! editada y la original salgan de Snat con la misma marca.

use std::path::{Path, PathBuf};

use snat_capture::Screenshot;
use tauri::http::HeaderMap;

use crate::error::{AppError, Result};

/// Cabecera con la que el editor dice de qué captura es la imagen.
///
/// Va en cabecera y no como argumento por lo mismo que en [`crate::export`]:
/// el cuerpo entero es la imagen y una petición con `InvokeBody::Raw` no admite
/// además argumentos con nombre.
pub const HEADER_ID: &str = "x-snat-capture-id";

/// Lee el identificador de la captura de las cabeceras.
///
/// # Errors
///
/// Devuelve [`AppError::Export`] si la cabecera falta o no es un número: sin
/// dueño, la imagen no se puede guardar en ningún sitio.
pub fn capture_id_from(headers: &HeaderMap) -> Result<i64> {
    headers
        .get(HEADER_ID)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<i64>().ok())
        .ok_or_else(|| AppError::Export {
            reason: "el editor no dijo de qué captura es la imagen editada".to_owned(),
        })
}

/// Escribe la imagen aplanada de la edición de una captura y devuelve su ruta.
///
/// El nombre es el identificador de la captura, así que guardar otra vez la
/// misma edición **sobrescribe** la anterior en vez de acumular archivos: una
/// captura tiene a lo sumo una versión editada, la última guardada.
///
/// # Errors
///
/// Devuelve [`AppError::Core`] si la carpeta no se puede crear y
/// [`AppError::Capture`] si la imagen no se puede codificar.
pub fn write(id: i64, shot: &Screenshot) -> Result<PathBuf> {
    let dir = snat_core::paths::edited_dir()?;
    snat_core::paths::ensure_dir(&dir)?;

    let path = dir.join(format!("{id}.png"));
    shot.save_to(&path, snat_core::ImageFormat::Png, 100)?;
    Ok(path)
}

/// Escribe la miniatura de la imagen editada y devuelve su ruta (HU-34).
///
/// Va a la misma carpeta que las miniaturas de los originales, con un nombre
/// que no puede chocar con ellas: aquellas se llaman como el archivo de la
/// captura, y esta lleva el identificador de la ficha.
///
/// Devuelve `None` si algo falla: la galería sabe enseñar la del original en su
/// lugar, y no vale la pena que guardar la edición falle por una miniatura.
pub fn write_thumbnail(id: i64, shot: &Screenshot) -> Option<PathBuf> {
    let dir = snat_core::paths::thumbnails_dir().ok()?;
    snat_core::paths::ensure_dir(&dir).ok()?;

    let path = dir.join(format!("editada_{id}.png"));
    let thumbnail = shot.thumbnail(crate::library::THUMBNAIL_SIDE);
    match thumbnail.save_to(&path, snat_core::ImageFormat::Png, 100) {
        Ok(()) => Some(path),
        Err(err) => {
            tracing::warn!(?err, path = %path.display(), "no se pudo escribir la miniatura editada");
            None
        }
    }
}

/// Borra la imagen editada de una captura. Los fallos se ignoran: es una copia
/// derivada y la ficha ya no la señala.
pub fn forget(edited: Option<&Path>) {
    let Some(path) = edited else { return };

    if let Err(err) = std::fs::remove_file(path) {
        tracing::debug!(?err, path = %path.display(), "no se pudo borrar la imagen editada");
    }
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
    fn the_capture_id_comes_from_its_header() {
        assert_eq!(capture_id_from(&headers(&[(HEADER_ID, "42")])).unwrap(), 42);
    }

    #[test]
    fn surrounding_spaces_in_the_id_are_tolerated() {
        assert_eq!(capture_id_from(&headers(&[(HEADER_ID, " 7 ")])).unwrap(), 7);
    }

    #[test]
    fn a_missing_id_is_refused_before_touching_the_disk() {
        let err = capture_id_from(&HeaderMap::new()).unwrap_err();
        assert!(matches!(err, AppError::Export { .. }));
    }

    #[test]
    fn a_non_numeric_id_is_refused() {
        let err = capture_id_from(&headers(&[(HEADER_ID, "la última")])).unwrap_err();
        assert!(matches!(err, AppError::Export { .. }));
    }

    #[test]
    fn forgetting_nothing_or_a_missing_file_is_harmless() {
        forget(None);
        forget(Some(Path::new(r"C:\no\existe\editada.png")));
    }
}
