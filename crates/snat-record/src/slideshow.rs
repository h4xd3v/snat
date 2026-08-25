//! Montar un vídeo a partir de varias capturas (HU-14).
//!
//! # Para qué
//!
//! Una guía paso a paso se explica con capturas, pero se **comparte** mejor como
//! vídeo: se pega en un chat, se incrusta en una incidencia y se ve sola sin que
//! nadie tenga que ir pasando imágenes.
//!
//! # Cómo se monta
//!
//! Con el demuxer de **secuencias de imágenes** a cadencia fija: `-framerate
//! 1/duración` hace que cada archivo ocupe exactamente lo pedido. A cambio hay
//! que dejar las capturas numeradas en una carpeta temporal, porque ese demuxer
//! lee por patrón; ver [`stage`].
//!
//! La alternativa evidente era el demuxer `concat`, que admite una `duration`
//! por archivo. **No se usa porque no cuadra la cuenta.** Medido con tres
//! imágenes a dos segundos: con el truco habitual de repetir la última salían
//! 7,9 s en vez de 6 —la repetición se lleva un pase entero— y sin repetirla,
//! 5,8 s. Con la secuencia salen 6,000 s y 60 fotogramas exactos.
//!
//! # Las capturas no miden lo mismo
//!
//! Un vídeo tiene un solo tamaño. Las imágenes se encajan dentro sin deformarse
//! —escalar sin respetar la proporción convierte una captura en una caricatura—
//! y lo que sobra se rellena. Ver [`filter_chain`].
//!
//! # Lo que no hace
//!
//! No graba narración. Eso necesita micrófono, que es HU-10 y está sin hacer.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use snat_core::Quality;

use crate::error::{RecordError, Result};

/// Cadencia del vídeo resultante.
///
/// Una presentación de imágenes fijas no necesita más: subirla solo engorda el
/// archivo repitiendo fotogramas idénticos. Los reproductores antiguos se
/// atragantan por debajo de 10.
pub const FPS: u8 = 10;

/// Cómo se monta la presentación.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlideshowOptions {
    /// Cuánto se queda cada imagen en pantalla.
    pub each: Duration,
    /// Compromiso entre nitidez del texto y tamaño del archivo.
    pub quality: Quality,
    /// Color con el que se rellena lo que sobra al encajar una imagen.
    pub background: &'static str,
}

impl Default for SlideshowOptions {
    fn default() -> Self {
        Self {
            // Tiempo de sobra para leer una captura de pantalla sin que se haga
            // largo; quien quiera otra cosa lo cambia.
            each: Duration::from_secs(3),
            quality: Quality::Balanced,
            // Negro: es lo que el ojo lee como «marco» y no como parte de la
            // captura, que es lo que pasaría con blanco.
            background: "black",
        }
    }
}

impl SlideshowOptions {
    /// Comprueba que los valores tienen sentido.
    ///
    /// # Errors
    ///
    /// Devuelve [`RecordError::Core`] indicando el campo problemático.
    pub fn validate(&self) -> Result<()> {
        if self.each.is_zero() {
            return Err(snat_core::CoreError::invalid(
                "slideshow.each",
                "cada imagen tiene que durar algo",
            )
            .into());
        }

        Ok(())
    }
}

/// Prefijo de las capturas ya numeradas en la carpeta temporal.
const SLIDE: &str = "slide_";

/// Patrón que hay que darle a FFmpeg para leer la secuencia.
#[must_use]
pub fn pattern_in(folder: &Path) -> PathBuf {
    folder.join(format!("{SLIDE}%04d.png"))
}

/// Nombre que le toca a la imagen número `index`, empezando por uno.
///
/// Cuatro dígitos: nadie monta una guía de diez mil pasos, y con menos el orden
/// se rompería al llegar a la décima.
#[must_use]
pub fn staged_name(index: usize) -> String {
    format!("{SLIDE}{:04}.png", index + 1)
}

/// Cadencia que hace que cada imagen dure lo pedido.
///
/// Se da como fracción de milisegundos y no como decimal: `1000/2500` es exacto
/// y `0.4` deja a FFmpeg redondeando.
#[must_use]
pub fn framerate(each: Duration) -> String {
    format!("1000/{}", each.as_millis().max(1))
}

/// Deja las capturas numeradas en `folder`, listas para la secuencia.
///
/// Las que ya son PNG se copian tal cual; el resto se convierten, porque el
/// patrón solo admite una extensión y una selección puede mezclar formatos.
///
/// # Errors
///
/// Devuelve [`RecordError::Io`] si alguna no se puede leer o escribir.
pub fn stage(images: &[PathBuf], folder: &Path) -> Result<()> {
    for (index, image) in images.iter().enumerate() {
        let target = folder.join(staged_name(index));
        let is_png = image.extension().is_some_and(|value| value.eq_ignore_ascii_case("png"));

        if is_png {
            std::fs::copy(image, &target).map_err(|err| RecordError::io(image, err))?;
        } else {
            let decoded = image::open(image).map_err(|err| {
                RecordError::io(image, std::io::Error::new(std::io::ErrorKind::InvalidData, err))
            })?;
            decoded
                .save(&target)
                .map_err(|err| RecordError::io(&target, std::io::Error::other(err)))?;
        }
    }

    Ok(())
}

