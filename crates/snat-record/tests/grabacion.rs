// La exención de `clippy.toml` para `unwrap` solo alcanza a las funciones
// marcadas `#[test]`; las auxiliares de este archivo se quedaban fuera.
#![allow(clippy::unwrap_used)]

//! Grabación de extremo a extremo contra la pantalla real.
//!
//! Estas pruebas graban de verdad: abren una sesión de Windows Graphics
//! Capture, lanzan FFmpeg y comprueban el MP4 resultante con `ffprobe`. No
//! corren solas —necesitan sesión interactiva y descargan FFmpeg la primera
//! vez— pero son las únicas que demuestran que la tubería entera funciona.
//!
//! Lo que no se puede comprobar sin ellas: que el formato de píxel declarado
//! coincide con el que entrega la captura, que las dimensiones impares no
//! tumban la codificación, y que cerrar la tubería deja un MP4 con índice.

use std::process::Command;
use std::time::Duration;

use snat_record::{Recording, RecordingSettings};

/// Ajustes que escriben en una carpeta temporal, a poca cadencia y calidad baja
/// para que la prueba tarde lo menos posible.
fn settings(folder: &std::path::Path) -> RecordingSettings {
    RecordingSettings {
        fps: 10,
        quality: snat_record::Quality::Small,
        include_cursor: false,
        // Sin cámara salvo que la prueba la pida; ver `camara.rs`.
        camera: false,
        camera_index: 0,
        camera_overlay: snat_record::camera::Overlay::default(),
        // Sin sonido salvo que la prueba lo pida; ver `audio_video.rs`.
        microphone: false,
        system_audio: false,
        directory: folder.to_path_buf(),
        filename_template: "prueba".to_owned(),
    }
}

/// Pregunta a `ffprobe` por un campo del primer flujo de vídeo.
fn probe(path: &std::path::Path, field: &str) -> String {
    // `ffprobe` viaja en el mismo paquete que `ffmpeg` y queda a su lado; el
    // sidecar no expone una función para localizarlo.
    let ffprobe = ffmpeg_sidecar::paths::ffmpeg_path().parent().unwrap().join("ffprobe.exe");

    let output = Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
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

/// Graba durante el tiempo indicado y devuelve el resultado.
fn record_for(folder: &std::path::Path, seconds: u64) -> snat_record::Finished {
    let recording = Recording::start(&settings(folder), None).unwrap();
    std::thread::sleep(Duration::from_secs(seconds));
    recording.stop().unwrap()
}

#[test]
#[ignore = "graba la pantalla real y descarga FFmpeg la primera vez"]
fn a_recording_produces_a_playable_file() {
    let folder = tempfile::tempdir().unwrap();
    let finished = record_for(folder.path(), 3);

    assert!(finished.path.is_file(), "no se escribió {}", finished.path.display());
    assert!(finished.bytes > 1024, "el archivo pesa solo {} bytes", finished.bytes);
}

#[test]
#[ignore = "graba la pantalla real"]
fn the_recording_is_h264_in_an_mp4() {
    let folder = tempfile::tempdir().unwrap();
    let finished = record_for(folder.path(), 2);

    assert_eq!(probe(&finished.path, "codec_name"), "h264");
}

#[test]
#[ignore = "graba la pantalla real"]
fn the_recording_uses_a_widely_playable_pixel_format() {
    // Con `yuv444p` el archivo existe pero muchos reproductores no lo abren.
    let folder = tempfile::tempdir().unwrap();
    let finished = record_for(folder.path(), 2);

    assert_eq!(probe(&finished.path, "pix_fmt"), "yuv420p");
}

#[test]
#[ignore = "graba la pantalla real"]
fn the_recorded_size_has_even_sides() {
    // Es lo que garantiza el filtro `crop`; un lado impar haría fallar a x264.
    let folder = tempfile::tempdir().unwrap();
    let finished = record_for(folder.path(), 2);

    let width: u32 = probe(&finished.path, "width").parse().unwrap();
    let height: u32 = probe(&finished.path, "height").parse().unwrap();

    assert_eq!(width % 2, 0, "ancho impar: {width}");
    assert_eq!(height % 2, 0, "alto impar: {height}");
}

#[test]
#[ignore = "graba la pantalla real"]
fn the_video_lasts_about_as_long_as_the_recording() {
    // El margen es amplio a propósito: arrancar la captura y cerrar el índice
    // cuestan su tiempo, y la máquina puede ir cargada.
    let folder = tempfile::tempdir().unwrap();
    let finished = record_for(folder.path(), 4);

    let duration: f64 = probe(&finished.path, "duration").parse().unwrap();

    assert!(
        (2.0..6.5).contains(&duration),
        "cuatro segundos de grabación dieron un vídeo de {duration:.2} s"
    );
}

#[test]
#[ignore = "graba la pantalla real"]
fn a_paused_stretch_does_not_reach_the_video() {
    // Dos segundos grabando, tres en pausa, dos grabando: el vídeo debe durar
    // unos cuatro segundos y no siete.
    let folder = tempfile::tempdir().unwrap();
    let mut recording = Recording::start(&settings(folder.path()), None).unwrap();

    std::thread::sleep(Duration::from_secs(2));
    recording.pause().unwrap();
    std::thread::sleep(Duration::from_secs(3));
    recording.resume().unwrap();
    std::thread::sleep(Duration::from_secs(2));

    let finished = recording.stop().unwrap();
    let duration: f64 = probe(&finished.path, "duration").parse().unwrap();

    assert!(duration < 6.0, "los tres segundos de pausa se colaron: el vídeo dura {duration:.2} s");
    assert!(duration > 1.5, "el vídeo se quedó en {duration:.2} s");
}

#[test]
#[ignore = "graba la pantalla real"]
fn pausing_twice_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let mut recording = Recording::start(&settings(folder.path()), None).unwrap();

    recording.pause().unwrap();
    assert!(recording.pause().is_err(), "pausar dos veces debería quejarse");
}

