//! Grabación con sonido, de extremo a extremo (HU-10).
//!
//! Graba la pantalla de verdad con audio, y mide el archivo con `ffprobe`. Es lo
//! único que demuestra el criterio de aceptación de la historia: **que el audio
//! no se desincroniza**. Un aserto sobre argumentos de FFmpeg no lo prueba, y
//! mirar el vídeo a ojo tampoco: un desfase de medio segundo no se ve.
//!
//! Ignorada por defecto: necesita sesión interactiva y dispositivos reales. Se
//! lanza con
//! `cargo test -p snat-record --test audio_video -- --ignored --nocapture`.

#![expect(clippy::unwrap_used, reason = "es una prueba")]

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use snat_record::{Recording, RecordingSettings};

/// Cuánto se graba.
///
/// Un minuto: la historia habla de que el audio no se desincronice «en
/// grabaciones largas», y un desfase por vuelta que en diez segundos no se nota
/// aquí ya se ve.
const SECONDS: u64 = 60;

/// Desfase máximo tolerable entre las dos pistas, en segundos.
const TOLERANCE: f64 = 0.5;

fn settings(folder: &Path, microphone: bool, system_audio: bool) -> RecordingSettings {
    RecordingSettings {
        fps: 10,
        quality: snat_record::Quality::Small,
        include_cursor: false,
        // Sin cámara salvo que la prueba la pida; ver `camara.rs`.
        camera: false,
        camera_index: 0,
        camera_overlay: snat_record::camera::Overlay::default(),
        microphone,
        system_audio,
        directory: folder.to_path_buf(),
        filename_template: "con-audio".to_owned(),
    }
}

/// Pregunta a `ffprobe` por un campo de un flujo concreto.
///
/// Devuelve vacío si el flujo no existe, que es como se comprueba que una
/// grabación muda no lleva pista de sonido.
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

/// Duración de un flujo, en segundos.
fn seconds_of(path: &Path, stream: &str) -> f64 {
    probe(path, stream, "duration").parse().unwrap_or(0.0)
}

/// Graba durante [`SECONDS`] con las fuentes indicadas.
fn grabar(folder: &Path, microphone: bool, system_audio: bool) -> snat_record::Finished {
    let recording = Recording::start(&settings(folder, microphone, system_audio), None).unwrap();
    std::thread::sleep(Duration::from_secs(SECONDS));
    recording.stop().unwrap()
}

#[test]
#[ignore = "graba de verdad y necesita dispositivos de audio"]
fn el_sonido_del_sistema_acompana_al_video_sin_desfase() {
    let dir = tempfile::tempdir().unwrap();
    let salida = grabar(dir.path(), false, true);

    let video = seconds_of(&salida.path, "v:0");
    let audio = seconds_of(&salida.path, "a:0");
    let codec = probe(&salida.path, "a:0", "codec_name");

    println!("vídeo {video:.2} s · audio {audio:.2} s · {codec} · {} bytes", salida.bytes);

    assert_eq!(codec, "aac", "el sonido tiene que ir en un códec que reproduzca cualquier cosa");
    assert!(video > 0.0 && audio > 0.0, "faltan flujos: vídeo {video}, audio {audio}");
    assert!(
        (video - audio).abs() < TOLERANCE,
        "el sonido se separa {:.2} s de la imagen en {SECONDS} s de grabación",
        (video - audio).abs()
    );
}

#[test]
#[ignore = "graba de verdad y necesita dispositivos de audio"]
fn las_dos_fuentes_a_la_vez_dan_una_sola_pista() {
    // Se mezclan al multiplexar: son dos micrófonos del mismo momento, no dos
    // opciones entre las que elegir al reproducir. Un reproductor corriente solo
    // suena la primera pista, así que dejarlas separadas perdería una.
    let dir = tempfile::tempdir().unwrap();
    let salida = grabar(dir.path(), true, true);

    let pistas = probe(&salida.path, "a", "index").lines().count();
    let video = seconds_of(&salida.path, "v:0");
    let audio = seconds_of(&salida.path, "a:0");

    println!("{pistas} pista(s) · vídeo {video:.2} s · audio {audio:.2} s");

    assert_eq!(pistas, 1, "las dos fuentes tienen que acabar mezcladas");
    assert!((video - audio).abs() < TOLERANCE, "desfase de {:.2} s", (video - audio).abs());
}

#[test]
#[ignore = "graba de verdad"]
fn sin_fuentes_el_video_sigue_siendo_mudo() {
    // Lo de siempre tiene que seguir funcionando: sin marcar nada, ni se abre un
    // dispositivo ni se multiplexa.
    let dir = tempfile::tempdir().unwrap();
    let recording = Recording::start(&settings(dir.path(), false, false), None).unwrap();
    std::thread::sleep(Duration::from_secs(3));
    let salida = recording.stop().unwrap();

    assert!(probe(&salida.path, "a:0", "codec_name").is_empty(), "no debería haber sonido");
    assert!(seconds_of(&salida.path, "v:0") > 0.0, "pero sí imagen");
}

#[test]
#[ignore = "graba de verdad y necesita dispositivos de audio"]
fn la_pausa_para_el_sonido_igual_que_la_imagen() {
    // Si el sonido siguiera grabando en pausa, al reanudar duraría más que la
    // imagen y todo lo posterior se oiría antes de lo que se ve.
    let dir = tempfile::tempdir().unwrap();
    let mut recording = Recording::start(&settings(dir.path(), false, true), None).unwrap();

    std::thread::sleep(Duration::from_secs(5));
    recording.pause().unwrap();
    std::thread::sleep(Duration::from_secs(5));
    recording.resume().unwrap();
    std::thread::sleep(Duration::from_secs(5));
    let salida = recording.stop().unwrap();

    let video = seconds_of(&salida.path, "v:0");
    let audio = seconds_of(&salida.path, "a:0");

    println!("tras pausar cinco segundos: vídeo {video:.2} s · audio {audio:.2} s");

    assert!(video < 12.0, "la pausa no debería contar en el vídeo: {video:.2} s");
    assert!((video - audio).abs() < TOLERANCE, "desfase de {:.2} s", (video - audio).abs());
}
