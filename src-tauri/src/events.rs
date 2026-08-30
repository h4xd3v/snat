//! Nombres de los eventos que el backend emite hacia la interfaz.
//!
//! Están en un solo sitio para que Rust y TypeScript no se desincronicen: el
//! reflejo de este módulo es `ui/src/lib/ipc.ts`.

/// Una captura terminó bien. Carga un [`crate::flow::CaptureOutcome`].
pub const CAPTURE_DONE: &str = "snat://capture-done";

/// Una captura falló. Carga un `AppError` serializado.
pub const CAPTURE_FAILED: &str = "snat://capture-failed";

/// Hay que abrir el editor con esta imagen. Carga un [`crate::flow::CaptureOutcome`].
///
/// Va aparte de [`CAPTURE_DONE`] porque dice otra cosa. «Capturar» deja que el
/// ajuste «abrir el editor tras capturar» decida qué se ve; esto lo pidió el
/// usuario directamente —«abrir desde el portapapeles», «abrir la última»— y
/// entonces el editor se abre porque lo ha pedido, no porque un ajuste lo diga.
pub const OPEN_EDITOR: &str = "snat://open-editor";

/// Queda un segundo menos de cuenta regresiva. Carga los segundos restantes (`u8`).
pub const COUNTDOWN_TICK: &str = "snat://countdown-tick";

/// La cuenta regresiva se canceló. Sin carga.
pub const COUNTDOWN_CANCELLED: &str = "snat://countdown-cancelled";

/// La configuración cambió desde fuera de la interfaz. Carga la `Config` nueva.
pub const CONFIG_CHANGED: &str = "snat://config-changed";

/// La grabación arrancó, se pausó, se reanudó o terminó.
///
/// Carga un `RecordingStatus`, o `null` cuando ya no hay grabación.
pub const RECORDING_CHANGED: &str = "snat://recording-changed";
