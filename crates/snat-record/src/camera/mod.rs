//! Cámara web superpuesta a la grabación (HU-09).

pub mod compose;
pub mod device;

pub use compose::{Corner, Frame, Overlay, Shape};
pub use device::{Camera, Device, available};

/// De dónde salen los fotogramas que se superponen al vídeo.
///
/// # Por qué no se usa [`Camera`] directamente
///
/// Componer la cámara y grabar la pantalla son dos cosas que solo se tocan en
/// una línea del escritor, pero es una línea que puede estropear el vídeo
/// entero: basta escribir un byte de más para que FFmpeg parta los fotogramas
/// siguientes por donde no toca.
///
/// Con la fuente detrás de un rasgo, esa línea se puede ejercitar de extremo a
/// extremo —grabar de verdad, superponer, y mirar los píxeles del MP4— sin
/// necesidad de una webcam. Que es lo único que permite comprobarla en un equipo
/// que no tiene ninguna.
pub trait Feed: Send {
    /// El fotograma más reciente, si ya ha llegado alguno.
    fn latest(&self) -> Option<Frame>;
}

impl Feed for Camera {
    fn latest(&self) -> Option<Frame> {
        Self::latest(self)
    }
}
