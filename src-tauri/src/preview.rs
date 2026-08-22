//! Vistas previas en disco temporal.
//!
//! La imagen capturada nunca viaja por IPC como base64: se escribe un PNG en
//! `%TEMP%\snat` y al frontend solo le llega la ruta, que carga mediante el
//! protocolo `asset:` de Tauri. Un escritorio 4K son ~30 MB en crudo; enviarlos
//! codificados en base64 por el puente bloquearía el WebView.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use snat_capture::Screenshot;
use snat_core::ImageFormat;

use crate::error::{AppError, Result};

/// Antigüedad a partir de la cual una vista previa se considera basura.
const MAX_AGE: Duration = Duration::from_secs(2 * 60 * 60);

/// Directorio de vistas previas: `%TEMP%\snat`.
///
/// Coincide con el ámbito `$TEMP/snat/**` declarado en `tauri.conf.json`; si uno
/// cambia hay que cambiar el otro o el WebView no podrá leer las imágenes.
pub fn dir() -> PathBuf {
    std::env::temp_dir().join("snat")
}

/// Escribe la captura como PNG temporal y devuelve su ruta.
///
/// # Errors
///
/// Devuelve [`AppError::Preview`] si el directorio o el archivo no se pueden
/// crear, y [`AppError::Capture`] si la imagen no se puede codificar.
pub fn write(shot: &Screenshot) -> Result<PathBuf> {
    let dir = dir();
    std::fs::create_dir_all(&dir)
        .map_err(|source| AppError::Preview { path: dir.display().to_string(), source })?;

    // La marca de tiempo con milisegundos evita colisiones entre capturas
    // consecutivas sin necesidad de un contador compartido.
    let stamp = shot.captured_at().format("%Y%m%d_%H%M%S%.3f");
    let path = dir.join(format!("preview_{stamp}.png"));

    shot.save_to(&path, ImageFormat::Png, 100)?;
    Ok(path)
}

/// Borra las vistas previas antiguas.
///
/// Se llama al arrancar. Los fallos individuales se ignoran: si un archivo está
/// bloqueado por otra instancia de Snat, se recogerá en el siguiente arranque.
///
/// # Errors
///
/// Devuelve el error de E/S solo si el directorio existe pero no se puede listar.
pub fn purge_stale() -> std::io::Result<()> {
    purge_stale_in(&dir(), MAX_AGE)
}

/// Igual que [`purge_stale`] pero sobre un directorio y una antigüedad concretos.
fn purge_stale_in(dir: &Path, max_age: Duration) -> std::io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }

    let now = SystemTime::now();
    let mut removed = 0_usize;

    for entry in std::fs::read_dir(dir)? {
        let Ok(entry) = entry else { continue };
        let path = entry.path();

        if path.extension().is_none_or(|ext| ext != "png") {
            continue;
        }
        let Ok(modified) = entry.metadata().and_then(|meta| meta.modified()) else { continue };
        let Ok(age) = now.duration_since(modified) else { continue };

        if age > max_age && std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }

    if removed > 0 {
        tracing::debug!(removed, "vistas previas caducadas eliminadas");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs::File;

    use super::*;

    #[test]
    fn preview_dir_lives_under_temp() {
        assert!(dir().starts_with(std::env::temp_dir()));
    }

    #[test]
    fn purging_a_missing_directory_is_not_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(purge_stale_in(&tmp.path().join("no-existe"), MAX_AGE).is_ok());
    }

    #[test]
    fn recent_previews_are_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let recent = tmp.path().join("preview_reciente.png");
        File::create(&recent).unwrap();

        purge_stale_in(tmp.path(), MAX_AGE).unwrap();

        assert!(recent.exists());
    }

    #[test]
    fn stale_previews_are_removed() {
        let tmp = tempfile::tempdir().unwrap();
        let stale = tmp.path().join("preview_viejo.png");
        File::create(&stale).unwrap();

        // Con antigüedad máxima cero, cualquier archivo ya escrito está caducado.
        purge_stale_in(tmp.path(), Duration::ZERO).unwrap();

        assert!(!stale.exists());
    }

    #[test]
    fn non_png_files_are_never_touched() {
        let tmp = tempfile::tempdir().unwrap();
        let other = tmp.path().join("importante.txt");
        File::create(&other).unwrap();

        purge_stale_in(tmp.path(), Duration::ZERO).unwrap();

        assert!(other.exists());
    }
}
