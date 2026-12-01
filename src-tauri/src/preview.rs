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

/// Extensiones que esta carpeta contiene y que, por tanto, le toca limpiar.
///
/// Se enumeran en vez de borrar todo lo que haya: `%TEMP%\snat` es una carpeta
/// con nombre corriente y no conviene que Snat barra ahí lo que no ha puesto.
const OURS: [&str; 6] = ["png", "jpg", "jpeg", "bmp", "webp", "mp4"];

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

/// Copia un vídeo a `%TEMP%\snat` para que el WebView pueda reproducirlo.
///
/// # Por qué hace falta copiarlo
///
/// El protocolo `asset:` solo alcanza lo declarado en `tauri.conf.json`, y ahí
/// está esta carpeta y no la de vídeos del usuario, que además es configurable y
/// no cabe en un patrón fijo. Ampliar el ámbito a una ruta que el usuario elige
/// sería darle al WebView permiso de lectura sobre donde a él le parezca.
///
/// Un montaje de capturas pesa poco —el de la prueba, medio mega— así que la
/// copia sale más barata que la alternativa, que sería mandar el vídeo por IPC.
///
/// # Errors
///
/// Devuelve [`AppError::Preview`] si la carpeta o la copia no se pueden crear.
pub fn stage_video(video: &Path) -> Result<PathBuf> {
    let dir = dir();
    std::fs::create_dir_all(&dir)
        .map_err(|source| AppError::Preview { path: dir.display().to_string(), source })?;

    // El nombre lleva el del original y una marca de tiempo: así se reconoce de
    // dónde salió, y narrar dos veces el mismo montaje no reutiliza una copia
    // vieja que ya no se parece a lo que hay en disco.
    let stem = video.file_stem().map_or_else(|| "montaje".into(), |stem| stem.to_string_lossy());
    let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S%.3f");
    let staged = dir.join(format!("preview_{stem}_{stamp}.mp4"));

    std::fs::copy(video, &staged)
        .map_err(|source| AppError::Preview { path: staged.display().to_string(), source })?;

    Ok(staged)
}

/// Copia una imagen a `%TEMP%\snat` para que el WebView pueda enseñarla entera.
///
/// Es lo que necesita el visor de la biblioteca (HU-25): ver una captura a
/// tamaño real sin pasar por el editor. Se copia **tal cual**, sin decodificar
/// ni recodificar: para enseñarla basta el archivo, y un PNG de un escritorio
/// 4K tarda en volver a codificarse lo bastante como para que el visor se
/// sienta lento al pasar de una a otra.
///
/// La extensión se conserva porque el navegador la usa para saber qué es, y
/// [`purge_stale`] la conoce para poder recogerla luego.
///
/// # Errors
///
/// Devuelve [`AppError::Preview`] si la carpeta o la copia no se pueden crear.
pub fn stage_image(image: &Path) -> Result<PathBuf> {
    let dir = dir();
    std::fs::create_dir_all(&dir)
        .map_err(|source| AppError::Preview { path: dir.display().to_string(), source })?;

    let stem = image.file_stem().map_or_else(|| "imagen".into(), |stem| stem.to_string_lossy());
    let extension = image
        .extension()
        .map_or_else(|| "png".to_owned(), |ext| ext.to_string_lossy().to_ascii_lowercase());
    let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S%.3f");
    let staged = dir.join(format!("preview_{stem}_{stamp}.{extension}"));

    std::fs::copy(image, &staged)
        .map_err(|source| AppError::Preview { path: staged.display().to_string(), source })?;

    Ok(staged)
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

        if path.extension().is_none_or(|ext| !OURS.iter().any(|ours| ext == *ours)) {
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
    fn files_that_are_not_ours_are_never_touched() {
        let tmp = tempfile::tempdir().unwrap();
        let other = tmp.path().join("importante.txt");
        File::create(&other).unwrap();

        purge_stale_in(tmp.path(), Duration::ZERO).unwrap();

        assert!(other.exists());
    }

    #[test]
    fn los_videos_caducados_tambien_se_recogen() {
        // Las copias para narrar (HU-14) van a la misma carpeta y pesan bastante
        // más que un PNG; dejarlas ahí llenaría el disco poco a poco.
        let tmp = tempfile::tempdir().unwrap();
        let viejo = tmp.path().join("preview_guia_20260101_000000.mp4");
        File::create(&viejo).unwrap();

        purge_stale_in(tmp.path(), Duration::ZERO).unwrap();

        assert!(!viejo.exists());
    }
}