#[test]
#[ignore = "graba la pantalla real"]
fn resuming_without_pausing_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let mut recording = Recording::start(&settings(folder.path()), None).unwrap();

    assert!(recording.resume().is_err(), "reanudar sin pausar debería quejarse");
}

// --- Conversión a GIF (HU-11) ---

#[test]
#[ignore = "graba la pantalla real y la convierte"]
fn a_recording_becomes_a_playable_gif() {
    let folder = tempfile::tempdir().unwrap();
    let finished = record_for(folder.path(), 3);

    let options = snat_record::GifOptions { fps: 8, width: Some(320), ..Default::default() };
    let gif = snat_record::to_gif(&finished.path, &options).unwrap();

    assert!(gif.is_file(), "no se escribió {}", gif.display());

    // La firma del formato: sin ella, ningún visor lo abre.
    let bytes = std::fs::read(&gif).unwrap();
    assert_eq!(&bytes[..6], b"GIF89a");
}

#[test]
#[ignore = "graba la pantalla real y la convierte"]
fn the_gif_keeps_the_requested_width() {
    let folder = tempfile::tempdir().unwrap();
    let finished = record_for(folder.path(), 2);

    let options = snat_record::GifOptions { fps: 8, width: Some(240), ..Default::default() };
    let gif = snat_record::to_gif(&finished.path, &options).unwrap();

    assert_eq!(probe(&gif, "width"), "240");
}

#[test]
#[ignore = "graba la pantalla real y la convierte"]
fn the_gif_carries_real_content() {
    // Un GIF pesa **más** que el MP4 del que sale: comprime mucho peor. Medido
    // sobre tres segundos de escritorio, 128 KB de GIF frente a 98 KB de vídeo.
    // Por eso las opciones por defecto bajan cadencia y anchura; sin eso, a
    // resolución completa el archivo se dispara.
    let folder = tempfile::tempdir().unwrap();
    let finished = record_for(folder.path(), 3);

    let gif = snat_record::to_gif(&finished.path, &snat_record::GifOptions::default()).unwrap();
    let peso = std::fs::metadata(&gif).unwrap().len();

    // Un GIF de unos pocos cientos de bytes sería un solo fotograma en blanco.
    assert!(peso > 10_000, "el GIF pesa solo {peso} B: parece vacío");
}

#[test]
#[ignore = "graba la pantalla real y la convierte"]
fn a_trimmed_gif_is_shorter_than_the_whole_recording() {
    let folder = tempfile::tempdir().unwrap();
    let finished = record_for(folder.path(), 5);

    let entero = snat_record::to_gif(&finished.path, &snat_record::GifOptions::default()).unwrap();
    let completo = std::fs::metadata(&entero).unwrap().len();

    let recortado =
        snat_record::GifOptions { duration: Some(Duration::from_secs(1)), ..Default::default() };
    let trozo = snat_record::to_gif(&finished.path, &recortado).unwrap();
    let parcial = std::fs::metadata(&trozo).unwrap().len();

    assert!(parcial < completo, "recortado {parcial} B, entero {completo} B");
}

