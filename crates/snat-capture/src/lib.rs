//! Motor de captura de pantalla de Snat.
//!
//! Envuelve [Windows Graphics Capture] a través de `xcap` y expone una API que
//! no filtra tipos del sistema operativo: el resto de Snat trabaja con
//! [`Screenshot`] y [`snat_core::Rect`].
//!
//! ```no_run
//! use snat_capture::capture_primary;
//! use snat_core::ImageFormat;
//!
//! let shot = capture_primary()?;
//! let png = shot.encode(ImageFormat::Png, 90)?;
//! println!("{} bytes", png.len());
//! # Ok::<(), snat_capture::CaptureError>(())
//! ```
//!
//! # Limitaciones conocidas
//!
//! - La ruta WGC de `xcap` desactiva el puntero del ratón, así que no aparece en
//!   los píxeles capturados. Cuando la configuración lo pide, [`cursor`] lo lee
//!   por separado y lo compone encima.
//! - En Windows 10 anteriores a 20H1 la captura puede mostrar el borde amarillo
//!   de WGC, porque `SetIsBorderRequired(false)` no existe en esas versiones.
//!
//! [Windows Graphics Capture]: https://learn.microsoft.com/windows/uwp/audio-video-camera/screen-capture

pub mod capture;
pub mod clipboard;
pub mod collage;
pub mod cursor;
pub mod dpi;
pub mod error;
pub mod heal;
pub mod monitor;
pub mod panorama;
pub mod pdf;
pub mod screenshot;
pub mod scroll;
pub mod simplify;
pub mod stitch;
pub mod templates;
pub mod text;
pub mod watermark;
pub mod window;

pub use capture::{
    capture_all_monitors, capture_monitor, capture_primary, capture_region, crop_to,
};
pub use clipboard::{copy_image, copy_text, read_image};
pub use collage::{Align, CollageOptions, Layout, combine, place};
pub use cursor::{CursorImage, capture_cursor};
pub use error::{CaptureError, Result};
pub use heal::heal;
pub use monitor::{MonitorInfo, list_monitors, primary_monitor, virtual_desktop_bounds};
pub use panorama::{Panorama, Step as PanoramaStep};
pub use pdf::{encode as encode_pdf, write as write_pdf};
pub use screenshot::{CaptureSource, Screenshot};
pub use scroll::{ScrollOptions, capture_scrolling};
pub use simplify::{Block, Detail, Simplified, SimplifyOptions, simplify};
pub use stitch::{Fingerprint, detect_scroll, stitch};
pub use templates::{Template, apply as apply_template};
pub use window::{WindowInfo, capture_window, list_windows, window_at};
