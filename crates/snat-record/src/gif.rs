//! Conversión de una grabación a GIF (HU-11).
//!
//! # Por qué un GIF necesita más que «cambiar la extensión»
//!
//! El formato solo admite **256 colores por fotograma**. Convertir sin más deja
//! que FFmpeg use una paleta genérica, y el resultado sobre una captura de
//! pantalla es desastroso: los degradados se rompen en bandas y el texto
//! antialiasado se llena de suciedad de color.
//!
//! La solución es calcular una paleta **a partir del propio vídeo** y luego
//! aplicarla. Aquí se hace en una sola pasada: `split` duplica el flujo,
//! `palettegen` construye la paleta con una rama y `paletteuse` la aplica sobre
//! la otra. La alternativa —dos invocaciones y un `paleta.png` temporal— hace lo
//! mismo pero deja basura en disco y tarda el doble en leer el vídeo.
//!
//! # Lo que se recorta por defecto y por qué
//!
//! Una grabación de escritorio a 30 fps y 2250 px de ancho da un GIF de decenas
//! de megabytes que ningún chat acepta. Por eso las opciones por defecto bajan
//! la cadencia y la anchura: un GIF es para enseñar algo rápido, no para
//! archivar. Quien quiera el original ya tiene el MP4.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::error::{RecordError, Result};

/// Cadencia máxima admitida. Por encima, el archivo crece sin verse mejor.
pub const MAX_FPS: u8 = 50;

/// Cómo se convierte la grabación.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GifOptions {
    /// Fotogramas por segundo del GIF, de 1 a [`MAX_FPS`].
    pub fps: u8,
    /// Anchura de salida en píxeles; `None` conserva la del vídeo.
    pub width: Option<u32>,
    /// Desde qué momento del vídeo se convierte.
    pub start: Duration,
    /// Cuánto se convierte; `None` llega hasta el final.
    pub duration: Option<Duration>,
}

impl Default for GifOptions {
    fn default() -> Self {
        Self {
            // Doce por segundo es el punto donde el movimiento se sigue leyendo
            // como fluido y el archivo todavía se puede compartir.
            fps: 12,
            // Un GIF más ancho que esto no cabe en la conversación de nadie.
            width: Some(720),
            start: Duration::ZERO,
            duration: None,
        }
    }
}

impl GifOptions {
    /// Comprueba que los valores tienen sentido.
    ///
    /// # Errors
    ///
    /// Devuelve [`RecordError::Core`] indicando el campo problemático.
    pub fn validate(&self) -> Result<()> {
        if self.fps == 0 || self.fps > MAX_FPS {
            return Err(snat_core::CoreError::invalid(
                "gif.fps",
                format!("{} fps; el rango admitido es de 1 a {MAX_FPS}", self.fps),
            )
            .into());
        }

        if self.width == Some(0) {
            return Err(snat_core::CoreError::invalid("gif.width", "no puede ser cero").into());
        }

        if self.duration == Some(Duration::ZERO) {
            return Err(snat_core::CoreError::invalid("gif.duration", "no puede ser cero").into());
        }

        Ok(())
    }
}

/// Cadena de filtros que construye y aplica una paleta a medida.
///
/// El orden importa: primero se baja la cadencia y el tamaño, y **después** se
/// calcula la paleta. Al revés se estudiarían colores de fotogramas que luego se
/// descartan, y el redimensionado inventaría tonos que la paleta no tiene.
#[must_use]
pub fn filter_chain(options: &GifOptions) -> String {
    let mut steps = vec![format!("fps={}", options.fps)];

    if let Some(width) = options.width {
        // `-1` deja que la altura salga de la proporción. A diferencia del MP4,
        // aquí un lado impar no molesta: el GIF no submuestrea el color.
        steps.push(format!("scale={width}:-1:flags=lanczos"));
    }

    let prepare = steps.join(",");

    format!(
        "{prepare},split[origen][copia];\
         [origen]palettegen=stats_mode=diff[paleta];\
         [copia][paleta]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle"
    )
}

