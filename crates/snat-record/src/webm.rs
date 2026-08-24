//! Conversión de una grabación a WebM (HU-29).
//!
//! # Para qué, si ya está el MP4
//!
//! El MP4 con H.264 lo abre cualquier reproductor, pero para **incrustar en una
//! página** el WebM con VP9 es el formato que no pide licencias de patente a
//! nadie y que todos los navegadores decodifican sin plugin. Es el vídeo que se
//! sube a una documentación o a una incidencia.
//!
//! # No es «el MP4 pero más pequeño»
//!
//! Conviene decirlo porque es fácil suponer lo contrario: medido sobre veinte
//! segundos de escritorio, el WebM salió **643 KB frente a 304 KB** del MP4. No
//! son ajustes equivalentes —la escala de calidad de VP9 no es la de x264— pero
//! con los que Snat usa por omisión el WebM pesa más.
//!
//! Se ofrece por **dónde se puede reproducir**, no por tamaño: es el vídeo que
//! una página incrusta sin pedirle nada al visitante.
//!
//! # Lo que cuesta
//!
//! VP9 es bastante más lento de codificar que H.264. Por eso no se graba
//! directamente a WebM —el codificador no seguiría el ritmo de la pantalla, que
//! es la razón de ser de la arquitectura del [ADR 0004](../../../docs/adr/0004-grabacion-de-pantalla.md)—
//! sino que se convierte después, igual que el GIF.
//!
//! Aun así hay que empujarlo: por omisión FFmpeg codifica VP9 en un solo hilo y
//! con la búsqueda más exhaustiva, y una grabación de un minuto tardaría más que
//! la propia grabación. Ver [`webm_args`].

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use snat_core::Quality;

use crate::error::{RecordError, Result};

/// Cómo se convierte la grabación.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WebmOptions {
    /// Compromiso entre nitidez del texto y tamaño del archivo.
    pub quality: Quality,
    /// Anchura de salida en píxeles; `None` conserva la del vídeo.
    pub width: Option<u32>,
    /// Desde qué momento del vídeo se convierte.
    pub start: Duration,
    /// Cuánto se convierte; `None` llega hasta el final.
    pub duration: Option<Duration>,
}

impl WebmOptions {
    /// Comprueba que los valores tienen sentido.
    ///
    /// # Errors
    ///
    /// Devuelve [`RecordError::Core`] indicando el campo problemático.
    pub fn validate(&self) -> Result<()> {
        if self.width == Some(0) {
            return Err(snat_core::CoreError::invalid("webm.width", "no puede ser cero").into());
        }

        if self.duration == Some(Duration::ZERO) {
            return Err(snat_core::CoreError::invalid("webm.duration", "no puede ser cero").into());
        }

        Ok(())
    }
}

/// Argumentos con los que se invoca a FFmpeg para producir el WebM.
///
/// # Por qué cada opción
///
/// - `-b:v 0` no sobra: sin ella, `-crf` en VP9 se interpreta como un techo de
///   calidad dentro de un modo de tasa variable, y el resultado no es la calidad
///   constante que se pide. Es la trampa clásica de VP9.
/// - `-cpu-used 2` con `-deadline good` es el punto donde la codificación tarda
///   lo razonable sin que se note en el resultado. Por omisión, VP9 usa la
///   búsqueda más exhaustiva y tarda varias veces más para ganar poco.
/// - `-row-mt 1` reparte cada fotograma entre varios hilos; sin ella VP9
///   aprovecha un solo núcleo en la práctica.
/// - `-an` porque todavía no se graba audio (HU-10). Sin esto FFmpeg buscaría
///   una pista que no existe.
///
/// El recorte va **antes** de `-i`, como en el GIF: así FFmpeg salta al punto
/// pedido en vez de decodificar y tirar todo lo anterior.
#[must_use]
pub fn webm_args(source: &Path, options: &WebmOptions, output: &Path) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let mut push = |value: &str| args.push(value.to_owned());

    for flag in ["-y", "-hide_banner", "-loglevel", "error"] {
        push(flag);
    }

    if !options.start.is_zero() {
        push("-ss");
        push(&format!("{:.3}", options.start.as_secs_f64()));
    }
    if let Some(duration) = options.duration {
        push("-t");
        push(&format!("{:.3}", duration.as_secs_f64()));
    }

    push("-i");
    push(&source.display().to_string());

    if let Some(width) = options.width {
        push("-vf");
        // `-2` en vez de `-1`: VP9 con submuestreo de color necesita lados
        // pares, y dejar la altura libre puede dar una impar.
        push(&format!("scale={width}:-2:flags=lanczos"));
    }

    push("-c:v");
    push("libvpx-vp9");
    push("-crf");
    push(&options.quality.vp9_crf().to_string());
    push("-b:v");
    push("0");
    push("-deadline");
    push("good");
    push("-cpu-used");
    push("2");
    push("-row-mt");
    push("1");
    push("-pix_fmt");
    push("yuv420p");
    push("-an");

    push(&output.display().to_string());
    args
}

/// Ruta del WebM que corresponde a una grabación.
///
/// Se queda junto al vídeo y con su mismo nombre, igual que el GIF.
#[must_use]
pub fn output_for(source: &Path) -> PathBuf {
    source.with_extension("webm")
}

