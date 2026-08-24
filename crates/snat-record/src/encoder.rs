//! Construcción de la orden de FFmpeg y el proceso que la ejecuta (HU-08).
//!
//! Los argumentos se arman en [`encode_args`], que es una función pura: es donde
//! más fácil es equivocarse —un formato de píxel mal puesto da un vídeo de
//! colores invertidos, no un error— y donde las pruebas salen más baratas.

use std::path::Path;

/// Cómo son los fotogramas que se le van a dar a FFmpeg.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamSpec {
    /// Anchura de los fotogramas en píxeles.
    pub width: u32,
    /// Altura de los fotogramas en píxeles.
    pub height: u32,
    /// Fotogramas por segundo con los que se escriben y se reproducen.
    pub fps: u8,
    /// Factor de tasa constante de x264; menos es mejor calidad.
    pub crf: u8,
}

/// Bytes que ocupa un fotograma de la especificación indicada.
///
/// Los fotogramas llegan en BGRA de 8 bits por canal, es decir cuatro bytes por
/// píxel sin relleno entre filas.
#[must_use]
pub const fn frame_bytes(spec: &StreamSpec) -> usize {
    spec.width as usize * spec.height as usize * 4
}

/// Argumentos con los que se invoca a FFmpeg para codificar la grabación.
///
/// La entrada son fotogramas crudos por la entrada estándar y la salida un MP4
/// con H.264. Los detalles que no son evidentes:
///
/// - `-vf crop` recorta a dimensiones pares. `yuv420p` submuestrea el color a la
///   mitad en ambos ejes, así que un lado impar hace que FFmpeg falle; una
///   ventana puede perfectamente medir 1063 px de ancho.
/// - `yuv420p` es redundante en teoría pero no en la práctica: sin fijarlo, x264
///   puede elegir `yuv444p`, que Windows Media Player y muchos navegadores no
///   reproducen.
/// - `+faststart` mueve el índice al principio del archivo, con lo que el vídeo
///   empieza a verse sin descargarlo entero. Cuesta una pasada extra al cerrar.
/// - `-preset veryfast` es el punto en el que el codificador sigue el ritmo de
///   la captura en un portátil normal; más lento perdería fotogramas.
#[must_use]
pub fn encode_args(spec: &StreamSpec, output: &Path) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let mut push = |value: &str| args.push(value.to_owned());

    // Sobrescribir sin preguntar: el nombre lleva marca de tiempo, así que si el
    // archivo ya existe es que se está reintentando sobre uno fallido.
    push("-y");
    // Los avisos de FFmpeg se leen desde el log de Snat; su banner no aporta.
    push("-hide_banner");
    push("-loglevel");
    push("error");

    // --- Entrada: fotogramas crudos por la entrada estándar ---
    push("-f");
    push("rawvideo");
    push("-pix_fmt");
    push("bgra");
    push("-s");
    push(&format!("{}x{}", spec.width, spec.height));
    push("-r");
    push(&spec.fps.to_string());
    push("-i");
    push("-");

    // --- Salida ---
    push("-vf");
    push("crop=trunc(iw/2)*2:trunc(ih/2)*2");
    push("-c:v");
    push("libx264");
    push("-preset");
    push("veryfast");
    push("-crf");
    push(&spec.crf.to_string());
    push("-pix_fmt");
    push("yuv420p");
    push("-movflags");
    push("+faststart");
    // Un fotograma clave cada dos segundos. Por omisión x264 pone uno cada
    // doscientos cincuenta, y recortar sin recodificar (HU-12) solo puede cortar
    // en un fotograma clave: con el valor de fábrica, pedir un corte en el
    // segundo 5 podía dar el 0 o el 8. Cuesta unos pocos por ciento de tamaño.
    push("-g");
    push(&(u32::from(spec.fps) * 2).max(1).to_string());

    args.push(output.display().to_string());
    args
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn spec() -> StreamSpec {
        StreamSpec { width: 1920, height: 1080, fps: 30, crf: 23 }
    }

    fn args() -> Vec<String> {
        encode_args(&spec(), Path::new(r"C:\Vídeos\grabacion.mp4"))
    }

    /// Valor que sigue a una bandera, para no depender de posiciones absolutas.
    fn value_after(args: &[String], flag: &str) -> Option<String> {
        let index = args.iter().position(|item| item == flag)?;
        args.get(index + 1).cloned()
    }

    #[test]
    fn a_frame_is_four_bytes_per_pixel() {
        assert_eq!(frame_bytes(&spec()), 1920 * 1080 * 4);
    }

    #[test]
    fn the_input_is_raw_video() {
        assert_eq!(value_after(&args(), "-f").as_deref(), Some("rawvideo"));
    }

    #[test]
    fn the_input_pixel_format_matches_what_the_capture_delivers() {
        // La captura entrega BGRA; declararlo como RGBA daría un vídeo con el
        // rojo y el azul cambiados, sin ningún error que lo delate.
        assert_eq!(value_after(&args(), "-pix_fmt").as_deref(), Some("bgra"));
    }

    #[test]
    fn the_frame_size_is_declared() {
        assert_eq!(value_after(&args(), "-s").as_deref(), Some("1920x1080"));
    }

    #[test]
    fn the_frame_rate_is_declared() {
        assert_eq!(value_after(&args(), "-r").as_deref(), Some("30"));
    }

    #[test]
    fn the_input_comes_from_standard_input() {
        assert_eq!(value_after(&args(), "-i").as_deref(), Some("-"));
    }

    #[test]
    fn odd_dimensions_are_cropped_away() {
        // Sin esto, una ventana de ancho impar hace fallar la codificación.
        let filter = value_after(&args(), "-vf").unwrap_or_default();
        assert!(filter.contains("crop=trunc(iw/2)*2"), "filtro inesperado: {filter}");
    }

    #[test]
    fn the_codec_is_h264() {
        assert_eq!(value_after(&args(), "-c:v").as_deref(), Some("libx264"));
    }

    #[test]
    fn the_quality_reaches_the_encoder() {
        let custom = StreamSpec { crf: 18, ..spec() };
        let args = encode_args(&custom, Path::new("x.mp4"));

        assert_eq!(value_after(&args, "-crf").as_deref(), Some("18"));
    }

    #[test]
    fn the_output_pixel_format_is_widely_playable() {
        // Es el segundo `-pix_fmt`: el primero describe la entrada.
        let args = args();
        let last = args.iter().rposition(|item| item == "-pix_fmt").unwrap_or_default();

        assert_eq!(args.get(last + 1).map(String::as_str), Some("yuv420p"));
    }

    #[test]
    fn the_index_is_moved_to_the_front() {
        assert_eq!(value_after(&args(), "-movflags").as_deref(), Some("+faststart"));
    }

    #[test]
    fn the_destination_goes_last() {
        // FFmpeg interpreta el último argumento suelto como la salida; ponerlo
        // en otro sitio lo convertiría en una entrada más.
        assert_eq!(args().last().map(String::as_str), Some(r"C:\Vídeos\grabacion.mp4"));
    }

    #[test]
    fn an_existing_file_is_overwritten_without_asking() {
        // Sin `-y`, FFmpeg se queda esperando una respuesta que nadie va a dar.
        assert!(args().contains(&"-y".to_owned()));
    }

    #[test]
    fn a_path_with_spaces_travels_as_one_argument() {
        // Los argumentos van al proceso sin pasar por un intérprete de órdenes,
        // así que no hay que entrecomillar nada.
        let path = PathBuf::from(r"C:\Mis Vídeos\otra carpeta\grabación final.mp4");
        let args = encode_args(&spec(), &path);

        assert_eq!(args.last().map(PathBuf::from), Some(path));
    }
}
