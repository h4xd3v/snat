//! Traer a la biblioteca imágenes que Snat no capturó (HU-25).
//!
//! # El hueco que cierra
//!
//! La biblioteca era un índice de lo que Snat mismo había capturado: la única
//! escritura venía del flujo de captura. Copiar una imagen en la carpeta de
//! salida no hacía nada —no porque el nombre no encajara, sino porque nadie
//! miraba la carpeta— y como el editor solo se abre desde una ficha de la
//! galería, esas imágenes tampoco se podían anotar.
//!
//! # Tres puertas, un solo pasillo
//!
//! Importar a mano, escanear la carpeta y soltar archivos sobre la ventana
//! terminan todas en [`ingest`]: decodificar, miniatura, ficha. Lo que cambia es
//! quién decide qué entra.
//!
//! - **Explícita** ([`import_paths`]): entra lo que el usuario señaló, aunque ya
//!   estuviera dentro o lo hubiera retirado antes. Si lo pide, manda.
//! - **Escaneo** ([`scan`]): entra lo que la biblioteca no conoce y el usuario no
//!   ha retirado. Sin esa segunda condición, quitar una imagen de la galería sin
//!   borrarla del disco la haría reaparecer en el siguiente escaneo.
//!
//! # Por qué la fecha sale del archivo
//!
//! La galería ordena por fecha, así que si todo lo importado llevara la de
//! ahora, veinte imágenes de años distintos entrarían apelotonadas en la
//! cabecera y en un orden que no significa nada. La fecha de modificación del
//! archivo es lo más cercano a la verdad que hay a mano.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};
use serde::Serialize;
use snat_capture::{CaptureSource, Screenshot};
use snat_library::NewCapture;
use tauri::{AppHandle, Manager as _};

use crate::error::{AppError, Result};
use crate::state::AppState;

/// Lado mayor de las miniaturas, igual que el de las capturas.
const THUMBNAIL_SIDE: u32 = 320;

/// Extensiones que se consideran imágenes al recorrer una carpeta.
///
/// El filtro es para el escaneo, no para la importación explícita: recorrer una
/// carpeta e intentar decodificar cada archivo convertiría un `library.sqlite`
/// de 40 MB en trabajo tirado. Si el usuario señala un archivo a mano se
/// intenta igualmente, y si no es una imagen se le dice.
///
/// # Estas y no otras
///
/// Son exactamente las que trae `image` en este proyecto:
///
/// ```toml
/// image = { default-features = false, features = ["png", "jpeg", "bmp", "webp"] }
/// ```
///
/// Ofrecer más sería prometer lo que no se puede cumplir. La primera versión de
/// esta lista incluía `gif`, `tif` y `avif`, y el escaneo falló con un
/// `Unsupported(Gif)` en cuanto tocó la carpeta de verdad.
///
/// Dejar fuera el GIF además es correcto por otro motivo: **los produce el
/// propio Snat** al convertir una grabación (HU-11). Son animaciones, no
/// capturas fijas, y Snat nunca los ha indexado. Que el escaneo los ignore
/// mantiene esa línea en vez de cruzarla por accidente.
const EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "bmp", "webp"];

/// Qué pasó al traer un puñado de imágenes.
#[derive(Debug, Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    /// Cuántas quedaron indexadas.
    pub imported: u32,
    /// Cuántas se dejaron estar: ya conocidas, o retiradas por el usuario.
    pub skipped: u32,
    /// Las que no se pudieron leer, con el motivo. La interfaz las enseña.
    pub failed: Vec<FailedImport>,
}

/// Una imagen que no se pudo traer, y por qué.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedImport {
    /// Nombre del archivo, que es lo que el usuario reconoce.
    pub name: String,
    /// Motivo en una línea.
    pub reason: String,
}

/// Trae a la biblioteca las imágenes indicadas.
///
/// Es la vía explícita: el usuario las eligió, así que entran aunque ya
/// estuvieran indexadas o las hubiera retirado antes.
///
/// # Errors
///
/// Devuelve [`AppError::NoLibrary`] si la biblioteca no está disponible. Los
/// fallos de una imagen concreta no cortan el resto: van en el resumen.
pub fn import_paths(app: &AppHandle, paths: &[PathBuf]) -> Result<ImportSummary> {
    if !app.state::<AppState>().has_library() {
        return Err(AppError::NoLibrary);
    }

    let mut summary = ImportSummary::default();
    for path in paths {
        match ingest(app, path) {
            Ok(()) => summary.imported += 1,
            Err(err) => summary.failed.push(failure(path, &err)),
        }
    }

    tracing::info!(
        imported = summary.imported,
        failed = summary.failed.len(),
        "importación explícita terminada"
    );
    Ok(summary)
}

