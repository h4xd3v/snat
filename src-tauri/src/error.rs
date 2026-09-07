//! Errores que cruzan el puente IPC hacia la interfaz.

use serde::Serialize;

/// Alias de `Result` para los comandos de Tauri.
pub type Result<T, E = AppError> = std::result::Result<T, E>;

/// Fallo de un comando, en una forma que el frontend puede mostrar.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// Fallo del motor de captura.
    #[error(transparent)]
    Capture(#[from] snat_capture::CaptureError),

    /// Fallo del núcleo (configuración, rutas).
    #[error(transparent)]
    Core(#[from] snat_core::CoreError),

    /// Fallo de la propia capa de Tauri.
    #[error(transparent)]
    Tauri(#[from] tauri::Error),

    /// La subida para obtener un enlace no salió (HU-28).
    ///
    /// Lleva el motivo entero —incluido un trozo de lo que contestara el
    /// servidor— porque es un fallo que casi siempre se arregla cambiando algo
    /// de la configuración, y sin saber qué contestó no hay por dónde empezar.
    #[error("no se pudo subir: {reason}")]
    Upload {
        /// Qué salió mal.
        reason: String,
    },

    /// Fallo de escritura de la vista previa.
    #[error("no se pudo escribir la vista previa en {path}")]
    Preview {
        /// Ruta implicada.
        path: String,
        /// Causa subyacente.
        #[source]
        source: std::io::Error,
    },

    /// No se pudo abrir la ruta en el Explorador de Windows.
    #[error("no se pudo abrir {path} en el Explorador: {reason}")]
    Opener {
        /// Ruta implicada.
        path: String,
        /// Motivo devuelto por el sistema.
        reason: String,
    },

    /// Una tarea en segundo plano se interrumpió antes de terminar.
    #[error("la tarea de captura no llegó a terminar: {reason}")]
    Task {
        /// Motivo del runtime asíncrono.
        reason: String,
    },

    /// Se pidió un preset que ya no está en la configuración.
    #[error("el preset «{id}» ya no existe")]
    PresetNotFound {
        /// Identificador solicitado.
        id: String,
    },

    /// Se pidió enviar la captura a un destino que no está en el catálogo.
    ///
    /// Solo puede pasar si la interfaz y el catálogo se desincronizan; la lista
    /// de botones sale del propio catálogo.
    #[error("no existe el destino «{id}»")]
    UnknownDestination { id: String },

    /// El overlay respondió sin tener un escritorio congelado que recortar.
    ///
    /// Ocurre si la selección llega después de que el overlay se cerrara.
    #[error("la selección caducó; vuelve a lanzar la captura")]
    NoPendingCapture,

    /// Fallo de la biblioteca de capturas.
    #[error(transparent)]
    Library(#[from] snat_library::LibraryError),

    /// Fallo del reconocimiento de texto (HU-23).
    #[error(transparent)]
    Ocr(#[from] snat_ocr::OcrError),

    /// Fallo de la grabación de vídeo (HU-08).
    #[error(transparent)]
    Record(#[from] snat_record::RecordError),

    /// Se pidió algo de una grabación que no existe.
    #[error("no hay ninguna grabación en curso")]
    NoRecording,

    /// La biblioteca no está disponible en esta sesión.
    ///
    /// Ocurre si el archivo no se pudo abrir al arrancar. Snat sigue capturando;
    /// solo la galería queda fuera de servicio.
    #[error("la biblioteca de capturas no está disponible en esta sesión")]
    NoLibrary,

    /// El editor mandó algo que no se puede exportar.
    #[error("no se pudo exportar la edición: {reason}")]
    Export {
        /// Qué tenía de malo lo recibido.
        reason: String,
    },

    /// Un archivo o carpeta del disco no se pudo leer.
    ///
    /// Sale al importar imágenes: la carpeta puede no tener permisos, o el
    /// archivo haberse movido entre que se listó y se abrió. Lleva la ruta
    /// porque cuando se traen veinte imágenes de golpe, saber cuál falló es la
    /// mitad de la respuesta.
    #[error("no se pudo leer {path}: {reason}")]
    Io {
        /// Qué se intentaba leer.
        path: String,
        /// Lo que dijo el sistema.
        reason: String,
    },

    /// Se pidió algo que no encaja con el momento en que se pidió.
    ///
    /// Por ejemplo, seguir una panorámica que no se abrió. Suele ser un fallo de
    /// la interfaz y no del usuario, pero conviene que no pase inadvertido.
    #[error("no se puede {action} ahora mismo")]
    WrongState {
        /// Lo que se intentó hacer.
        action: &'static str,
    },

    /// Se pidió la versión editada de una captura que no tiene ninguna guardada.
    ///
    /// Lleva el remedio en el mensaje porque el caso típico es una edición
    /// guardada con una versión de Snat anterior a la HU-34: el documento está,
    /// pero la imagen aplanada no, y la única forma de tenerla es volver a
    /// guardar desde el editor.
    #[error(
        "la captura {id} no tiene ninguna versión editada guardada; ábrela con «Anotar» y pulsa «Guardar edición»"
    )]
    NoEdition {
        /// Identificador de la captura en la biblioteca.
        id: i64,
    },

    /// La función existe en el plan pero todavía no está implementada.
    #[error("{feature}")]
    NotImplemented {
        /// Explicación para el usuario.
        feature: &'static str,
    },
}

impl AppError {
    /// Categoría estable que el frontend puede usar para decidir qué mostrar.
    ///
    /// El mensaje puede cambiar de redacción; esta etiqueta no.
    fn kind(&self) -> &'static str {
        match self {
            Self::Capture(_) => "capture",
            Self::Core(_) => "config",
            Self::Tauri(_) => "ui",
            Self::Upload { .. } => "upload",
            Self::Preview { .. } => "preview",
            Self::Opener { .. } => "opener",
            Self::Task { .. } => "task",
            Self::PresetNotFound { .. } => "preset",
            Self::NoPendingCapture => "expired",
            Self::UnknownDestination { .. } => "destination",
            Self::Export { .. } => "export",
            Self::Io { .. } => "io",
            Self::Library(_) => "library",
            Self::NoLibrary => "no-library",
            Self::Ocr(_) => "ocr",
            Self::Record(_) => "record",
            Self::NoRecording => "no-recording",
            Self::WrongState { .. } => "wrong-state",
            Self::NoEdition { .. } => "no-edition",
            Self::NotImplemented { .. } => "unsupported",
        }
    }

    /// Cadena de causas, de la más externa a la más interna.
    ///
    /// `thiserror` no la incluye en `Display`, y sin ella los errores del sistema
    /// llegan a la interfaz como mensajes genéricos e inútiles para diagnosticar.
    fn causes(&self) -> Vec<String> {
        let mut causes = Vec::new();
        let mut current = std::error::Error::source(self);
        while let Some(err) = current {
            causes.push(err.to_string());
            current = err.source();
        }
        causes
    }
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct as _;

        let mut state = serializer.serialize_struct("AppError", 3)?;
        state.serialize_field("kind", self.kind())?;
        state.serialize_field("message", &self.to_string())?;
        state.serialize_field("causes", &self.causes())?;
        state.end()
    }
}

#[cfg(test)]
mod tests {
    use snat_capture::CaptureError;

    use super::*;

    #[test]
    fn capture_failures_are_tagged_as_capture() {
        let err = AppError::from(CaptureError::NoMonitors);
        assert_eq!(err.kind(), "capture");
    }

    #[test]
    fn serialized_error_carries_kind_and_message() {
        let err = AppError::from(CaptureError::NoMonitors);
        let json = serde_json::to_value(&err).unwrap();

        assert_eq!(json["kind"], "capture");
    }

    #[test]
    fn serialized_error_message_is_human_readable() {
        let err = AppError::from(CaptureError::MonitorNotFound { id: 42 });
        let json = serde_json::to_value(&err).unwrap();

        assert_eq!(json["message"], "no existe ningún monitor con identificador 42");
    }

    #[test]
    fn causes_expose_the_underlying_error_chain() {
        let source = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "acceso denegado");
        let err = AppError::Preview { path: "C:\\tmp\\x.png".to_owned(), source };

        assert_eq!(err.causes(), vec!["acceso denegado".to_owned()]);
    }

    #[test]
    fn an_expired_selection_is_tagged_so_the_ui_can_retry() {
        assert_eq!(AppError::NoPendingCapture.kind(), "expired");
    }

    #[test]
    fn a_rejected_export_is_tagged_so_the_editor_can_explain_itself() {
        let err = AppError::Export { reason: "imagen vacía".to_owned() };
        assert_eq!(err.kind(), "export");
    }

    #[test]
    fn an_unimplemented_feature_explains_itself() {
        let err = AppError::NotImplemented { feature: "llega más adelante" };
        assert_eq!(err.to_string(), "llega más adelante");
    }
}
