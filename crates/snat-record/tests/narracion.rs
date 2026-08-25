//! Narración sobre un montaje, de extremo a extremo (HU-14).
//!
//! Monta un vídeo de verdad, graba el micrófono encima y mide el resultado con
//! `ffprobe`. Lo que comprueba no se puede comprobar con asertos sobre
//! argumentos: que **el montaje no se acorta** cuando la narración es más
//! corta, y que la voz acaba dentro del archivo.
//!
//! Ignorada por defecto: necesita micrófono. Se lanza con
//! `cargo test -p snat-record --test narracion -- --ignored --nocapture`.

#![expect(clippy::unwrap_used, reason = "es una prueba")]

use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// Segundos que dura cada imagen del montaje.
const PER_SLIDE: u64 = 3;

/// Imágenes del montaje. Tres a tres segundos son nueve de vídeo.
const SLIDES: usize = 3;

/// Escribe una imagen sólida.
fn solid(folder: &Path, name: &str, tint: u8) -> std::path::PathBuf {
    let path = folder.join(name);
    image::RgbaImage::from_pixel(640, 480, image::Rgba([tint, 60, 90, 255])).save(&path).unwrap();
    path
}

/// Pregunta a `ffprobe` por un campo de un flujo.
fn probe(path: &Path, stream: &str, field: &str) -> String {
    let ffprobe = ffmpeg_sidecar::paths::ffmpeg_path().parent().unwrap().join("ffprobe.exe");

    let output = Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            stream,
            "-show_entries",
            &format!("stream={field}"),
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(path)
        .output()
        .unwrap();

    assert!(output.status.success(), "ffprobe falló: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn seconds_of(path: &Path, stream: &str) -> f64 {
    probe(path, stream, "duration").parse().unwrap_or(0.0)
}

/// Monta un vídeo mudo de [`SLIDES`] imágenes.
fn montar(folder: &Path) -> std::path::PathBuf {
    let imagenes: Vec<_> = (0..SLIDES)
        .map(|index| solid(folder, &format!("slide{index}.png"), 40 + index as u8 * 60))
        .collect();

    let salida = folder.join("guia.mp4");
    let options = snat_record::SlideshowOptions {
        each: Duration::from_secs(PER_SLIDE),
        ..Default::default()
    };
    snat_record::build_slideshow(&imagenes, &options, &salida).unwrap();
    salida
}

#[test]
#[ignore = "necesita micrófono y monta un vídeo con FFmpeg"]
fn una_narracion_corta_no_acorta_el_montaje() {
    // Es lo que separa esta historia de la grabación con sonido: quien narra
    // puede callarse a mitad, y el montaje tiene que seguir entero. Con un
    // `-shortest` a secas, el vídeo se quedaría en los tres segundos que se
    // habló y se perderían dos imágenes.
    let folder = tempfile::tempdir().unwrap();
    let video = montar(folder.path());

    let mudo = seconds_of(&video, "v:0");
    assert!(probe(&video, "a:0", "codec_name").is_empty(), "el montaje nace mudo");

    let narracion = match snat_record::Narration::start(&video) {
        Ok(narracion) => narracion,
        Err(err) => {
            println!("sin micrófono en este equipo ({err})");
            return;
        }
    };
    // Se narra bastante menos de lo que dura el montaje.
    std::thread::sleep(Duration::from_secs(3));
    let narrado = narracion.finish().unwrap();

    let video_final = seconds_of(&narrado, "v:0");
    let audio_final = seconds_of(&narrado, "a:0");

    println!(
        "montaje mudo {mudo:.2} s · narrado {video_final:.2} s de imagen y {audio_final:.2} de voz"
    );

    assert_eq!(narrado, video, "el sonido va al mismo archivo");
    assert_eq!(probe(&narrado, "a:0", "codec_name"), "aac");
    assert!(
        (video_final - mudo).abs() < 0.5,
        "el montaje pasó de {mudo:.2} s a {video_final:.2}: se ha recortado"
    );
    assert!(
        (audio_final - video_final).abs() < 0.5,
        "la voz dura {audio_final:.2} s sobre {video_final:.2} de imagen; el relleno no llegó"
    );
}

#[test]
#[ignore = "necesita micrófono y monta un vídeo con FFmpeg"]
fn volver_a_narrar_sustituye_la_toma_anterior() {
    // Si se acumularan pistas, un reproductor corriente seguiría sonando la
    // primera y repetir la toma no serviría de nada.
    let folder = tempfile::tempdir().unwrap();
    let video = montar(folder.path());

    for intento in 1..=2 {
        let Ok(narracion) = snat_record::Narration::start(&video) else {
            println!("sin micrófono en este equipo");
            return;
        };
        std::thread::sleep(Duration::from_secs(2));
        narracion.finish().unwrap();
        println!("toma {intento} guardada");
    }

    let pistas = probe(&video, "a", "index").lines().count();
    assert_eq!(pistas, 1, "quedaron {pistas} pistas de sonido");
    assert!(seconds_of(&video, "v:0") > f64::from(SLIDES as u32) * 0.8, "el montaje sigue entero");
}

#[test]
#[ignore = "necesita micrófono y monta un vídeo con FFmpeg"]
fn descartar_una_toma_deja_el_montaje_intacto() {
    let folder = tempfile::tempdir().unwrap();
    let video = montar(folder.path());
    let antes = std::fs::metadata(&video).unwrap().len();

    let Ok(narracion) = snat_record::Narration::start(&video) else {
        println!("sin micrófono en este equipo");
        return;
    };
    std::thread::sleep(Duration::from_secs(2));
    narracion.cancel();

    assert_eq!(std::fs::metadata(&video).unwrap().len(), antes, "el montaje cambió");
    assert!(probe(&video, "a:0", "codec_name").is_empty(), "no debería haber sonido");

    // Y no queda basura al lado: el WAV de la toma descartada se borra.
    let sobras: Vec<_> = std::fs::read_dir(folder.path())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "wav"))
        .collect();
    assert!(sobras.is_empty(), "quedaron {} archivos de voz sueltos", sobras.len());
}
