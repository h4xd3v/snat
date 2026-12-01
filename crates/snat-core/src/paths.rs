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

/// Una ruta que **no exista todavía**, a partir de la pedida.
///
/// Si no hay nada en esa ruta se devuelve tal cual. Si lo hay, se le añade
/// ` (2)`, ` (3)`… al nombre, antes de la extensión, como hace el Explorador de
/// Windows al pegar dos veces el mismo archivo: `Snat_…_12-00-00 (2).png`.
///
/// # Por qué hace falta
///
/// La plantilla de nombre de fábrica va al segundo. Dos capturas en el mismo
/// segundo —un agente por MCP las hace sin despeinarse, y una persona con el
/// atajo también puede— daban **la misma ruta**, y la segunda pisaba a la
/// primera sin aviso: una pantalla completa de medio mega sustituida por una
/// región de 1×1 (incidencia 0009). Se arregla aquí y no cambiando la
/// plantilla porque la plantilla es del usuario, y porque con milisegundos el
/// problema solo se haría más raro, no imposible.
///
/// Mira el disco en el momento de preguntar: entre esto y el guardado podría
/// colarse otro proceso, pero los dos caminos que escriben capturas —la
/// aplicación y el MCP— van uno detrás de otro dentro de cada proceso.
#[must_use]
pub fn unique_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }

    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let extension = path.extension().map(|e| format!(".{}", e.to_string_lossy()));
    let parent = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);

    (2..)
        .map(|n| parent.join(format!("{stem} ({n}){}", extension.as_deref().unwrap_or(""))))
        .find(|candidate| !candidate.exists())
        .unwrap_or_else(|| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn una_ruta_libre_se_devuelve_tal_cual() {
        let tmp = tempfile::tempdir().unwrap();
        let ruta = tmp.path().join("Snat_2026-11-21_19-22-01.png");
        assert_eq!(unique_path(&ruta), ruta);
    }

    #[test]
    fn una_ruta_ocupada_recibe_un_numero_antes_de_la_extension() {
        let tmp = tempfile::tempdir().unwrap();
        let ruta = tmp.path().join("Snat_2026-11-21_19-22-01.png");
        std::fs::write(&ruta, b"primera").unwrap();

        let libre = unique_path(&ruta);

        assert_eq!(libre, tmp.path().join("Snat_2026-11-21_19-22-01 (2).png"));
        assert_eq!(std::fs::read(&ruta).unwrap(), b"primera", "la primera no se toca");
    }

    #[test]
    fn el_numero_sigue_subiendo_mientras_haya_ocupadas() {
        let tmp = tempfile::tempdir().unwrap();
        let ruta = tmp.path().join("captura.png");
        std::fs::write(&ruta, b"1").unwrap();
        std::fs::write(tmp.path().join("captura (2).png"), b"2").unwrap();

        assert_eq!(unique_path(&ruta), tmp.path().join("captura (3).png"));
    }

    #[test]
    fn una_ruta_sin_extension_tambien_se_numera() {
        let tmp = tempfile::tempdir().unwrap();
        let ruta = tmp.path().join("captura");
        std::fs::write(&ruta, b"1").unwrap();

        assert_eq!(unique_path(&ruta), tmp.path().join("captura (2)"));
    }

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