/// Cadena de filtros que encaja cada imagen en el lienzo del vídeo.
///
/// Escalar sin respetar la proporción convertiría una captura apaisada en una
/// caricatura, así que se reduce hasta que quepa y lo que sobra se rellena.
/// `setsar` deja los píxeles cuadrados: sin él, mezclar imágenes de distinta
/// proporción hace que el reproductor estire unas y otras no.
#[must_use]
pub fn filter_chain(width: u32, height: u32, background: &str) -> String {
    format!(
        "scale={width}:{height}:force_original_aspect_ratio=decrease,\
         pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:color={background},\
         setsar=1,format=yuv420p"
    )
}

/// Tamaño del vídeo: el de la imagen más grande, con los lados pares.
///
/// H.264 con submuestreo de color no admite lados impares. Se toma la mayor y no
/// la menor para no tirar detalle de las capturas grandes.
#[must_use]
pub fn canvas_for(sizes: &[(u32, u32)]) -> (u32, u32) {
    let width = sizes.iter().map(|(width, _)| *width).max().unwrap_or(0);
    let height = sizes.iter().map(|(_, height)| *height).max().unwrap_or(0);

    (even(width), even(height))
}

/// Redondea a par hacia abajo, con un mínimo de 2.
const fn even(value: u32) -> u32 {
    if value < 2 { 2 } else { value - value % 2 }
}

/// Argumentos con los que se invoca a FFmpeg para montar la presentación.
///
/// `-framerate` va **antes** de `-i` porque describe la entrada: puesto después
/// se leería como la cadencia de salida y todas las imágenes pasarían volando.
#[must_use]
pub fn slideshow_args(
    pattern: &Path,
    canvas: (u32, u32),
    options: &SlideshowOptions,
    output: &Path,
) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let mut push = |value: &str| args.push(value.to_owned());

    for flag in ["-y", "-hide_banner", "-loglevel", "error"] {
        push(flag);
    }

    push("-framerate");
    push(&framerate(options.each));
    push("-i");
    push(&pattern.display().to_string());

    push("-vf");
    push(&filter_chain(canvas.0, canvas.1, options.background));
    push("-r");
    push(&FPS.to_string());

    push("-c:v");
    push("libx264");
    push("-preset");
    push("veryfast");
    push("-crf");
    push(&options.quality.crf().to_string());
    push("-pix_fmt");
    push("yuv420p");
    push("-movflags");
    push("+faststart");

    push(&output.display().to_string());
    args
}