/// Convierte una grabación a WebM (HU-29).
///
/// # Errors
///
/// Devuelve [`RecordError::NoFfmpeg`] si no hay codificador,
/// [`RecordError::Spawn`] si no se puede lanzar y [`RecordError::Encoding`] si
/// FFmpeg termina con error.
pub fn convert(source: &Path, options: &WebmOptions) -> Result<PathBuf> {
    options.validate()?;

    if !source.is_file() {
        return Err(RecordError::io(
            source,
            std::io::Error::new(std::io::ErrorKind::NotFound, "no existe la grabación"),
        ));
    }

    let binary = crate::ffmpeg::resolve()?;
    let output = output_for(source);

    let result = Command::new(&binary)
        .args(webm_args(source, options, &output))
        .output()
        .map_err(|err| RecordError::Spawn { path: binary.clone(), source: err })?;

    if !result.status.success() {
        return Err(RecordError::Encoding {
            details: String::from_utf8_lossy(&result.stderr).trim().to_owned(),
        });
    }

    let bytes = std::fs::metadata(&output).map(|meta| meta.len()).unwrap_or(0);
    tracing::info!(path = %output.display(), bytes, ?options.quality, "WebM generado");

    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source() -> PathBuf {
        PathBuf::from(r"C:\Vídeos\grabacion.mp4")
    }

    fn args(options: &WebmOptions) -> Vec<String> {
        webm_args(&source(), options, Path::new(r"C:\Vídeos\grabacion.webm"))
    }

    fn value_after(args: &[String], flag: &str) -> Option<String> {
        let index = args.iter().position(|item| item == flag)?;
        args.get(index + 1).cloned()
    }

    #[test]
    fn the_codec_is_vp9() {
        // Un WebM con otro códec lo rechazan navegadores que sí aceptan VP9.
        assert_eq!(
            value_after(&args(&WebmOptions::default()), "-c:v").as_deref(),
            Some("libvpx-vp9")
        );
    }

    #[test]
    fn constant_quality_needs_the_bitrate_pinned_to_zero() {
        // La trampa clásica de VP9: sin `-b:v 0`, `-crf` pasa a ser un techo
        // dentro de un modo de tasa variable y la calidad deja de ser constante.
        let produced = args(&WebmOptions::default());

        assert_eq!(value_after(&produced, "-b:v").as_deref(), Some("0"));
        assert!(produced.contains(&"-crf".to_owned()));
    }

    #[test]
    fn better_quality_means_a_lower_crf() {
        // La escala está invertida; equivocarse aquí daría lo contrario de lo
        // que el usuario elige.
        let alta = value_after(
            &args(&WebmOptions { quality: Quality::High, ..Default::default() }),
            "-crf",
        );
        let ligera = value_after(
            &args(&WebmOptions { quality: Quality::Small, ..Default::default() }),
            "-crf",
        );

        assert!(alta.unwrap().parse::<u8>().unwrap() < ligera.unwrap().parse::<u8>().unwrap());
    }

    #[test]
    fn the_vp9_scale_is_not_the_x264_one() {
        // Reutilizar `crf()` daría archivos enormes; son escalas distintas.
        assert_ne!(Quality::Balanced.vp9_crf(), Quality::Balanced.crf());
    }

    #[test]
    fn it_is_told_to_use_every_core() {
        // Sin esto VP9 codifica en un solo hilo y una grabación de un minuto
        // tarda más que la propia grabación.
        let produced = args(&WebmOptions::default());

        assert_eq!(value_after(&produced, "-row-mt").as_deref(), Some("1"));
        assert_eq!(value_after(&produced, "-cpu-used").as_deref(), Some("2"));
    }

    #[test]
    fn no_audio_track_is_requested() {
        // Todavía no se graba audio (HU-10); pedirlo haría fallar a FFmpeg.
        assert!(args(&WebmOptions::default()).contains(&"-an".to_owned()));
    }

    #[test]
    fn without_a_width_nothing_is_scaled() {
        assert!(!args(&WebmOptions::default()).iter().any(|item| item.starts_with("scale=")));
    }

    #[test]
    fn a_width_keeps_the_height_even() {
        // Con submuestreo de color un lado impar rompe la codificación.
        let produced = args(&WebmOptions { width: Some(1280), ..Default::default() });

        assert_eq!(value_after(&produced, "-vf").as_deref(), Some("scale=1280:-2:flags=lanczos"));
    }

    #[test]
    fn the_trim_is_placed_before_the_input() {
        // Después de `-i`, FFmpeg decodificaría todo lo anterior para tirarlo.
        let produced = args(&WebmOptions {
            start: Duration::from_secs(3),
            duration: Some(Duration::from_secs(5)),
            ..Default::default()
        });

        let ss = produced.iter().position(|item| item == "-ss").unwrap();
        let entrada = produced.iter().position(|item| item == "-i").unwrap();
        assert!(ss < entrada);
        assert_eq!(value_after(&produced, "-t").as_deref(), Some("5.000"));
    }

    #[test]
    fn no_trim_means_no_trim_flags() {
        let produced = args(&WebmOptions::default());

        assert!(!produced.contains(&"-ss".to_owned()));
        assert!(!produced.contains(&"-t".to_owned()));
    }

    #[test]
    fn the_webm_lands_next_to_the_recording() {
        assert_eq!(output_for(&source()), PathBuf::from(r"C:\Vídeos\grabacion.webm"));
    }

    #[test]
    fn a_zero_width_is_rejected() {
        assert!(WebmOptions { width: Some(0), ..Default::default() }.validate().is_err());
    }

    #[test]
    fn a_zero_duration_is_rejected() {
        // Pedir cero segundos daría un archivo vacío en vez de un error.
        assert!(
            WebmOptions { duration: Some(Duration::ZERO), ..Default::default() }
                .validate()
                .is_err()
        );
    }

    #[test]
    fn converting_something_that_is_not_there_fails_before_launching_ffmpeg() {
        let missing = std::env::temp_dir().join("snat-no-existe-esta-grabacion.mp4");

        assert!(convert(&missing, &WebmOptions::default()).is_err());
    }
}
