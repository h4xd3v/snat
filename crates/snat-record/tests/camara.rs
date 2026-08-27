//! La superposición llega hasta el MP4 (HU-09).
//!
//! # Por qué no usa una cámara
//!
//! Porque el equipo donde se escribió esto no tiene ninguna conectada, y aun
//! teniéndola, una prueba que dependa de lo que enfoque una webcam no puede
//! afirmar nada sobre los píxeles del resultado.
//!
//! Lo que sí se puede afirmar —y es lo que de verdad puede romperse— es que el
//! recuadro que se compone **acaba en el archivo, en su esquina y con su color**.
//! Basta una fuente que entregue un color plano. Ver [`snat_record::camera::Feed`].
//!
//! Lo único que queda sin cubrir es la llamada al controlador de la cámara, que
//! sin hardware no hay forma de ejercitar.

#![expect(clippy::unwrap_used, reason = "es una prueba")]

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use snat_record::camera::{Corner, Feed, Frame, Overlay, Shape};
use snat_record::{Recording, RecordingSettings};

/// Color plano de la fuente de prueba: un verde que no sale en un escritorio.
const TINT: [u8; 3] = [0, 255, 0];

/// Resolución de la fuente, con la proporción de una webcam corriente.
const SIZE: (u32, u32) = (1280, 720);

/// Una fuente que siempre entrega el mismo recuadro de color.
struct Plain;

impl Feed for Plain {
    fn latest(&self) -> Option<Frame> {
        // BGRA, que es lo que espera la composición.
        let pixels = (0..SIZE.0 * SIZE.1).flat_map(|_| [TINT[2], TINT[1], TINT[0], 255]).collect();
        Some(Frame { width: SIZE.0, height: SIZE.1, pixels })
    }
}

fn settings(folder: &Path, overlay: Overlay) -> RecordingSettings {
    RecordingSettings {
        fps: 10,
        quality: snat_record::Quality::High,
        include_cursor: false,
        camera: true,
        camera_index: 0,
        camera_overlay: overlay,
        microphone: false,
        system_audio: false,
        directory: folder.to_path_buf(),
        filename_template: "con-camara".to_owned(),
    }
}

/// Graba unos segundos con la fuente de prueba superpuesta.
fn grabar(folder: &Path, overlay: Overlay) -> snat_record::Finished {
    let recording =
        Recording::start_with(&settings(folder, overlay), None, Some(Box::new(Plain))).unwrap();
    std::thread::sleep(Duration::from_secs(4));
    recording.stop().unwrap()
}

