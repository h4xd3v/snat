//! Núcleo compartido de Snat.
//!
//! Este crate no depende de Windows ni de Tauri: contiene los tipos que viajan
//! entre el motor de captura, la biblioteca y la interfaz, además de la
//! configuración persistente y los presets.
//!
//! ```
//! use snat_core::{Config, ImageFormat};
//!
//! let config = Config::default();
//! assert_eq!(config.output.format, ImageFormat::Png);
//! ```

pub mod config;
pub mod error;
pub mod geometry;
pub mod paths;
pub mod preset;
pub mod upload;
pub mod video;

pub use config::{
    CaptureConfig, Config, HotkeyConfig, ImageFormat, OutputConfig, WatermarkConfig,
    WatermarkCorner, WatermarkStyle,
};
pub use error::{CoreError, Result};
pub use geometry::Rect;
pub use preset::{CaptureKind, Destination, Preset};
pub use upload::{Header, UploadConfig};
pub use video::{Corner, MAX_FPS, Overlay, Quality, RecordingSettings, SCALE_RANGE, Shape};
