//! Errores de la grabación.

use std::path::PathBuf;

/// Alias de `Result` con [`RecordError`] por defecto.
pub type Result<T, E = RecordError> = std::result::Result<T, E>;

/// Fallos que puede producir una grabación.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RecordError {
    /// No hay una copia utilizable de FFmpeg.
    ///
    /// Se distingue del resto porque tiene arreglo y el usuario puede
    /// provocarlo: sin conexión la primera vez, no hay de dónde bajarlo.
    #[error("no se encontró FFmpeg y no se pudo descargar: {reason}")]
    NoFfmpeg {
        /// Motivo del fallo al buscarlo o descargarlo.
        reason: String,
    },

    /// FFmpeg no arrancó.
    #[error("no se pudo lanzar FFmpeg desde {path}")]
    Spawn {
        /// Ruta del ejecutable que se intentó lanzar.
        path: PathBuf,
        /// Causa subyacente.
        #[source]
        source: std::io::Error,
    },

    /// FFmpeg terminó con error.
    ///
    /// Lleva la salida de error del proceso, que es lo único que explica de
    /// verdad por qué una codificación se cae.
    #[error("FFmpeg terminó con error: {details}")]
    Encoding {
        /// Lo que FFmpeg dejó dicho.
        details: String,
    },

    /// Se perdió la tubería hacia FFmpeg antes de terminar.
    #[error("se cortó la comunicación con FFmpeg a mitad de la grabación")]
    BrokenPipe(#[source] std::io::Error),

    /// El motor de captura de Windows falló.
    #[error("la captura de pantalla falló durante la grabación: {reason}")]
    Capture {
        /// Motivo devuelto por el sistema.
        reason: String,
    },

    /// Se pidió una operación que no encaja con el estado actual.
    ///
    /// Por ejemplo, pausar sin estar grabando. Es un fallo de la interfaz, no
    /// del usuario, pero conviene que no pase inadvertido.
    #[error("no se puede {action} ahora mismo")]
    WrongState {
        /// Lo que se intentó hacer.
        action: &'static str,
    },

    /// Ya hay una grabación en marcha.
    #[error("ya hay una grabación en curso")]
    AlreadyRecording,

    /// Fallo del núcleo: ajustes fuera de rango o rutas irresolubles.
    #[error(transparent)]
    Core(#[from] snat_core::CoreError),

    /// No hay cámara, o no se puede abrir.
    ///
    /// Como con el audio, no es un fallo del programa: un sobremesa sin webcam
    /// es un sobremesa normal, y que la tenga cogida una videollamada es lo más
    /// corriente del mundo. La grabación sigue, sin cámara.
    #[error("no se pudo usar la cámara: {reason}")]
    NoCamera {
        /// Lo que dijo el sistema.
        reason: String,
    },

    /// La cámara se abrió pero no entrega imagen.
    #[error("la cámara falló durante la grabación: {reason}")]
    Camera {
        /// Motivo.
        reason: String,
    },

    /// No hay dispositivo para la fuente de audio pedida.
    ///
    /// Se distingue del resto porque no es un fallo del programa: un equipo sin
    /// micrófono es un equipo normal. La grabación sigue, sin esa pista.
    #[error("no hay dispositivo de audio para el {origin}")]
    NoAudioDevice {
        /// Fuente que se intentó abrir.
        origin: &'static str,
    },

    /// El sistema de audio rechazó la captura.
    #[error("no se pudo grabar el {origin}: {reason}")]
    AudioDevice {
        /// Fuente implicada.
        origin: &'static str,
        /// Lo que dijo Windows.
        reason: String,
    },

    /// Fallo escribiendo el audio intermedio.
    #[error("no se pudo escribir el audio de la grabación")]
    Audio(#[source] std::io::Error),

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

impl RecordError {
    /// Construye un [`RecordError::Io`] asociado a una ruta.
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io { path: path.into(), source }
    }

    /// Construye un [`RecordError::Capture`] a partir de cualquier motivo legible.
    pub fn capture(reason: impl std::fmt::Display) -> Self {
        Self::Capture { reason: reason.to_string() }
    }
}
