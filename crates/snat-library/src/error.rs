//! Errores de la biblioteca.

use std::path::PathBuf;

/// Alias de `Result` con [`LibraryError`] por defecto.
pub type Result<T, E = LibraryError> = std::result::Result<T, E>;

/// Fallos que puede producir la biblioteca de capturas.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum LibraryError {
    /// La base de datos no se pudo abrir, leer o escribir.
    #[error("la biblioteca de capturas falló")]
    Database(#[from] rusqlite::Error),

    /// El archivo de base de datos no se pudo crear en su carpeta.
    #[error("no se pudo preparar la biblioteca en {path}")]
    Open {
        /// Ruta del archivo de base de datos.
        path: PathBuf,
        /// Causa subyacente.
        #[source]
        source: rusqlite::Error,
    },

    /// Fallo del núcleo al resolver la ruta de la base de datos.
    #[error(transparent)]
    Core(#[from] snat_core::CoreError),

    /// Una fila guardada no se puede interpretar.
    ///
    /// Solo debería ocurrir si algo externo modifica la base de datos, pero
    /// distinguirlo de un fallo de SQLite ahorra mucho tiempo al diagnosticar.
    #[error("la fila {id} de la biblioteca está corrupta: {reason}")]
    Corrupt {
        /// Identificador de la captura afectada.
        id: i64,
        /// Qué tenía de malo.
        reason: String,
    },

    /// Se pidió una captura que ya no está indexada.
    #[error("la captura {id} ya no está en la biblioteca")]
    NotFound {
        /// Identificador solicitado.
        id: i64,
    },

    /// Una etiqueta no tiene un nombre utilizable.
    #[error("la etiqueta no puede estar en blanco")]
    BlankTag,

    /// Un espacio de trabajo no tiene un nombre utilizable (HU-31).
    #[error("el espacio de trabajo tiene que llevar un nombre")]
    BlankWorkspace,

    /// El nombre del espacio pasa del largo permitido (HU-31).
    ///
    /// Lleva los dos números porque «demasiado largo» sin decir cuánto obliga a
    /// probar a ojo hasta acertar.
    #[error("el nombre del espacio tiene {length} caracteres y el máximo es {max}")]
    WorkspaceNameTooLong {
        /// Largo del nombre rechazado, en caracteres.
        length: usize,
        /// Largo máximo admitido.
        max: usize,
    },

    /// Ya hay un espacio de trabajo con ese nombre (HU-31).
    ///
    /// Se distingue de un fallo cualquiera de SQLite porque tiene arreglo desde
    /// la interfaz: el usuario elige otro nombre y sigue. Un error genérico de
    /// base de datos parecería una avería.
    #[error("ya hay un espacio de trabajo llamado «{name}»")]
    DuplicateWorkspace {
        /// Nombre que se intentó usar.
        name: String,
    },

    /// Se pidió un espacio de trabajo que no existe (HU-31).
    #[error("el espacio de trabajo {id} ya no está en la biblioteca")]
    WorkspaceNotFound {
        /// Identificador solicitado.
        id: i64,
    },
}
