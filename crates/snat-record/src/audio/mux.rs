//! Junta el vídeo ya grabado con sus pistas de audio (HU-10).
//!
//! # El vídeo no se vuelve a codificar
//!
//! `-c:v copy` copia el flujo de imagen tal y como salió del grabador. Una
//! grabación de diez minutos se multiplexa en un par de segundos en vez de en
//! varios minutos, y —lo que importa más— la calidad es exactamente la que se
//! grabó: no hay una segunda pasada con pérdida encima de la primera.
//!
//! # Por qué recortar al más corto
//!
//! El audio se rellena con silencio hasta el reloj de la grabación y el vídeo
//! dura lo que el codificador consiguiera escribir. Con suerte coinciden, pero
//! si el equipo se atragantó el vídeo sale más corto, y sin `-shortest` el
//! archivo acabaría con unos segundos de sonido sobre un fotograma congelado.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{RecordError, Result};
use crate::ffmpeg;

/// Tasa del audio codificado.
///
/// 160 kbit/s en AAC es transparente para voz y sonidos de interfaz, que es todo
/// lo que graba Snat, y sobre una grabación de pantalla de varios megas no se
/// nota en el tamaño.
const AUDIO_BITRATE: &str = "160k";

/// Frecuencia a la que se llevan todas las pistas antes de mezclarlas.
///
/// 48 kHz es lo que usa Windows para el punto de reproducción y lo que espera un
/// MP4; el micrófono puede venir a otra, de ahí que haya que igualarlas.
const MIX_RATE: u32 = 48_000;

/// Qué manda cuando el vídeo y el audio no duran lo mismo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Fit {
    /// Se recorta al más corto.
    ///
    /// Es lo que quiere una grabación: las dos pistas empezaron a la vez y
    /// deberían acabar a la vez. Si el codificador se quedó atrás, el archivo no
    /// debe terminar con sonido sobre un fotograma congelado.
    #[default]
    Shortest,
    /// El vídeo manda: el audio se alarga con silencio si se queda corto.
    ///
    /// Es lo que quiere una narración (HU-14). Quien narra puede callarse antes
    /// de que acabe el montaje, y recortar ahí se llevaría por delante las
    /// últimas imágenes: se dejaría de ver lo que se había montado por haber
    /// dejado de hablar.
    Video,
}

/// Argumentos para juntar un vídeo con sus pistas de audio.
///
/// Con más de una pista se mezclan en una sola: son dos micrófonos del mismo
/// momento —el de verdad y el del sistema—, no dos opciones entre las que
/// elegir al reproducir.
#[must_use]
pub fn merge_args(video: &Path, tracks: &[PathBuf], fit: Fit, output: &Path) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    // Un solo camino para añadir: mezclar un cierre que captura `args` con
    // empujones directos no compila, y con dos formas de hacerlo el orden de los
    // argumentos se vuelve difícil de seguir.
    let add = |values: &[&str], args: &mut Vec<String>| {
        args.extend(values.iter().map(|value| (*value).to_owned()));
    };

    add(&["-y", "-hide_banner", "-loglevel", "error"], &mut args);

    add(&["-i"], &mut args);
    args.push(video.display().to_string());
    for track in tracks {
        add(&["-i"], &mut args);
        args.push(track.display().to_string());
    }

    // Con una sola pista y sin nada que alargar no hace falta grafo de filtros:
    // montar uno de una entrada es trabajo por nada.
    let plain = tracks.len() == 1 && fit == Fit::Shortest;

    if plain {
        add(&["-map", "0:v", "-map", "1:a"], &mut args);
    } else {
        // `normalize=0` es imprescindible: por omisión `amix` divide entre el
        // número de entradas, así que mezclar micrófono y sistema dejaría los
        // dos a la mitad de volumen y la narración se oiría lejana.
        //
        // El remuestreo previo tampoco es opcional: los dos dispositivos no
        // tienen por qué ir a la misma frecuencia —en la máquina de desarrollo
        // el micrófono va a 44,1 kHz y los altavoces a 48— y `amix` rechaza
        // entradas que no coinciden en formato.
        let chain: String = (1..=tracks.len())
            .map(|index| format!("[{index}:a]aresample={MIX_RATE}[pista{index}];"))
            .collect();
        let inputs: String =
            (1..=tracks.len()).map(|index| format!("[pista{index}]")).collect::<Vec<_>>().join("");

        // Con una sola pista no hay nada que mezclar, pero sí puede haber que
        // alargarla; se enlaza directamente con el relleno.
        let mixed = if tracks.len() > 1 {
            format!("{inputs}amix=inputs={}:duration=longest:normalize=0", tracks.len())
        } else {
            format!("{inputs}anull")
        };

        // `apad` alarga con silencio sin límite; quien pone el final es
        // `-shortest`, que corta por donde acabe el vídeo.
        let padding = match fit {
            Fit::Shortest => String::new(),
            Fit::Video => ",apad".to_owned(),
        };

        add(&["-filter_complex"], &mut args);
        args.push(format!("{chain}{mixed}{padding}[mezcla]"));
        add(&["-map", "0:v", "-map", "[mezcla]"], &mut args);
    }

    add(&["-c:v", "copy", "-c:a", "aac", "-b:a", AUDIO_BITRATE], &mut args);
    add(&["-shortest"], &mut args);
    // El índice al principio, igual que en la grabación: si no, el archivo
    // remultiplexado se reproduciría peor que el original.
    add(&["-movflags", "+faststart"], &mut args);

    args.push(output.display().to_string());
    args
}

