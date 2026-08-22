//! Errores del núcleo.

use std::path::PathBuf;

/// Alias de `Result` con [`CoreError`] por defecto.
pub type Result<T, E = CoreError> = std::result::Result<T, E>;

/// Fallos que puede producir el núcleo de Snat.
///
/// Se usa `thiserror` (y no `anyhow`) porque `snat-core` es una biblioteca: quien
/// la consume necesita poder distinguir los casos, no solo mostrar un mensaje.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CoreError {
    /// El sistema no expone un directorio de configuración para el usuario actual.
    #[error("no se pudo determinar el directorio de configuración del usuario")]
    NoConfigDir,

    /// Fallo de lectura o escritura sobre una ruta concreta.
    #[error("error de E/S en {path}")]
    Io {
        /// Ruta implicada en la operación fallida.
        path: PathBuf,
        /// Causa subyacente.
        #[source]
        source: std::io::Error,
    },

    /// El archivo existe pero su contenido no es JSON válido para el tipo esperado.
    #[error("no se pudo interpretar {path}")]
    Parse {
        /// Archivo que no se pudo interpretar.
        path: PathBuf,
        /// Causa subyacente.
        #[source]
        source: serde_json::Error,
    },

    /// Un valor de configuración está fuera del rango admitido.
    #[error("valor inválido para «{field}»: {reason}")]
    InvalidValue {
        /// Campo afectado.
        field: &'static str,
        /// Explicación legible para el usuario.
        reason: String,
    },
}

impl CoreError {
    /// Construye un [`CoreError::Io`] asociado a una ruta.
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io { path: path.into(), source }
    }

    /// Construye un [`CoreError::InvalidValue`].
    pub fn invalid(field: &'static str, reason: impl Into<String>) -> Self {
        Self::InvalidValue { field, reason: reason.into() }
    }
}
