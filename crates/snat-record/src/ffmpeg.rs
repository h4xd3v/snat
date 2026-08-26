//! Localización del binario de FFmpeg (HU-08).
//!
//! FFmpeg va como proceso acompañante y no como biblioteca enlazada: en Windows
//! enlazarlo obliga a arrastrar toda su cadena de compilación, y sus licencias
//! pasarían a afectar al binario de Snat.
//!
//! No se versiona en el repositorio —son casi cien megas— sino que se resuelve
//! la primera vez que hace falta: si el sistema ya tiene uno en el `PATH`, se
//! usa ese; si no, se descarga a la carpeta de datos de la aplicación.

use std::path::PathBuf;
use std::sync::OnceLock;

use crate::error::{RecordError, Result};

/// Ruta ya resuelta, para no repetir la comprobación en cada grabación.
static RESOLVED: OnceLock<PathBuf> = OnceLock::new();

/// `true` si hay una copia de FFmpeg lista para usar, sin descargar nada.
///
/// La interfaz lo consulta para avisar de que la primera grabación tardará algo
/// más en arrancar en lugar de dejar al usuario mirando un botón parado.
#[must_use]
pub fn is_ready() -> bool {
    RESOLVED.get().is_some() || ffmpeg_sidecar::command::ffmpeg_is_installed()
}

/// Devuelve la ruta del ejecutable de FFmpeg, descargándolo si hace falta.
///
/// La primera llamada puede tardar: baja y descomprime unos ochenta megas. Las
/// siguientes son inmediatas.
///
/// # Errors
///
/// Devuelve [`RecordError::NoFfmpeg`] si no está y no se puede descargar, que es
/// lo que pasa sin conexión la primera vez.
pub fn resolve() -> Result<PathBuf> {
    if let Some(path) = RESOLVED.get() {
        return Ok(path.clone());
    }

    if !ffmpeg_sidecar::command::ffmpeg_is_installed() {
        tracing::info!("FFmpeg no está disponible; se descargará una copia");

        ffmpeg_sidecar::download::auto_download()
            .map_err(|err| RecordError::NoFfmpeg { reason: err.to_string() })?;
    }

    let path = ffmpeg_sidecar::paths::ffmpeg_path();
    tracing::info!(path = %path.display(), "FFmpeg listo");

    // Que otra hebra se haya adelantado no es un problema: la ruta es la misma.
    let _ = RESOLVED.set(path.clone());
    Ok(path)
}

/// Cuánto dura de verdad un vídeo, según `ffprobe`.
///
/// # Por qué hace falta preguntarlo
///
/// El contador de la sesión mide **reloj de pared**, y el archivo puede durar
/// menos: si el codificador no sigue el ritmo de la pantalla, los fotogramas que
/// no llegan no se escriben. Medido sobre una grabación real, cuarenta segundos
/// de reloj dieron treinta de vídeo.
///
/// Enseñar el reloj sería mentir sobre el archivo, y usarlo para la línea de
/// tiempo (HU-12) daría un extremo que no existe.
///
/// Devuelve `None` si `ffprobe` no está o no sabe responder; quien llama se
/// queda entonces con lo que tenía, que es peor pero no es nada.
#[must_use]
pub fn duration_of(path: &std::path::Path) -> Option<std::time::Duration> {
    // `ffprobe` viaja en el mismo paquete que `ffmpeg` y queda a su lado; el
    // sidecar no expone una función para localizarlo.
    let probe = ffmpeg_sidecar::paths::ffmpeg_path().parent()?.join("ffprobe.exe");

    let output = std::process::Command::new(probe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=duration",
            "-of",
            "default=nw=1:nk=1",
        ])
        .arg(path)
        .output()
        .ok()?;

    let seconds: f64 = String::from_utf8_lossy(&output.stdout).trim().parse().ok()?;

    // El tope no es decorativo: `from_secs_f64` entra en pánico con un número
    // que no cabe en una `Duration`, y esto se alimenta de lo que imprima
    // ffprobe. Una salida rara de un archivo a medio escribir bastaba para
    // cerrar Snat. Un día de vídeo es más de lo que graba nadie.
    const TOPE: f64 = 24.0 * 60.0 * 60.0;

    (seconds.is_finite() && (0.0..=TOPE).contains(&seconds) && seconds > 0.0)
        .then(|| std::time::Duration::from_secs_f64(seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asking_whether_it_is_ready_never_panics() {
        // Vale cualquiera de las dos respuestas; lo que se comprueba es que
        // consultarlo no toca nada ni revienta cuando no está.
        let _ = is_ready();
    }

    #[test]
    #[ignore = "descarga unos ochenta megas la primera vez"]
    fn ffmpeg_can_be_resolved() {
        let path = resolve().unwrap();
        assert!(path.is_file(), "no hay ejecutable en {}", path.display());
    }

    #[test]
    #[ignore = "descarga unos ochenta megas la primera vez"]
    fn resolving_twice_gives_the_same_path() {
        assert_eq!(resolve().unwrap(), resolve().unwrap());
    }
}