/// Monta un vídeo a partir de varias capturas (HU-14).
///
/// # Errors
///
/// Devuelve [`RecordError::Core`] si las opciones no valen o no llegan al menos
/// dos imágenes, [`RecordError::Io`] si alguna no está o la lista no se puede
/// escribir, y [`RecordError::Encoding`] si FFmpeg falla.
pub fn build(images: &[PathBuf], options: &SlideshowOptions, output: &Path) -> Result<PathBuf> {
    options.validate()?;

    if images.len() < 2 {
        return Err(snat_core::CoreError::invalid(
            "slideshow.images",
            format!("hacen falta al menos dos imágenes y llegaron {}", images.len()),
        )
        .into());
    }

    let mut sizes = Vec::with_capacity(images.len());
    for image in images {
        if !image.is_file() {
            return Err(RecordError::io(
                image,
                std::io::Error::new(std::io::ErrorKind::NotFound, "no existe la imagen"),
            ));
        }

        let size = image::image_dimensions(image).map_err(|err| {
            RecordError::io(image, std::io::Error::new(std::io::ErrorKind::InvalidData, err))
        })?;
        sizes.push(size);
    }

    let canvas = canvas_for(&sizes);
    let binary = crate::ffmpeg::resolve()?;

    let scratch = tempfile::tempdir().map_err(|err| RecordError::io(output, err))?;
    stage(images, scratch.path())?;

    let result = Command::new(&binary)
        .args(slideshow_args(&pattern_in(scratch.path()), canvas, options, output))
        .output()
        .map_err(|err| RecordError::Spawn { path: binary.clone(), source: err })?;

    if !result.status.success() {
        return Err(RecordError::Encoding {
            details: String::from_utf8_lossy(&result.stderr).trim().to_owned(),
        });
    }

    tracing::info!(
        path = %output.display(),
        images = images.len(),
        width = canvas.0,
        height = canvas.1,
        "presentación montada"
    );
    Ok(output.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value_after(args: &[String], flag: &str) -> Option<String> {
        let index = args.iter().position(|item| item == flag)?;
        args.get(index + 1).cloned()
    }

    #[test]
    fn each_image_lasts_the_time_asked_for() {
        // La cadencia de entrada es la inversa de la duración: a dos segundos por
        // imagen, media imagen por segundo.
        assert_eq!(framerate(Duration::from_secs(2)), "1000/2000");
        assert_eq!(framerate(Duration::from_millis(2500)), "1000/2500");
    }

    #[test]
    fn a_duration_below_a_millisecond_does_not_divide_by_zero() {
        assert_eq!(framerate(Duration::from_micros(10)), "1000/1");
    }

    #[test]
    fn the_images_are_numbered_in_order() {
        // Con menos dígitos el orden se rompería al llegar a la décima:
        // `slide_10` iría antes que `slide_2`.
        assert_eq!(staged_name(0), "slide_0001.png");
        assert_eq!(staged_name(9), "slide_0010.png");
        assert!(staged_name(0) < staged_name(9));
    }

    #[test]
    fn the_pattern_matches_the_names() {
        assert_eq!(pattern_in(Path::new("C:/temp")), PathBuf::from("C:/temp/slide_%04d.png"));
    }

    #[test]
    fn staging_leaves_every_image_numbered() {
        let origen = tempfile::tempdir().unwrap();
        let destino = tempfile::tempdir().unwrap();

        let mut imagenes = Vec::new();
        for (index, tono) in [40_u8, 120, 200].into_iter().enumerate() {
            let ruta = origen.path().join(format!("captura{index}.png"));
            image::RgbaImage::from_pixel(4, 4, image::Rgba([tono, tono, tono, 255]))
                .save(&ruta)
                .unwrap();
            imagenes.push(ruta);
        }

        stage(&imagenes, destino.path()).unwrap();

        for index in 0..3 {
            assert!(destino.path().join(staged_name(index)).is_file(), "falta la {index}");
        }
    }

    #[test]
    fn staging_converts_what_is_not_png() {
        // El patrón solo admite una extensión, y una selección puede mezclar
        // formatos.
        let origen = tempfile::tempdir().unwrap();
        let destino = tempfile::tempdir().unwrap();

        let jpeg = origen.path().join("captura.jpg");
        image::RgbImage::from_pixel(8, 8, image::Rgb([10, 20, 30])).save(&jpeg).unwrap();

        stage(&[jpeg], destino.path()).unwrap();

        let convertida = destino.path().join(staged_name(0));
        assert!(convertida.is_file());
        assert_eq!(image::image_dimensions(&convertida).unwrap(), (8, 8));
    }

    #[test]
    fn the_canvas_is_as_big_as_the_biggest_image() {
        // Tomar la menor tiraría detalle de las capturas grandes.
        assert_eq!(canvas_for(&[(800, 600), (1920, 1080)]), (1920, 1080));
    }

    #[test]
    fn the_canvas_sides_are_even() {
        // H.264 con submuestreo de color no admite lados impares.
        assert_eq!(canvas_for(&[(1921, 1081)]), (1920, 1080));
        assert_eq!(canvas_for(&[(1, 1)]), (2, 2));
    }

    #[test]
    fn the_canvas_mixes_the_widest_and_the_tallest() {
        // Con una apaisada y una vertical, el lienzo tiene que caber a las dos.
        assert_eq!(canvas_for(&[(1600, 400), (400, 1200)]), (1600, 1200));
    }

    #[test]
    fn images_are_fitted_without_being_stretched() {
        // Escalar sin respetar la proporción convierte una captura en una
        // caricatura.
        let chain = filter_chain(1920, 1080, "black");

        assert!(chain.contains("force_original_aspect_ratio=decrease"));
        assert!(chain.contains("pad=1920:1080"));
    }

    #[test]
    fn the_pixels_are_declared_square() {
        // Sin `setsar`, mezclar imágenes de distinta proporción hace que el
        // reproductor estire unas y otras no.
        assert!(filter_chain(100, 100, "black").contains("setsar=1"));
    }

    #[test]
    fn the_input_framerate_comes_before_the_input() {
        // Detrás de `-i` se leería como cadencia de salida y todas las imágenes
        // pasarían volando.
        let args = slideshow_args(
            Path::new("slide_%04d.png"),
            (1920, 1080),
            &SlideshowOptions::default(),
            Path::new("out.mp4"),
        );

        let cadencia = args.iter().position(|item| item == "-framerate").unwrap();
        let entrada = args.iter().position(|item| item == "-i").unwrap();

        assert!(cadencia < entrada);
        assert_eq!(value_after(&args, "-c:v").as_deref(), Some("libx264"));
        assert_eq!(value_after(&args, "-r").as_deref(), Some(FPS.to_string().as_str()));
    }

    #[test]
    fn a_zero_duration_is_rejected() {
        let options = SlideshowOptions { each: Duration::ZERO, ..Default::default() };

        assert!(options.validate().is_err());
    }

    #[test]
    fn one_image_is_not_a_slideshow() {
        // Con una sola no hay nada que pasar; el usuario quería exportarla.
        let solo = vec![PathBuf::from("uno.png")];

        assert!(build(&solo, &SlideshowOptions::default(), Path::new("out.mp4")).is_err());
    }

    #[test]
    fn a_missing_image_fails_before_launching_ffmpeg() {
        let fantasma = vec![
            std::env::temp_dir().join("snat-no-existe-1.png"),
            std::env::temp_dir().join("snat-no-existe-2.png"),
        ];

        assert!(build(&fantasma, &SlideshowOptions::default(), Path::new("out.mp4")).is_err());
    }
}