// --- Conversión a WebM (HU-29) ---

#[test]
#[ignore = "graba la pantalla real y la convierte"]
fn a_recording_becomes_a_playable_webm() {
    let folder = tempfile::tempdir().unwrap();
    let finished = record_for(folder.path(), 3);

    let webm = snat_record::to_webm(&finished.path, &snat_record::WebmOptions::default()).unwrap();

    assert!(webm.is_file(), "no se escribió {}", webm.display());

    // La firma de Matroska, que es el contenedor de WebM. Sin ella ningún
    // navegador lo reproduce.
    let bytes = std::fs::read(&webm).unwrap();
    assert_eq!(&bytes[..4], &[0x1A, 0x45, 0xDF, 0xA3]);

    // Y el códec tiene que ser VP9: un WebM con otra cosa dentro lo rechazan
    // navegadores que sí aceptarían VP9.
    assert_eq!(probe(&webm, "codec_name"), "vp9");
}

#[test]
#[ignore = "graba la pantalla real y la convierte"]
fn the_webm_keeps_the_requested_width() {
    let folder = tempfile::tempdir().unwrap();
    let finished = record_for(folder.path(), 2);

    let options = snat_record::WebmOptions { width: Some(320), ..Default::default() };
    let webm = snat_record::to_webm(&finished.path, &options).unwrap();

    assert_eq!(probe(&webm, "width"), "320");

    // La altura tiene que salir par: con submuestreo de color, una impar
    // rompería la codificación.
    let alto: u32 = probe(&webm, "height").parse().unwrap();
    assert_eq!(alto % 2, 0, "altura impar: {alto}");
}

#[test]
#[ignore = "graba la pantalla real y la convierte"]
fn better_quality_produces_a_bigger_file() {
    // Es lo que el ajuste promete. Si la escala de VP9 se hubiera copiado de la
    // de x264, esto saldría al revés o casi igual.
    let folder = tempfile::tempdir().unwrap();
    let finished = record_for(folder.path(), 3);

    let mut tamanos = Vec::new();
    for quality in [snat_record::Quality::Small, snat_record::Quality::High] {
        let options = snat_record::WebmOptions { quality, ..Default::default() };
        let webm = snat_record::to_webm(&finished.path, &options).unwrap();
        tamanos.push(std::fs::metadata(&webm).unwrap().len());

        // Cada pasada escribe en la misma ruta, así que se mide antes de seguir.
        std::fs::remove_file(&webm).unwrap();
    }

    assert!(tamanos[1] > tamanos[0], "ligera {} B, alta {} B", tamanos[0], tamanos[1]);
}

// --- Recorte y corte (HU-12) ---

/// Duración del vídeo según `ffprobe`, en segundos.
fn seconds_of(path: &std::path::Path) -> f64 {
    probe(path, "duration").parse().unwrap_or(0.0)
}

#[test]
#[ignore = "graba la pantalla real y la recorta"]
fn keeping_a_span_leaves_a_shorter_playable_video() {
    let folder = tempfile::tempdir().unwrap();
    let finished = record_for(folder.path(), 8);
    let entero = seconds_of(&finished.path);

    let span = snat_record::Span::new(Duration::from_secs(2), Duration::from_secs(5)).unwrap();
    let recorte = snat_record::trim_keep(&finished.path, span).unwrap();

    assert!(recorte.is_file(), "no se escribió {}", recorte.display());
    assert_eq!(probe(&recorte, "codec_name"), "h264");

    // Copiar solo corta en fotogramas clave, y Snat pone uno cada dos segundos;
    // por eso la tolerancia y no una igualdad exacta.
    let trozo = seconds_of(&recorte);
    assert!(trozo < entero, "el recorte ({trozo}) no es más corto que el original ({entero})");
    assert!((trozo - 3.0).abs() < 2.5, "el recorte dura {trozo} s en vez de unos 3");
}

