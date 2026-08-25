//! Audio de la grabación: micrófono y sonido del sistema (HU-10).
//!
//! # Cómo encaja con el vídeo
//!
//! El audio **no** viaja por la misma tubería que los fotogramas. Cada fuente se
//! graba a su propio WAV mientras dura la sesión y, al parar, se juntan con el
//! vídeo en una sola pasada de multiplexado. Ver [`mux`].
//!
//! Grabarlo todo de una vez —empujando fotogramas por la entrada estándar y
//! dejando que FFmpeg abriera además los dispositivos— habría sido menos código,
//! pero:
//!
//! - **La sincronía se arregla al final, no durante.** Al cerrar ya se sabe
//!   cuánto dura de verdad el vídeo y cuánto el audio, y se puede recortar el
//!   que sobre. En una sola pasada habría que acertar a la primera.
//! - **Un fallo del audio no se lleva el vídeo.** Si el micrófono desaparece a
//!   mitad, queda su WAV a medias y el vídeo entero; con una sola pasada, FFmpeg
//!   se cae y no queda nada.
//! - **El audio del sistema no es un dispositivo** que FFmpeg pueda abrir. Ver
//!   [`capture`].
//!
//! # Las dos fuentes son independientes
//!
//! Se puede grabar solo el micrófono, solo el sistema, las dos o ninguna. Con
//! las dos, se mezclan al multiplexar: son dos pistas del mismo momento, no dos
//! opciones.

pub mod capture;
pub mod mux;
pub mod wav;

use std::path::{Path, PathBuf};

pub use capture::{Origin, Track};

use crate::error::Result;

/// Qué fuentes de audio acompañan a la grabación.
///
/// Es lo que el usuario marca en el panel antes de empezar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sources {
    /// Grabar el micrófono predeterminado.
    pub microphone: bool,
    /// Grabar lo que suena por los altavoces.
    pub system: bool,
}

impl Sources {
    /// `true` si no hay que grabar sonido ninguno.
    #[must_use]
    pub const fn silent(&self) -> bool {
        !self.microphone && !self.system
    }

    /// Las fuentes pedidas, en orden estable.
    #[must_use]
    pub fn origins(&self) -> Vec<Origin> {
        let mut origins = Vec::new();
        if self.microphone {
            origins.push(Origin::Microphone);
        }
        if self.system {
            origins.push(Origin::System);
        }
        origins
    }
}

/// El audio de una grabación en curso: una pista por fuente pedida.
#[derive(Default)]
pub struct Recording {
    tracks: Vec<Track>,
}

impl Recording {
    /// Arranca las fuentes pedidas, guardando los WAV junto al vídeo.
    ///
    /// # Por qué un fallo de audio no interrumpe la grabación
    ///
    /// Si el micrófono no se puede abrir —lo tiene cogido otro programa, o no
    /// hay— lo que el usuario quería sigue siendo grabar la pantalla. Se anota
    /// el motivo y se sigue sin esa pista, que es mucho mejor que negarse a
    /// grabar. Quien llame puede mirar [`Recording::started`] para avisar.
    #[must_use]
    pub fn start(sources: Sources, video: &Path) -> Self {
        let tracks = sources
            .origins()
            .into_iter()
            .filter_map(|origin| match Track::start(origin, &side_file(video, origin)) {
                Ok(track) => Some(track),
                Err(err) => {
                    tracing::warn!(fuente = origin.slug(), %err, "no se pudo grabar esta fuente");
                    None
                }
            })
            .collect();

        Self { tracks }
    }

    /// Pausa o reanuda todas las pistas a la vez.
    ///
    /// Va de la mano de la pausa del vídeo: ver [`Track::set_writing`].
    pub fn set_writing(&self, writing: bool) {
        for track in &self.tracks {
            track.set_writing(writing);
        }
    }

    /// Cuántas fuentes están grabando de verdad.
    #[must_use]
    pub fn started(&self) -> usize {
        self.tracks.len()
    }

