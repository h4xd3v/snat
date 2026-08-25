//! Grabación de pantalla de Snat (HU-08).
//!
//! Captura el escritorio en vivo y lo codifica a MP4 con H.264 empujando los
//! fotogramas a un FFmpeg que corre como proceso aparte.
//!
//! ```no_run
//! use snat_record::{Recording, RecordingSettings};
//!
//! let settings = RecordingSettings::default();
//! let mut recording = Recording::start(&settings, None)?;
//!
//! recording.pause()?;
//! recording.resume()?;
//!
//! let finished = recording.stop()?;
//! println!("{} ({:?})", finished.path.display(), finished.duration);
//! # Ok::<(), snat_record::RecordError>(())
//! ```
//!
//! # Por qué FFmpeg va aparte
//!
//! Enlazarlo obligaría a arrastrar toda su cadena de compilación en Windows y
//! sus licencias afectarían al binario de Snat. Como proceso acompañante, lo
//! único que cruza es un flujo de píxeles por una tubería. Ver [`ffmpeg`].
//!
//! # El sonido va por otro lado
//!
//! El micrófono y el audio del sistema (HU-10) **no** viajan por esta tubería:
//! se graban aparte y se juntan con el vídeo al cerrar. Ver [`audio`].
//!
//! # Lo que todavía no hace
//!
//! Ni cámara ni recorte a una región: llegan en el bloque 4c de la fase. Esto
//! graba un monitor entero. Lo grabado sí se puede convertir a GIF; ver
//! [`gif`].

pub mod audio;
pub mod camera;
pub mod com;
pub mod encoder;
pub mod error;
pub mod ffmpeg;
pub mod gif;
pub mod narration;
pub mod recorder;
pub mod session;
pub mod slideshow;
pub mod trim;
pub mod webm;

pub use audio::{Origin as AudioOrigin, Sources as AudioSources};
pub use encoder::StreamSpec;
pub use error::{RecordError, Result};
pub use gif::{GifOptions, convert as to_gif};
pub use narration::Narration;
pub use recorder::{Finished, Recording};
pub use session::{State, format_duration};
pub use slideshow::{SlideshowOptions, build as build_slideshow};
pub use trim::{Span, keep as trim_keep, remove as trim_remove};
pub use webm::{WebmOptions, convert as to_webm};
// Los ajustes son configuración persistente y viven en el núcleo; se
// reexportan para que quien use el grabador no tenga que ir a buscarlos.
pub use snat_core::{MAX_FPS, Quality, RecordingSettings};
