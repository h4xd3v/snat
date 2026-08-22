//! Errores del reconocimiento de texto.

/// Alias de `Result` con [`OcrError`] por defecto.
pub type Result<T, E = OcrError> = std::result::Result<T, E>;

/// Fallos que puede producir el OCR.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum OcrError {
    /// Windows no tiene ningún idioma de OCR instalado.
    ///
    /// Se distingue del resto a propósito: no es una avería, es que falta un
    /// componente opcional del sistema, y lo que el usuario necesita es saber
    /// dónde instalarlo, no un mensaje de error genérico.
    #[error(
        "Windows no tiene ningún idioma de reconocimiento instalado; \
         añádelo en Configuración › Hora e idioma › Idioma"
    )]
    NoEngine,

    /// Se pidió reconocer una imagen sin píxeles.
    #[error("la imagen no tiene contenido que reconocer")]
    EmptyImage,

    /// El motor de Windows falló.
    #[error("el reconocimiento de texto de Windows falló")]
    Windows(#[from] windows::core::Error),
}