/// Saca un fotograma del vídeo como PNG y lo lee.
fn frame_of(video: &Path) -> image::RgbImage {
    let ffmpeg = ffmpeg_sidecar::paths::ffmpeg_path();
    let shot = video.with_extension("png");

    let output = Command::new(ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(video)
        // Del segundo dos: para entonces la composición lleva rato ocurriendo.
        .args(["-ss", "2", "-frames:v", "1"])
        .arg(&shot)
        .output()
        .unwrap();

    assert!(output.status.success(), "ffmpeg falló: {}", String::from_utf8_lossy(&output.stderr));
    image::open(&shot).unwrap().to_rgb8()
}

/// `true` si el píxel se parece al color de la fuente.
///
/// Con margen porque entre medias hay un códec con pérdida: el verde sale del
/// otro lado del yuv420 con unos cuantos puntos de diferencia.
fn is_tint(pixel: &image::Rgb<u8>) -> bool {
    let [r, g, b] = pixel.0;
    g > 180 && r < 90 && b < 90
}

#[test]
#[ignore = "graba la pantalla real"]
fn la_superposicion_sale_en_el_video() {
    let dir = tempfile::tempdir().unwrap();
    let overlay = Overlay { corner: Corner::BottomRight, ..Default::default() };
    let salida = grabar(dir.path(), overlay);
    let frame = frame_of(&salida.path);

    let (ancho, alto) = frame.dimensions();
    // El centro del recuadro, calculado con la misma cuenta que hace el código.
    let lado = ancho * u32::from(overlay.scale) / 100;
    let margen = ancho * u32::from(overlay.margin) / 100;
    let centro_x = ancho - margen - lado / 2;
    let centro_y = alto - margen - (lado * SIZE.1 / SIZE.0) / 2;

    let pixel = frame.get_pixel(centro_x, centro_y);
    println!("{ancho}×{alto}; el centro del recuadro en ({centro_x}, {centro_y}) es {pixel:?}");

    assert!(is_tint(pixel), "la cámara no está en su esquina: {pixel:?}");
    // Y el resto del vídeo sigue siendo el escritorio.
    assert!(!is_tint(frame.get_pixel(ancho / 2, alto / 2)), "la superposición tapó el centro");
}

#[test]
#[ignore = "graba la pantalla real"]
fn la_esquina_elegida_es_la_que_se_usa() {
    // Es la mitad del criterio de la historia: se puede mover antes de empezar.
    let dir = tempfile::tempdir().unwrap();
    let overlay = Overlay { corner: Corner::TopLeft, ..Default::default() };
    let salida = grabar(dir.path(), overlay);
    let frame = frame_of(&salida.path);

    let (ancho, alto) = frame.dimensions();
    let lado = ancho * u32::from(overlay.scale) / 100;
    let margen = ancho * u32::from(overlay.margin) / 100;

    let arriba = frame.get_pixel(margen + lado / 2, margen + (lado * SIZE.1 / SIZE.0) / 2);
    let abajo = frame.get_pixel(ancho - margen - lado / 2, alto - margen - lado / 4);

    println!("arriba a la izquierda {arriba:?} · abajo a la derecha {abajo:?}");
    assert!(is_tint(arriba), "no está donde se pidió: {arriba:?}");
    assert!(!is_tint(abajo), "sigue estando en la otra esquina: {abajo:?}");
}

#[test]
#[ignore = "graba la pantalla real"]
fn el_tamano_elegido_es_el_que_ocupa() {
    // La otra mitad del criterio: se puede cambiar de tamaño antes de empezar.
    let dir = tempfile::tempdir().unwrap();
    let grande = Overlay { corner: Corner::TopLeft, scale: 40, ..Default::default() };
    let salida = grabar(dir.path(), grande);
    let frame = frame_of(&salida.path);

    let (ancho, _) = frame.dimensions();
    let margen = ancho * u32::from(grande.margin) / 100;
    // Se recorre la fila del centro del recuadro contando cuánto mide.
    let fila = margen + (ancho * u32::from(grande.scale) / 100) * SIZE.1 / SIZE.0 / 2;
    let ancho_real = (0..ancho).filter(|x| is_tint(frame.get_pixel(*x, fila))).count() as u32;
    let esperado = ancho * u32::from(grande.scale) / 100;

    println!("el recuadro mide {ancho_real} px de ancho; se pidió {esperado}");
    assert!(
        ancho_real.abs_diff(esperado) < esperado / 10,
        "mide {ancho_real} y se pidió {esperado}"
    );
}

#[test]
#[ignore = "graba la pantalla real"]
fn el_circulo_no_llena_su_cuadrado() {
    let dir = tempfile::tempdir().unwrap();
    let overlay =
        Overlay { corner: Corner::TopLeft, shape: Shape::Circle, scale: 30, ..Default::default() };
    let salida = grabar(dir.path(), overlay);
    let frame = frame_of(&salida.path);

    let (ancho, _) = frame.dimensions();
    let lado = ancho * u32::from(overlay.scale) / 100;
    let margen = ancho * u32::from(overlay.margin) / 100;

    let centro = frame.get_pixel(margen + lado / 2, margen + lado / 2);
    // Una esquina del cuadrado que lo envuelve, bien dentro del margen.
    let esquina = frame.get_pixel(margen + 2, margen + 2);

    println!("centro {centro:?} · esquina {esquina:?}");
    assert!(is_tint(centro), "el círculo no se pintó: {centro:?}");
    assert!(!is_tint(esquina), "el círculo llenó su cuadrado: {esquina:?}");
}

#[test]
#[ignore = "graba la pantalla real"]
fn sin_camara_el_video_es_solo_la_pantalla() {
    // Lo de siempre tiene que seguir funcionando: sin marcar nada, ni se abre un
    // dispositivo ni se compone.
    let dir = tempfile::tempdir().unwrap();
    let mut ajustes = settings(dir.path(), Overlay::default());
    ajustes.camera = false;

    let recording = Recording::start_with(&ajustes, None, None).unwrap();
    std::thread::sleep(Duration::from_secs(3));
    let salida = recording.stop().unwrap();
    let frame = frame_of(&salida.path);

    // Se mira **donde iría el recuadro**, no la pantalla entera.
    //
    // Antes contaba píxeles del color de la fuente en todo el fotograma y exigía
    // cero. Eso no comprueba que no se haya compuesto la cámara: comprueba que
    // no haya nada verde en el escritorio, que es una condición sobre lo que el
    // usuario tenga abierto. Falló con cuatro píxeles porque había verde en
    // pantalla —una terminal, la propia interfaz de Snat—, y ese fallo no
    // hablaba del código.
    //
    // Acotado a la esquina donde se dibujaría, y con la misma cuenta que usa
    // [`la_superposicion_sale_en_el_video`], la comprobación dice lo que se
    // quería decir. El umbral no es cero sino una fracción: si el recuadro
    // estuviera ahí llenaría casi todo, y unos pocos píxeles sueltos del
    // escritorio no deben confundirse con eso.
    //
    // Los dos extremos, medidos —el segundo pasándole la fuente de prueba a
    // propósito para ver fallar la comprobación:
    //
    //     sin componer:  18 / 16416 = 0.001
    //     compuesta:  15886 / 16416 = 0.968
    //
    // Tres órdenes de magnitud entre uno y otro; 0.10 queda holgado en medio.
    let (ancho, alto) = frame.dimensions();
    let defecto = Overlay::default();
    let lado = ancho * u32::from(defecto.scale) / 100;
    let margen = ancho * u32::from(defecto.margin) / 100;
    let alto_caja = lado * SIZE.1 / SIZE.0;

    let desde_x = ancho.saturating_sub(margen + lado);
    let desde_y = alto.saturating_sub(margen + alto_caja);

    let mut mirados = 0_usize;
    let mut verdes = 0_usize;
    for x in (desde_x..ancho.saturating_sub(margen)).step_by(3) {
        for y in (desde_y..alto.saturating_sub(margen)).step_by(3) {
            mirados += 1;
            if is_tint(frame.get_pixel(x, y)) {
                verdes += 1;
            }
        }
    }

    assert!(mirados > 0, "el recuadro calculado quedó fuera del fotograma");
    let proporcion = verdes as f64 / mirados as f64;
    println!("{verdes}/{mirados} píxeles del color de la fuente en la esquina ({proporcion:.3})");

    assert!(
        proporcion < 0.10,
        "la cámara se compuso sin haberla pedido: {verdes} de {mirados} píxeles \
         del recuadro son del color de la fuente"
    );
}
