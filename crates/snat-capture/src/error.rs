//! Errores del motor de captura.

use std::path::PathBuf;

use snat_core::Rect;

/// Alias de `Result` con [`CaptureError`] por defecto.
pub type Result<T, E = CaptureError> = std::result::Result<T, E>;

/// Fallos que puede producir una captura.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CaptureError {
    /// El sistema no reporta ningún monitor activo.
    ///
    /// Ocurre en sesiones RDP desconectadas y con todos los monitores dormidos.
    #[error("el sistema no reporta ningún monitor activo")]
    NoMonitors,

    /// Se pidió un monitor que ya no existe (desconectado entre la enumeración y la captura).
    #[error("no existe ningún monitor con identificador {id}")]
    MonitorNotFound {
        /// Identificador solicitado.
        id: u32,
    },

    /// Se pidió una ventana que ya no existe (cerrada entre la enumeración y la captura).
    #[error("la ventana ya no está abierta")]
    WindowNotFound {
        /// Identificador solicitado.
        id: u32,
    },

    /// El portapapeles de Windows no aceptó la imagen.
    ///
    /// Suele ocurrir cuando otra aplicación lo tiene bloqueado.
    #[error("no se pudo copiar al portapapeles: {reason}")]
    Clipboard {
        /// Motivo devuelto por el sistema.
        reason: String,
    },

    /// El sistema no dejó leer el puntero del ratón.
    ///
    /// No impide capturar: la imagen sale sin cursor y el fallo se registra.
    #[error("no se pudo leer el puntero del ratón: {reason}")]
    Cursor {
        /// Motivo devuelto por el sistema.
        reason: String,
    },

    /// La región pedida no se solapa con ningún monitor.
    #[error(
        "la región de {}×{} en ({}, {}) queda fuera del escritorio",
        .region.width, .region.height, .region.x, .region.y
    )]
    RegionOutsideDesktop {
        /// Región solicitada, en coordenadas del escritorio virtual.
        region: Rect,
    },

    /// Las capturas no se pudieron coser en una sola imagen (HU-04, HU-05).
    #[error("no se pudieron unir las capturas: {reason}")]
    Stitch {
        /// Qué impidió el cosido.
        reason: String,
    },

    /// Se pidió una región vacía.
    #[error("la región seleccionada no tiene superficie")]
    EmptyRegion,

    /// Fallo del backend de captura del sistema operativo.
    #[error("el subsistema de captura de Windows falló")]
    Backend(#[from] xcap::XCapError),

    /// Fallo al codificar la imagen al formato pedido.
    #[error("no se pudo codificar la imagen")]
    Encode(#[from] image::ImageError),

    /// La imagen recibida de fuera no se pudo decodificar.
    ///
    /// La produce el editor al exportar: lo que llega del WebView es un PNG que
    /// esta parte del código no generó y por tanto no puede dar por bueno.
    #[error("la imagen recibida no es un PNG válido")]
    Decode(#[source] image::ImageError),

    /// El formato solicitado todavía no tiene codificador.
    #[error("el formato «{0}» aún no está soportado")]
    UnsupportedFormat(&'static str),

    /// Fallo de escritura en disco.
    #[error("error de E/S en {path}")]
    Io {
        /// Ruta implicada.
        path: PathBuf,
        /// Causa subyacente.
        #[source]
        source: std::io::Error,
    },
}

impl CaptureError {
    /// Construye un [`CaptureError::Io`] asociado a una ruta.
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io { path: path.into(), source }
    }

    /// Construye un [`CaptureError::Cursor`] a partir de cualquier motivo legible.
    pub fn cursor(reason: impl std::fmt::Display) -> Self {
        Self::Cursor { reason: reason.to_string() }
    }
}