/// Indexa las imágenes de una carpeta que la biblioteca aún no conoce.
///
/// No es recursivo a propósito: la carpeta de salida es donde caen las
/// capturas, no un árbol que administrar, y bajar por subcarpetas convertiría
/// un escaneo en una sorpresa cuando alguien guarda ahí un proyecto entero.
///
/// # Errors
///
/// Devuelve [`AppError::NoLibrary`] sin biblioteca y un error de entrada/salida
/// si la carpeta no se puede leer. Que una imagen falle no corta el recorrido.
pub fn scan(app: &AppHandle, folder: &Path) -> Result<ImportSummary> {
    if !app.state::<AppState>().has_library() {
        return Err(AppError::NoLibrary);
    }

    if !folder.is_dir() {
        tracing::debug!(path = %folder.display(), "la carpeta de salida no existe todavía");
        return Ok(ImportSummary::default());
    }

    let entries = std::fs::read_dir(folder).map_err(|err| AppError::Io {
        path: folder.display().to_string(),
        reason: err.to_string(),
    })?;

    let mut summary = ImportSummary::default();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || !looks_like_an_image(&path) {
            continue;
        }

        match should_scan(app, &path) {
            Ok(true) => match ingest(app, &path) {
                Ok(()) => summary.imported += 1,
                Err(err) => summary.failed.push(failure(&path, &err)),
            },
            Ok(false) => summary.skipped += 1,
            Err(err) => summary.failed.push(failure(&path, &err)),
        }
    }

    if summary.imported > 0 || !summary.failed.is_empty() {
        tracing::info!(
            imported = summary.imported,
            skipped = summary.skipped,
            failed = summary.failed.len(),
            path = %folder.display(),
            "escaneo de la carpeta terminado"
        );
    }
    Ok(summary)
}

/// `true` si el escaneo debe traer esta ruta.
///
/// Deja fuera lo ya indexado —volver a decodificarlo no cambiaría nada y cuesta
/// lo que cuesta leer un PNG grande— y lo que el usuario retiró.
fn should_scan(app: &AppHandle, path: &Path) -> Result<bool> {
    let state = app.state::<AppState>();

    let known = state
        .with_library(|library| library.knows(path))
        .ok_or(AppError::NoLibrary)?
        .map_err(AppError::from)?;
    if known {
        return Ok(false);
    }

    let dismissed = state
        .with_library(|library| library.is_dismissed(path))
        .ok_or(AppError::NoLibrary)?
        .map_err(AppError::from)?;

    Ok(!dismissed)
}

/// Decodifica una imagen y la deja indexada con su miniatura.
fn ingest(app: &AppHandle, path: &Path) -> Result<()> {
    let shot = Screenshot::from_file(path, CaptureSource::Imported)?;

    let metadata = std::fs::metadata(path).map_err(|err| AppError::Io {
        path: path.display().to_string(),
        reason: err.to_string(),
    })?;

    let entry = NewCapture {
        thumbnail: write_thumbnail(&shot, path),
        path: path.to_path_buf(),
        captured_at: file_time(&metadata),
        source: CaptureSource::Imported.label().to_owned(),
        width: shot.width(),
        height: shot.height(),
        bytes: metadata.len(),
    };

    app.state::<AppState>()
        .with_library(|library| library.record(&entry))
        .ok_or(AppError::NoLibrary)?
        .map_err(AppError::from)?;

    Ok(())
}

/// Cuándo se modificó el archivo, o ahora si el sistema no lo dice.
fn file_time(metadata: &std::fs::Metadata) -> DateTime<Local> {
    metadata.modified().map_or_else(|_| Local::now(), DateTime::<Local>::from)
}

/// `true` si la extensión sugiere una imagen que se pueda decodificar.
fn looks_like_an_image(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}