/// Nombre del archivo intermedio del multiplexado.
///
/// FFmpeg no puede escribir sobre el mismo archivo que está leyendo, así que se
/// escribe al lado y se renombra encima al terminar. El nombre lleva un sufijo
/// que ningún vídeo de Snat usa, para no pisar una grabación anterior.
#[must_use]
pub fn staged(video: &Path) -> PathBuf {
    let stem = video.file_stem().map_or_else(|| "grabacion".into(), |s| s.to_string_lossy());
    let extension = video.extension().map_or_else(|| "mp4".into(), |e| e.to_string_lossy());
    video.with_file_name(format!("{stem}.con-audio.{extension}"))
}

/// Junta el vídeo con sus pistas y devuelve la ruta del resultado.
///
/// El resultado sustituye al vídeo original: es el mismo archivo que el usuario
/// pidió grabar, ahora con sonido.
///
/// # Errors
///
/// Devuelve [`RecordError::Encoding`] si FFmpeg rechaza la mezcla y
/// [`RecordError::Io`] si el renombrado final falla.
pub fn merge(video: &Path, tracks: &[PathBuf], fit: Fit) -> Result<PathBuf> {
    if tracks.is_empty() {
        return Ok(video.to_path_buf());
    }

    let binary = ffmpeg::resolve()?;
    let staged = staged(video);

    let output = Command::new(&binary)
        .args(merge_args(video, tracks, fit, &staged))
        .output()
        .map_err(|source| RecordError::Spawn { path: binary.clone(), source })?;

    if !output.status.success() {
        let _ = std::fs::remove_file(&staged);
        return Err(RecordError::Encoding {
            details: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }

    // El renombrado es lo último: hasta aquí, el vídeo mudo sigue intacto en su
    // sitio. Si algo se cayera antes, el usuario tendría su grabación sin
    // sonido, que es mejor que no tener nada.
    std::fs::rename(&staged, video).map_err(|source| RecordError::io(video, source))?;

    tracing::info!(pistas = tracks.len(), ?fit, ruta = %video.display(), "audio unido al vídeo");
    Ok(video.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video() -> PathBuf {
        PathBuf::from(r"C:\Vídeos\snat-2026.mp4")
    }

    fn pista(nombre: &str) -> PathBuf {
        PathBuf::from(format!(r"C:\Vídeos\snat-2026.{nombre}.wav"))
    }

    fn value_after(args: &[String], flag: &str) -> Option<String> {
        args.iter().position(|arg| arg == flag).and_then(|at| args.get(at + 1)).cloned()
    }

    #[test]
    fn el_video_se_copia_sin_recodificar() {
        // Recodificar costaría minutos y metería una segunda pérdida sobre la
        // primera.
        let args =
            merge_args(&video(), &[pista("microfono")], Fit::Shortest, Path::new("salida.mp4"));

        assert_eq!(value_after(&args, "-c:v").as_deref(), Some("copy"));
    }

    #[test]
    fn una_sola_pista_no_pasa_por_el_mezclador() {
        // Montar un `amix` de una entrada es trabajo por nada.
        let args =
            merge_args(&video(), &[pista("microfono")], Fit::Shortest, Path::new("salida.mp4"));

        assert!(!args.iter().any(|arg| arg == "-filter_complex"));
        assert!(args.windows(2).any(|par| par[0] == "-map" && par[1] == "1:a"));
    }

    #[test]
    fn dos_pistas_se_mezclan_en_una() {
        let args = merge_args(
            &video(),
            &[pista("microfono"), pista("sistema")],
            Fit::Shortest,
            Path::new("salida.mp4"),
        );
        let filtro = value_after(&args, "-filter_complex").expect("hay filtro");

        // Las dos entran, cada una por su pasada de remuestreo; ver
        // `las_pistas_se_igualan_antes_de_mezclarse`.
        assert!(filtro.contains("[1:a]") && filtro.contains("[2:a]"), "entran las dos: {filtro}");
        assert!(filtro.contains("amix=inputs=2"), "{filtro}");
    }

    #[test]
    fn la_mezcla_no_baja_el_volumen() {
        // Sin `normalize=0`, `amix` reparte el volumen entre las entradas y la
        // narración se oye a la mitad.
        let args = merge_args(
            &video(),
            &[pista("microfono"), pista("sistema")],
            Fit::Shortest,
            Path::new("salida.mp4"),
        );
        let filtro = value_after(&args, "-filter_complex").expect("hay filtro");

        assert!(filtro.contains("normalize=0"), "{filtro}");
    }

    #[test]
    fn el_resultado_se_recorta_al_mas_corto() {
        // Si no, el archivo acabaría con sonido sobre un fotograma congelado.
        let args =
            merge_args(&video(), &[pista("microfono")], Fit::Shortest, Path::new("salida.mp4"));

        assert!(args.iter().any(|arg| arg == "-shortest"));
    }

    #[test]
    fn el_video_entra_el_primero() {
        // El orden fija los índices que usan los `-map`: si el audio entrara
        // antes, `0:v` no existiría.
        let args =
            merge_args(&video(), &[pista("microfono")], Fit::Shortest, Path::new("salida.mp4"));
        let primera = args.iter().position(|arg| arg == "-i").expect("hay entrada");

        assert_eq!(args[primera + 1], video().display().to_string());
    }

    #[test]
    fn el_intermedio_no_pisa_al_original() {
        // FFmpeg no puede escribir sobre el archivo que está leyendo.
        let staged = staged(&video());

        assert_ne!(staged, video());
        assert_eq!(staged.parent(), video().parent());
        assert_eq!(staged.extension().and_then(|e| e.to_str()), Some("mp4"));
    }

    #[test]
    fn el_intermedio_conserva_el_contenedor() {
        // Con extensión `.webm` FFmpeg elegiría otro contenedor por el nombre y
        // el renombrado final dejaría un archivo que miente sobre lo que es.
        let webm = PathBuf::from(r"C:\Vídeos\snat.webm");

        assert_eq!(staged(&webm).extension().and_then(|e| e.to_str()), Some("webm"));
    }

    #[test]
    fn sin_pistas_no_se_llama_a_ffmpeg() {
        // La ruta rápida: no hay nada que mezclar.
        assert_eq!(merge(&video(), &[], Fit::Shortest).expect("sin pistas"), video());
    }

    #[test]
    fn las_pistas_se_igualan_antes_de_mezclarse() {
        // Los dos dispositivos pueden ir a frecuencias distintas —en la máquina
        // de desarrollo van a 44,1 y a 48 kHz— y `amix` rechaza entradas que no
        // coinciden.
        let args = merge_args(
            &video(),
            &[pista("microfono"), pista("sistema")],
            Fit::Shortest,
            Path::new("salida.mp4"),
        );
        let filtro = value_after(&args, "-filter_complex").expect("hay filtro");

        assert_eq!(filtro.matches("aresample=48000").count(), 2, "{filtro}");
        assert!(filtro.contains("[pista1][pista2]amix"), "{filtro}");
    }

    #[test]
    fn una_narracion_corta_no_recorta_el_montaje() {
        // Quien narra puede callarse antes de que acabe el montaje; sin `apad`
        // el `-shortest` cortaría el vídeo por donde dejó de hablar.
        let args = merge_args(&video(), &[pista("narracion")], Fit::Video, Path::new("salida.mp4"));
        let filtro = value_after(&args, "-filter_complex").expect("hay filtro");

        assert!(filtro.contains("apad"), "{filtro}");
        assert!(args.iter().any(|arg| arg == "-shortest"), "el vídeo pone el final");
    }

    #[test]
    fn una_grabacion_no_alarga_el_audio() {
        // Aquí las dos pistas empezaron a la vez; rellenar sería inventar.
        let args =
            merge_args(&video(), &[pista("microfono")], Fit::Shortest, Path::new("salida.mp4"));

        assert!(!args.iter().any(|arg| arg.contains("apad")), "{args:?}");
    }

    #[test]
    fn el_relleno_no_pierde_la_pista() {
        // Con una sola entrada no hay mezcla, pero la pista tiene que llegar
        // igual a la salida.
        let args = merge_args(&video(), &[pista("narracion")], Fit::Video, Path::new("salida.mp4"));
        let filtro = value_after(&args, "-filter_complex").expect("hay filtro");

        assert!(filtro.starts_with("[1:a]aresample=48000[pista1];"), "{filtro}");
        assert!(filtro.ends_with("[mezcla]"), "{filtro}");
        assert!(args.windows(2).any(|par| par[0] == "-map" && par[1] == "[mezcla]"));
    }

    #[test]
    fn narrar_sustituye_lo_que_hubiera() {
        // Solo se toma el vídeo de la entrada original, así que volver a narrar
        // reemplaza la narración anterior en vez de acumular pistas.
        let args = merge_args(&video(), &[pista("narracion")], Fit::Video, Path::new("salida.mp4"));

        assert!(args.windows(2).any(|par| par[0] == "-map" && par[1] == "0:v"));
        assert!(!args.windows(2).any(|par| par[0] == "-map" && par[1] == "0:a"));
    }
}
