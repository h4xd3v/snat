//! Prueba de audio contra los dispositivos de verdad (HU-10).
//!
//! Está marcada como ignorada porque depende del equipo: en una máquina sin
//! micrófono no dice nada útil, y en la de integración continua tampoco. Se
//! lanza a mano con
//! `cargo test -p snat-record --test audio_real -- --ignored --nocapture`.
//!
//! Lo que comprueba es justo lo que no se puede comprobar con asertos sobre
//! datos inventados: que el archivo que sale **dura lo que ha durado la
//! grabación**. De eso depende que el sonido no se separe del vídeo, que es el
//! criterio de aceptación de la historia.

#![expect(clippy::expect_used, reason = "es una prueba")]

use std::time::{Duration, Instant};

use snat_record::audio::capture::{Origin, Track};

/// Segundos que se graban.
///
/// Bastantes como para que un desfase por vuelta se acumule y se vea, y pocos
/// como para no aburrir a quien la lanza.
const SECONDS: u64 = 12;

/// Desfase máximo tolerable entre el audio y el reloj, en segundos.
///
/// Medio segundo sobre doce es un 4 %: por debajo de eso nadie nota que una voz
/// va adelantada respecto a lo que se ve en pantalla.
const TOLERANCE: f64 = 0.5;

fn grabar(origin: Origin) {
    let dir = tempfile::tempdir().expect("carpeta temporal");
    let ruta = dir.path().join(format!("{}.wav", origin.slug()));

    let arranque = Instant::now();
    let track = match Track::start(origin, &ruta) {
        Ok(track) => track,
        Err(err) => {
            // Un equipo sin micrófono es un equipo normal; la prueba no tiene
            // nada que decir ahí.
            println!("{}: no disponible ({err})", origin.slug());
            return;
        }
    };

    std::thread::sleep(Duration::from_secs(SECONDS));
    let salida = track.stop().expect("parar la captura");
    let reloj = arranque.elapsed().as_secs_f64();

    // La frecuencia se lee del propio archivo y no se supone: el micrófono de
    // esta máquina va a 44,1 kHz y el punto de reproducción a 48. Darla por
    // hecha hacía que la prueba acusara de un desfase de un segundo a un audio
    // que estaba en hora.
    let bytes = std::fs::read(&salida).expect("hay archivo");
    let canales = u32::from(u16::from_le_bytes([bytes[22], bytes[23]]));
    let frecuencia = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
    let datos = u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]);
    let duracion = f64::from(datos) / f64::from(canales * 2) / f64::from(frecuencia);

    println!(
        "{}: {duracion:.2} s de audio en {reloj:.2} s de reloj ({frecuencia} Hz, {} canales, {datos} bytes)",
        origin.slug(),
        canales
    );

    assert_eq!(
        datos as usize + 44,
        bytes.len(),
        "la cabecera de {} miente sobre cuántos datos hay",
        origin.slug()
    );

    let desfase = (duracion - reloj).abs();
    assert!(desfase < TOLERANCE, "{} se desfasa {desfase:.2} s", origin.slug());
}

#[test]
#[ignore = "necesita dispositivos de audio reales"]
fn el_microfono_dura_lo_que_la_grabacion() {
    grabar(Origin::Microphone);
}

#[test]
#[ignore = "necesita dispositivos de audio reales"]
fn el_sistema_dura_lo_que_la_grabacion() {
    // Esta es la que de verdad prueba el relleno de silencio: si no suena nada
    // durante la prueba, el modo escucha no entrega un solo paquete y el archivo
    // saldría vacío si no se tapara el hueco.
    grabar(Origin::System);
}