/// Escribe la miniatura de una imagen importada y devuelve su ruta.
///
/// # Por qué el nombre lleva un sufijo y el de las capturas no
///
/// El de las capturas sale del nombre del archivo, que ya lleva marca de tiempo
/// y por eso es único. Una imagen importada no: dos `diagrama.png` de dos
/// carpetas distintas son perfectamente posibles, y con el nombre a secas la
/// segunda pisaría la miniatura de la primera. El sufijo sale de la ruta
/// completa, que sí distingue.
fn write_thumbnail(shot: &Screenshot, path: &Path) -> Option<PathBuf> {
    let dir = snat_core::paths::thumbnails_dir().ok()?;
    snat_core::paths::ensure_dir(&dir).ok()?;

    let stem = path.file_stem()?.to_string_lossy();
    let destination = dir.join(format!("{stem}-{:016x}.png", path_digest(path)));

    let thumbnail = shot.thumbnail(THUMBNAIL_SIDE);
    match thumbnail.save_to(&destination, snat_core::ImageFormat::Png, 100) {
        Ok(()) => Some(destination),
        Err(err) => {
            tracing::warn!(?err, path = %destination.display(), "no se pudo escribir la miniatura");
            None
        }
    }
}

/// Huella corta y estable de una ruta, para distinguir miniaturas homónimas.
///
/// No necesita ser criptográfica: solo tiene que dar el mismo valor para la
/// misma ruta —si no, reimportar dejaría miniaturas huérfanas— y valores
/// distintos para rutas distintas con la frecuencia suficiente. FNV-1a de 64
/// bits cumple las dos cosas en diez líneas y sin dependencias.
fn path_digest(path: &Path) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    path.to_string_lossy()
        .bytes()
        .fold(OFFSET, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(PRIME))
}

/// Convierte un error en la línea que verá el usuario.
fn failure(path: &Path, err: &AppError) -> FailedImport {
    let name = path
        .file_name()
        .map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned());

    tracing::warn!(?err, path = %path.display(), "no se pudo importar la imagen");
    FailedImport { name, reason: err.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_extensiones_de_imagen_se_reconocen() {
        assert!(looks_like_an_image(Path::new(r"C:\x\foto.png")));
        assert!(looks_like_an_image(Path::new(r"C:\x\foto.jpg")));
        assert!(looks_like_an_image(Path::new(r"C:\x\foto.webp")));
    }

    #[test]
    fn la_extension_no_distingue_mayusculas() {
        // Windows las escribe como le parece, y una captura de un móvil suele
        // llegar como `.JPG`.
        assert!(looks_like_an_image(Path::new(r"C:\x\FOTO.JPG")));
        assert!(looks_like_an_image(Path::new(r"C:\x\foto.PNG")));
    }

    #[test]
    fn lo_que_no_es_imagen_se_queda_fuera() {
        // El caso que importa: la propia base de datos vive en la carpeta de
        // configuración, pero un `.sqlite` o un `.txt` en la de salida no debe
        // intentar decodificarse.
        assert!(!looks_like_an_image(Path::new(r"C:\x\library.sqlite")));
        assert!(!looks_like_an_image(Path::new(r"C:\x\notas.txt")));
        assert!(!looks_like_an_image(Path::new(r"C:\x\video.mp4")));
        assert!(!looks_like_an_image(Path::new(r"C:\x\sin_extension")));
    }

    #[test]
    fn los_gif_que_genera_snat_no_se_intentan() {
        // HU-11 convierte grabaciones a GIF y las deja en esta misma carpeta.
        // Son animaciones, no capturas, y `image` está compilado sin soporte de
        // GIF: intentarlas daba un `Unsupported(Gif)` en cada escaneo.
        //
        // Salió corriendo el escaneo contra la carpeta real, no pensándolo.
        assert!(!looks_like_an_image(Path::new(r"C:\x\Snat_2026-08-24_09-08-29.gif")));
    }

    #[test]
    fn solo_se_ofrecen_formatos_que_se_pueden_decodificar() {
        // La lista tiene que seguir a las features de `image` en Cargo.toml. Si
        // alguien añade una extensión sin añadir la feature, el usuario elige un
        // archivo y le sale un error que no entiende.
        assert_eq!(EXTENSIONS, ["png", "jpg", "jpeg", "bmp", "webp"]);
    }

    #[test]
    fn la_huella_de_una_ruta_es_estable() {
        let ruta = Path::new(r"C:\Capturas\diagrama.png");

        assert_eq!(path_digest(ruta), path_digest(ruta));
    }

    #[test]
    fn dos_rutas_homonimas_dan_huellas_distintas() {
        // Es la razón de ser de la huella: sin ella, la miniatura de la segunda
        // pisaría la de la primera y la galería enseñaría la imagen equivocada.
        let una = Path::new(r"C:\Trabajo\diagrama.png");
        let otra = Path::new(r"C:\Personal\diagrama.png");

        assert_ne!(path_digest(una), path_digest(otra));
    }

    #[test]
    fn una_imagen_importada_se_llama_importada() {
        assert_eq!(CaptureSource::Imported.label(), "Importada");
    }
}