/// Argumentos con los que se invoca a FFmpeg para producir el GIF.
///
/// El recorte va **antes** de `-i`: así FFmpeg salta directamente al punto
/// pedido en vez de decodificar y tirar todo lo anterior.
#[must_use]
pub fn gif_args(source: &Path, options: &GifOptions, output: &Path) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();

    for flag in ["-y", "-hide_banner", "-loglevel", "error"] {
        args.push(flag.to_owned());
    }

    if !options.start.is_zero() {
        args.push("-ss".to_owned());
        args.push(format!("{:.3}", options.start.as_secs_f64()));
    }
    if let Some(duration) = options.duration {
        args.push("-t".to_owned());
        args.push(format!("{:.3}", duration.as_secs_f64()));
    }

    args.push("-i".to_owned());
    args.push(source.display().to_string());

    args.push("-filter_complex".to_owned());
    args.push(filter_chain(options));

    // Sin esto el GIF se reproduce una vez y se queda quieto, que no es lo que
    // nadie espera de un GIF.
    args.push("-loop".to_owned());
    args.push("0".to_owned());

    args.push(output.display().to_string());
    args
}

/// Ruta del GIF que corresponde a una grabación.
///
/// Se queda junto al vídeo y con su mismo nombre: quien busque el GIF de una
/// grabación lo encontrará al lado, sin tener que recordar otra carpeta.
#[must_use]
pub fn output_for(source: &Path) -> PathBuf {
    source.with_extension("gif")
}

