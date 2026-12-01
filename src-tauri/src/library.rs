//! Puente entre una captura entregada y su ficha en la biblioteca (HU-25).
//!
//! # Por qué indexar no puede fallar hacia fuera
//!
//! Indexar ocurre *después* de que la captura ya esté en disco y en el
//! portapapeles: el trabajo del usuario está a salvo pase lo que pase aquí. Un
//! fallo de SQLite o de la miniatura se registra y se sigue, porque devolver un
//! error en ese punto convertiría una captura correcta en un mensaje rojo.

use std::path::PathBuf;

use snat_capture::Screenshot;
use snat_library::NewCapture;
use tauri::{AppHandle, Manager as _};

use crate::flow::CaptureOutcome;
use crate::state::AppState;

/// Lado mayor de las miniaturas de la galería, en píxeles.
///
/// 320 px se ve nítido en una rejilla incluso con pantallas a 200 % de escalado,
/// y un PNG de ese tamaño ronda las decenas de kilobytes.
pub(crate) const THUMBNAIL_SIDE: u32 = 320;

/// Abre la biblioteca y la deja en el estado de la aplicación.
///
/// No devuelve error: si la biblioteca no se puede abrir, Snat arranca sin ella
/// y solo la galería se resiente.
pub fn install(app: &AppHandle) {
    match snat_library::Library::open_default() {
        Ok(library) => {
            let count = library.count().unwrap_or(0);
            app.state::<AppState>().attach_library(library);
            tracing::info!(count, "biblioteca lista");
        }
        Err(err) => {
            tracing::warn!(?err, "sin biblioteca; la galería quedará vacía");
        }
    }
}

/// Indexa una captura que acaba de entregarse.
///
/// Las capturas que no llegaron a disco —solo portapapeles— no se indexan: no
/// hay archivo al que apuntar, y una ficha que lleva a la nada es peor que no
/// tenerla.
pub fn index(app: &AppHandle, shot: &Screenshot, outcome: &CaptureOutcome) -> Option<i64> {
    let path = outcome.saved_path.clone().or_else(|| {
        tracing::debug!("la captura no se guardó en disco; no se indexa");
        None
    })?;

    let state = app.state::<AppState>();
    if !state.has_library() {
        return None;
    }

    let entry = NewCapture {
        thumbnail: write_thumbnail(shot, &path),
        path,
        captured_at: shot.captured_at(),
        source: shot.source().label().to_owned(),
        width: shot.width(),
        height: shot.height(),
        bytes: outcome.saved_bytes.unwrap_or(0),
    };

    match state.with_library(|library| library.record(&entry)) {
        Some(Ok(id)) => {
            tracing::debug!(id, "captura añadida a la biblioteca");
            Some(id)
        }
        Some(Err(err)) => {
            tracing::warn!(?err, "no se pudo indexar la captura");
            None
        }
        None => None,
    }
}

/// Escribe la miniatura de una captura y devuelve su ruta.
///
/// Devuelve `None` si algo falla: la galería sabe enseñar una ficha sin
/// miniatura, y no vale la pena perder el índice por una imagen de cortesía.
pub(crate) fn write_thumbnail(
    shot: &Screenshot,
    capture_path: &std::path::Path,
) -> Option<PathBuf> {
    let dir = snat_core::paths::thumbnails_dir().ok()?;
    snat_core::paths::ensure_dir(&dir).ok()?;

    // El nombre sale del de la captura, que ya lleva marca de tiempo y por tanto
    // es único; así la miniatura es localizable a ojo desde el Explorador.
    let stem = capture_path.file_stem()?.to_string_lossy();
    let path = dir.join(format!("{stem}.png"));

    let thumbnail = shot.thumbnail(THUMBNAIL_SIDE);
    match thumbnail.save_to(&path, snat_core::ImageFormat::Png, 100) {
        Ok(()) => Some(path),
        Err(err) => {
            tracing::warn!(?err, path = %path.display(), "no se pudo escribir la miniatura");
            None
        }
    }
}

/// Borra la miniatura de una captura. Los fallos se ignoran: es solo caché.
pub fn forget_thumbnail(thumbnail: Option<&std::path::Path>) {
    let Some(path) = thumbnail else { return };

    if let Err(err) = std::fs::remove_file(path) {
        tracing::debug!(?err, path = %path.display(), "no se pudo borrar la miniatura");
    }
}
