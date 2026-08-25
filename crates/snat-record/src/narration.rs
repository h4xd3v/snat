//! Narración sobre un vídeo ya montado (HU-14).
//!
//! # Qué hace
//!
//! Graba el micrófono mientras el usuario ve el montaje, y al terminar deja ese
//! sonido dentro del vídeo. Es lo que convierte una serie de capturas en una
//! guía explicada.
//!
//! # Por qué no reutiliza el audio de la grabación tal cual
//!
//! Las piezas sí son las mismas —la captura WASAPI de [`crate::audio::capture`]
//! y el multiplexado de [`crate::audio::mux`]—, pero el encaje es el contrario.
//!
//! En una grabación de pantalla la imagen y el sonido empiezan a la vez y
//! terminan a la vez; si uno se queda corto, es que algo falló y se recorta al
//! más corto. En una narración el vídeo ya existe y **manda**: quien narra puede
//! callarse a mitad, y recortar ahí se llevaría por delante las últimas
//! imágenes. Se rellena con silencio hasta el final. Ver [`mux::Fit`].
//!
//! # Volver a narrar reemplaza
//!
//! El multiplexado se queda solo con el flujo de imagen del original, así que
//! narrar por segunda vez sustituye la narración anterior en vez de acumular
//! pistas. Es lo que se espera: si no ha salido bien, se repite.

use std::path::{Path, PathBuf};

use crate::audio::capture::{Origin, Track};
use crate::audio::mux::{self, Fit};
use crate::error::Result;

/// Una narración en curso sobre un vídeo concreto.
pub struct Narration {
    track: Track,
    video: PathBuf,
    voice: PathBuf,
}

impl Narration {
    /// Abre el micrófono y empieza a grabar la voz.
    ///
    /// No toca el vídeo todavía: hasta que no se llame a [`Narration::finish`],
    /// el montaje sigue en disco tal y como estaba.
    ///
    /// # Errors
    ///
    /// Devuelve [`crate::RecordError::NoAudioDevice`] si el equipo no tiene
    /// micrófono, y [`crate::RecordError::AudioDevice`] si el sistema lo rechaza
    /// —lo habitual, que lo tenga cogido otro programa—.
    pub fn start(video: &Path) -> Result<Self> {
        let voice = voice_file(video);
        let track = Track::start(Origin::Microphone, &voice)?;

        tracing::info!(video = %video.display(), "narración en marcha");
        Ok(Self { track, video: video.to_path_buf(), voice })
    }

    /// Corta la voz y la deja dentro del vídeo.
    ///
    /// Devuelve la ruta del montaje, que es la misma de antes: el archivo se
    /// sustituye en su sitio, porque es el vídeo que el usuario ya tenía.
    ///
    /// # Errors
    ///
    /// Devuelve [`crate::RecordError::Encoding`] si FFmpeg rechaza la mezcla. En
    /// ese caso el montaje **se queda como estaba**, sin narrar: se escribe a un
    /// archivo aparte y solo se renombra encima al final.
    pub fn finish(self) -> Result<PathBuf> {
        let voice = self.track.stop()?;
        let merged = mux::merge(&self.video, std::slice::from_ref(&voice), Fit::Video);

        // El intermedio se borra pase lo que pase: es un archivo de trabajo y
        // dejarlo suelto en la carpeta de vídeos del usuario sería basura.
        crate::audio::discard(&[voice]);
        merged
    }

    /// Corta la voz y la tira.
    ///
    /// Para cuando la toma no ha salido bien y no se quiere tocar el montaje.
    pub fn cancel(self) {
        if let Err(err) = self.track.stop() {
            tracing::debug!(%err, "la narración descartada no cerró limpiamente");
        }
        crate::audio::discard(&[self.voice]);
        tracing::info!(video = %self.video.display(), "narración descartada");
    }

    /// El vídeo sobre el que se está narrando.
    #[must_use]
    pub fn video(&self) -> &Path {
        &self.video
    }
}

/// Nombre del archivo de voz, al lado del vídeo.
///
/// Va junto al montaje y con su mismo nombre base para que se vea de dónde sale
/// si algo se cae a mitad y queda huérfano.
fn voice_file(video: &Path) -> PathBuf {
    let stem = video.file_stem().map_or_else(|| "montaje".into(), |stem| stem.to_string_lossy());
    video.with_file_name(format!("{stem}.narracion.wav"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_voz_va_al_lado_del_montaje() {
        let video = Path::new(r"C:\Vídeos\guia.mp4");
        let voz = voice_file(video);

        assert_eq!(voz.parent(), video.parent());
        assert_eq!(voz.extension().and_then(|ext| ext.to_str()), Some("wav"));
        assert!(voz.to_string_lossy().contains("guia"), "se ve de dónde sale: {}", voz.display());
    }

    #[test]
    fn la_voz_no_se_llama_como_el_video() {
        // Con la misma extensión y nombre se pisarían; con el mismo nombre y
        // distinta extensión, el `.mp4` original seguiría intacto pero el
        // borrado del intermedio se volvería peligroso.
        let video = Path::new(r"C:\Vídeos\guia.mp4");

        assert_ne!(voice_file(video), video.to_path_buf());
    }
}