    /// Para todas las pistas y devuelve los WAV que hayan quedado.
    ///
    /// Las que fallen se descartan con un aviso: media grabación con sonido de
    /// una sola fuente sigue siendo útil.
    #[must_use]
    pub fn stop(self) -> Vec<PathBuf> {
        self.tracks
            .into_iter()
            .filter_map(|track| match track.stop() {
                Ok(path) => Some(path),
                Err(err) => {
                    tracing::warn!(%err, "una pista de audio terminó mal; se descarta");
                    None
                }
            })
            .collect()
    }
}

/// Nombre del WAV de una fuente, al lado del vídeo.
///
/// Va en la misma carpeta y con el mismo nombre base para que se vea de dónde
/// sale, y se borra al multiplexar. Ver [`mux::merge`].
fn side_file(video: &Path, origin: Origin) -> PathBuf {
    let stem = video.file_stem().map_or_else(|| "grabacion".into(), |s| s.to_string_lossy());
    video.with_file_name(format!("{stem}.{}.wav", origin.slug()))
}

/// Borra los WAV intermedios.
///
/// Se llama tras multiplexar, y también cuando el multiplexado falla: son
/// archivos de trabajo y dejarlos sueltos en la carpeta de vídeos del usuario
/// sería basura.
pub fn discard(tracks: &[PathBuf]) {
    for track in tracks {
        if let Err(err) = std::fs::remove_file(track) {
            tracing::debug!(ruta = %track.display(), %err, "no se pudo borrar el audio intermedio");
        }
    }
}

/// Junta el vídeo con las pistas de audio que haya.
///
/// Si no hay ninguna, devuelve el vídeo tal cual sin invocar a FFmpeg.
///
/// # Errors
///
/// Si el multiplexado falla. Ver [`mux::merge`].
pub fn finish(video: &Path, tracks: Vec<PathBuf>) -> Result<PathBuf> {
    if tracks.is_empty() {
        return Ok(video.to_path_buf());
    }

    // Las dos empezaron a la vez: si una acabó antes es que algo se quedó
    // corto, y arrastrarlo estiraría el archivo con relleno que no se grabó.
    let merged = mux::merge(video, &tracks, mux::Fit::Shortest);
    discard(&tracks);
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sin_fuentes_no_hay_audio() {
        assert!(Sources::default().silent());
        assert!(Sources::default().origins().is_empty());
    }

    #[test]
    fn cada_fuente_se_activa_por_separado() {
        // Es el criterio de aceptación de la historia.
        let solo_micro = Sources { microphone: true, system: false };
        let solo_sistema = Sources { microphone: false, system: true };

        assert_eq!(solo_micro.origins(), vec![Origin::Microphone]);
        assert_eq!(solo_sistema.origins(), vec![Origin::System]);
        assert!(!solo_micro.silent() && !solo_sistema.silent());
    }

    #[test]
    fn las_dos_juntas_dan_dos_pistas() {
        let ambas = Sources { microphone: true, system: true };

        assert_eq!(ambas.origins().len(), 2);
    }

    #[test]
    fn cada_pista_va_a_su_archivo() {
        // Si compartieran nombre, una fuente pisaría a la otra y el resultado
        // sería la mitad del sonido, en silencio y sin avisar.
        let video = Path::new(r"C:\Vídeos\snat-2026.mp4");
        let micro = side_file(video, Origin::Microphone);
        let sistema = side_file(video, Origin::System);

        assert_ne!(micro, sistema);
        assert_eq!(micro.parent(), video.parent(), "al lado del vídeo");
        assert_eq!(micro.extension().and_then(|e| e.to_str()), Some("wav"));
    }

    #[test]
    fn sin_pistas_el_video_se_devuelve_intacto() {
        // No hay nada que mezclar: recodificar aquí costaría una pasada entera
        // por nada.
        let video = Path::new(r"C:\Vídeos\snat-2026.mp4");

        assert_eq!(finish(video, Vec::new()).expect("sin audio"), video);
    }
}
