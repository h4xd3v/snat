//! Rutas estándar de Snat en el sistema de archivos.
//!
//! Todo lo que escribe Snat vive bajo `%APPDATA%\snat` (configuración y base de
//! datos) o bajo la carpeta de imágenes del usuario (capturas guardadas).

use std::path::{Path, PathBuf};

use directories::{BaseDirs, UserDirs};

use crate::error::{CoreError, Result};

/// Nombre de la carpeta de la aplicación dentro de los directorios del sistema.
const APP_DIR: &str = "snat";

/// Directorio de configuración: `%APPDATA%\snat`.
///
/// # Errors
///
/// Devuelve [`CoreError::NoConfigDir`] si el sistema no expone un directorio de
/// datos de usuario (perfiles corruptos o entornos de servicio sin perfil).
pub fn config_dir() -> Result<PathBuf> {
    let base = BaseDirs::new().ok_or(CoreError::NoConfigDir)?;
    Ok(base.config_dir().join(APP_DIR))
}

/// Ruta del archivo de configuración principal.
///
/// # Errors
///
/// Igual que [`config_dir`].
pub fn config_file() -> Result<PathBuf> {
    Ok(config_dir()?.join("config.json"))
}

/// Ruta de la base de datos de la biblioteca de capturas (Fase 3).
///
/// # Errors
///
/// Igual que [`config_dir`].
pub fn library_db() -> Result<PathBuf> {
    Ok(config_dir()?.join("library.sqlite"))
}

/// Carpeta de miniaturas de la biblioteca: `%APPDATA%\snat\miniaturas`.
///
/// Van junto a la base de datos y no junto a las capturas a propósito: son
/// caché, no documentos del usuario. Si se borran, la biblioteca sigue
/// funcionando y la galería enseña el hueco.
///
/// # Errors
///
/// Igual que [`config_dir`].
pub fn thumbnails_dir() -> Result<PathBuf> {
    Ok(config_dir()?.join("miniaturas"))
}

/// Carpeta con la imagen aplanada de cada edición guardada: `%APPDATA%\snat\editadas`.
///
/// Va junto a las miniaturas y por el mismo motivo: es una copia derivada, no
/// un documento del usuario. El archivo de la captura sigue siendo el original;
/// esto es lo que permite **copiar la versión editada** desde la galería sin
/// tener que abrir el editor y volver a dibujarla (HU-34).
///
/// # Errors
///
/// Igual que [`config_dir`].
pub fn edited_dir() -> Result<PathBuf> {
    Ok(config_dir()?.join("editadas"))
}

/// Carpeta de logos para la marca de agua: `%APPDATA%\snat\logos` (HU-32).
///
/// Van junto a la configuración y no junto a las capturas porque **son del
/// programa, no del usuario**: son la fuente de una opción, no documentos que
/// alguien vaya a abrir. Si acabaran mezclados con las capturas, el escaneo de
/// la biblioteca los indexaría como si fueran una más.
///
/// # Errors
///
/// Igual que [`config_dir`].
pub fn logos_dir() -> Result<PathBuf> {
    Ok(config_dir()?.join("logos"))
}

/// Carpeta por defecto donde se guardan las capturas: `<Imágenes>\Snat`.
///
/// # Errors
///
/// Devuelve [`CoreError::NoConfigDir`] si no se puede resolver el perfil del
/// usuario. Si el perfil existe pero no tiene carpeta de imágenes, cae en
/// `<home>\Pictures\Snat`.
pub fn default_output_dir() -> Result<PathBuf> {
    let dirs = UserDirs::new().ok_or(CoreError::NoConfigDir)?;
    let pictures =
        dirs.picture_dir().map_or_else(|| dirs.home_dir().join("Pictures"), Path::to_path_buf);
    Ok(pictures.join("Snat"))
}

/// Crea el directorio si no existe.
///
/// # Errors
///
/// Devuelve [`CoreError::Io`] si el directorio no se puede crear.
pub fn ensure_dir(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).map_err(|source| CoreError::io(dir, source))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_file_lives_inside_config_dir() {
        let dir = config_dir().unwrap();
        let file = config_file().unwrap();
        assert_eq!(file.parent(), Some(dir.as_path()));
    }

    #[test]
    fn config_dir_is_named_after_the_app() {
        let dir = config_dir().unwrap();
        assert_eq!(dir.file_name().and_then(|n| n.to_str()), Some(APP_DIR));
    }

    #[test]
    fn thumbnails_live_next_to_the_database() {
        assert_eq!(thumbnails_dir().unwrap().parent(), Some(config_dir().unwrap().as_path()));
    }

    #[test]
    fn default_output_dir_ends_in_snat() {
        let dir = default_output_dir().unwrap();
        assert_eq!(dir.file_name().and_then(|n| n.to_str()), Some("Snat"));
    }

    #[test]
    fn ensure_dir_creates_nested_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let nested = tmp.path().join("a").join("b");
        ensure_dir(&nested).unwrap();
        assert!(nested.is_dir());
    }

    #[test]
    fn ensure_dir_is_idempotent() {
        let tmp = tempfile::tempdir().unwrap();
        ensure_dir(tmp.path()).unwrap();
        assert!(ensure_dir(tmp.path()).is_ok());
    }
}