/// Convierte una grabación a GIF (HU-11).
///
/// # Errors
///
/// Devuelve [`RecordError::NoFfmpeg`] si no hay codificador,
/// [`RecordError::Spawn`] si no se puede lanzar y [`RecordError::Encoding`] si
/// FFmpeg termina con error.
pub fn convert(source: &Path, options: &GifOptions) -> Result<PathBuf> {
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
        .args(gif_args(source, options, &output))
        .output()
        .map_err(|err| RecordError::Spawn { path: binary.clone(), source: err })?;

    if !result.status.success() {
        return Err(RecordError::Encoding {
            details: String::from_utf8_lossy(&result.stderr).trim().to_owned(),
        });
    }

    let bytes = std::fs::metadata(&output).map(|meta| meta.len()).unwrap_or(0);
    tracing::info!(path = %output.display(), bytes, fps = options.fps, "GIF generado");

    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source() -> PathBuf {
        PathBuf::from(r"C:\Vídeos\grabacion.mp4")
    }

    fn args(options: &GifOptions) -> Vec<String> {
        gif_args(&source(), options, Path::new(r"C:\Vídeos\grabacion.gif"))
    }

    fn value_after(args: &[String], flag: &str) -> Option<String> {
        let index = args.iter().position(|item| item == flag)?;
        args.get(index + 1).cloned()
    }

    // --- Opciones ---

    #[test]
    fn the_default_options_are_valid() {
        assert!(GifOptions::default().validate().is_ok());
    }

    #[test]
    fn the_default_frame_rate_is_shareable() {
        // Treinta por segundo daría un archivo que ningún chat acepta.
        assert!(GifOptions::default().fps <= 15);
    }

    #[test]
    fn the_default_width_is_capped() {
        assert!(GifOptions::default().width.is_some_and(|width| width <= 800));
    }

    #[test]
    fn zero_frames_per_second_is_refused() {
        let options = GifOptions { fps: 0, ..GifOptions::default() };
        assert!(options.validate().is_err());
    }

    #[test]
    fn an_excessive_frame_rate_is_refused() {
        let options = GifOptions { fps: MAX_FPS + 1, ..GifOptions::default() };
        assert!(options.validate().is_err());
    }

    #[test]
    fn a_zero_width_is_refused() {
        let options = GifOptions { width: Some(0), ..GifOptions::default() };
        assert!(options.validate().is_err());
    }

    #[test]
    fn a_zero_duration_is_refused() {
        let options = GifOptions { duration: Some(Duration::ZERO), ..GifOptions::default() };
        assert!(options.validate().is_err());
    }

    // --- Cadena de filtros ---

    #[test]
    fn the_palette_is_built_from_the_video_itself() {
        // Es la diferencia entre un GIF legible y uno lleno de bandas.
        let chain = filter_chain(&GifOptions::default());
        assert!(chain.contains("palettegen"), "{chain}");
        assert!(chain.contains("paletteuse"), "{chain}");
    }

    #[test]
    fn the_palette_is_built_and_applied_in_one_pass() {
        // `split` es lo que evita el archivo de paleta temporal.
        assert!(filter_chain(&GifOptions::default()).contains("split["));
    }

    #[test]
    fn the_frame_rate_is_lowered_before_the_palette_is_studied() {
        // Al revés se estudiarían colores de fotogramas que se van a descartar.
        let chain = filter_chain(&GifOptions::default());
        let fps = chain.find("fps=").expect("falta la cadencia");
        let palette = chain.find("palettegen").expect("falta la paleta");

        assert!(fps < palette, "{chain}");
    }

    #[test]
    fn the_scaling_happens_before_the_palette_too() {
        let chain = filter_chain(&GifOptions::default());
        let scale = chain.find("scale=").expect("falta el escalado");
        let palette = chain.find("palettegen").expect("falta la paleta");

        assert!(scale < palette, "{chain}");
    }

    #[test]
    fn the_requested_width_reaches_the_chain() {
        let options = GifOptions { width: Some(480), ..GifOptions::default() };
        assert!(filter_chain(&options).contains("scale=480:-1"));
    }

    #[test]
    fn keeping_the_original_size_adds_no_scaling() {
        // Buscar «scale=» a secas daría un falso positivo: el difuminado de
        // Bayer lleva su propio `bayer_scale`. Lo que se comprueba es que tras
        // la cadencia se pasa directamente a duplicar el flujo.
        let options = GifOptions { width: None, ..GifOptions::default() };
        assert!(filter_chain(&options).starts_with("fps=12,split["));
    }

    #[test]
    fn the_height_follows_the_proportion() {
        assert!(filter_chain(&GifOptions::default()).contains(":-1:"));
    }

    // --- Argumentos ---

    #[test]
    fn the_source_is_the_input() {
        assert_eq!(
            value_after(&args(&GifOptions::default()), "-i"),
            Some(source().display().to_string())
        );
    }

    #[test]
    fn the_gif_loops_forever() {
        // Sin esto se reproduce una vez y se queda quieto.
        assert_eq!(value_after(&args(&GifOptions::default()), "-loop").as_deref(), Some("0"));
    }

    #[test]
    fn a_recording_without_trimming_carries_no_seek() {
        let plain = args(&GifOptions::default());
        assert!(!plain.contains(&"-ss".to_owned()));
        assert!(!plain.contains(&"-t".to_owned()));
    }

    #[test]
    fn a_start_point_becomes_a_seek() {
        let options = GifOptions { start: Duration::from_millis(2500), ..GifOptions::default() };
        assert_eq!(value_after(&args(&options), "-ss").as_deref(), Some("2.500"));
    }

    #[test]
    fn a_duration_becomes_a_limit() {
        let options =
            GifOptions { duration: Some(Duration::from_secs(4)), ..GifOptions::default() };
        assert_eq!(value_after(&args(&options), "-t").as_deref(), Some("4.000"));
    }

    #[test]
    fn the_seek_comes_before_the_input() {
        // Detrás de `-i`, FFmpeg decodificaría y tiraría todo lo anterior.
        let options = GifOptions { start: Duration::from_secs(3), ..GifOptions::default() };
        let list = args(&options);

        let seek = list.iter().position(|item| item == "-ss").expect("falta -ss");
        let input = list.iter().position(|item| item == "-i").expect("falta -i");

        assert!(seek < input);
    }

    #[test]
    fn the_destination_goes_last() {
        assert_eq!(
            args(&GifOptions::default()).last().map(String::as_str),
            Some(r"C:\Vídeos\grabacion.gif")
        );
    }

    #[test]
    fn an_existing_gif_is_overwritten_without_asking() {
        assert!(args(&GifOptions::default()).contains(&"-y".to_owned()));
    }

    // --- Destino ---

    #[test]
    fn the_gif_sits_next_to_the_recording() {
        assert_eq!(output_for(&source()), PathBuf::from(r"C:\Vídeos\grabacion.gif"));
    }

    #[test]
    fn converting_a_recording_that_is_not_there_says_so() {
        let missing = Path::new(r"C:\no\existe.mp4");
        assert!(matches!(convert(missing, &GifOptions::default()), Err(RecordError::Io { .. })));
    }
}