#[test]
#[ignore = "graba la pantalla real y la recorta"]
fn removing_a_middle_span_leaves_a_continuous_video() {
    // Es la otra mitad del criterio: los cortes interiores tienen que producir
    // un archivo continuo, no dos.
    let folder = tempfile::tempdir().unwrap();
    let finished = record_for(folder.path(), 9);
    let entero = seconds_of(&finished.path);

    let span = snat_record::Span::new(Duration::from_secs(3), Duration::from_secs(6)).unwrap();
    let cortado = snat_record::trim_remove(&finished.path, span).unwrap();

    assert!(cortado.is_file(), "no se escribió {}", cortado.display());
    assert_eq!(probe(&cortado, "codec_name"), "h264");

    let queda = seconds_of(&cortado);
    assert!(queda < entero, "lo que queda ({queda}) no es más corto que el original ({entero})");
    assert!(queda > 1.0, "no quedó casi nada: {queda} s");
}

#[test]
#[ignore = "graba la pantalla real y la recorta"]
fn removing_from_the_start_is_just_keeping_the_tail() {
    // Sin nada delante que pegar, no hacen falta archivos intermedios.
    let folder = tempfile::tempdir().unwrap();
    let finished = record_for(folder.path(), 6);

    let span = snat_record::Span::new(Duration::ZERO, Duration::from_secs(3)).unwrap();
    let cortado = snat_record::trim_remove(&finished.path, span).unwrap();

    assert!(cortado.is_file());
    assert_eq!(probe(&cortado, "codec_name"), "h264");
}

#[test]
#[ignore = "graba la pantalla real"]
fn the_reported_length_is_the_one_the_file_has() {
    // El contador de la sesión mide reloj de pared y el archivo puede durar
    // menos. Enseñar el reloj sería mentir sobre el archivo, y acotar la línea
    // de tiempo (HU-12) con él daría un extremo que no existe.
    let folder = tempfile::tempdir().unwrap();
    let finished = record_for(folder.path(), 6);

    let real = seconds_of(&finished.path);
    let dicho = finished.duration.as_secs_f64();

    assert!((real - dicho).abs() < 0.5, "dice {dicho} s y el archivo tiene {real} s");
}

// --- Vídeo desde imágenes (HU-14) ---

/// Escribe una imagen sólida del tamaño pedido.
fn solid(folder: &std::path::Path, name: &str, size: (u32, u32)) -> std::path::PathBuf {
    let path = folder.join(name);
    image::RgbaImage::from_pixel(size.0, size.1, image::Rgba([40, 60, 90, 255]))
        .save(&path)
        .unwrap();
    path
}

#[test]
#[ignore = "monta un vídeo con FFmpeg"]
fn every_image_lasts_what_was_asked() {
    // Es el criterio de la historia. Con tres imágenes a dos segundos el vídeo
    // dura seis; si la última no se repitiera, duraría cuatro y pico.
    let folder = tempfile::tempdir().unwrap();
    let imagenes = vec![
        solid(folder.path(), "uno.png", (800, 600)),
        solid(folder.path(), "dos.png", (800, 600)),
        solid(folder.path(), "tres.png", (800, 600)),
    ];

    let salida = folder.path().join("guia.mp4");
    let options =
        snat_record::SlideshowOptions { each: Duration::from_secs(2), ..Default::default() };
    snat_record::build_slideshow(&imagenes, &options, &salida).unwrap();

    assert!(salida.is_file(), "no se escribió {}", salida.display());
    assert_eq!(probe(&salida, "codec_name"), "h264");

    let duracion: f64 = probe(&salida, "duration").parse().unwrap_or(0.0);
    assert!((duracion - 6.0).abs() < 0.6, "el vídeo dura {duracion} s en vez de unos 6");
}

#[test]
#[ignore = "monta un vídeo con FFmpeg"]
fn images_of_different_sizes_share_one_canvas() {
    // El lienzo tiene que caber a la más ancha y a la más alta, con los lados
    // pares.
    let folder = tempfile::tempdir().unwrap();
    let imagenes = vec![
        solid(folder.path(), "ancha.png", (1200, 400)),
        solid(folder.path(), "alta.png", (500, 900)),
    ];

    let salida = folder.path().join("mezcla.mp4");
    let options =
        snat_record::SlideshowOptions { each: Duration::from_secs(1), ..Default::default() };
    snat_record::build_slideshow(&imagenes, &options, &salida).unwrap();

    assert_eq!(probe(&salida, "width"), "1200");
    assert_eq!(probe(&salida, "height"), "900");
}
