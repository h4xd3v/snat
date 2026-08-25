//! Apertura de la cámara y entrega de fotogramas (HU-09).
//!
//! # El fotograma más reciente, no una cola
//!
//! La cámara y la pantalla van a cadencias distintas y no se pueden sincronizar:
//! una entrega cuando el sensor termina, la otra cuando el escritorio cambia.
//! Encolar los fotogramas de la cámara para emparejarlos uno a uno con los del
//! vídeo acabaría con una cola que crece —o que se vacía— y con la cara cada vez
//! más retrasada respecto a lo que se enseña.
//!
//! Aquí se guarda **solo el último**. Cada fotograma del vídeo compone el que
//! haya en ese momento, que es como máximo uno de cámara de antigüedad: por
//! debajo de lo que nadie nota, y sin acumular retraso por larga que sea la
//! grabación. Es el mismo trato que la captura de pantalla le da a los suyos.
//!
//! # Por qué convierte a BGRA aquí
//!
//! `nokhwa` entrega RGBA y el resto de la tubería es BGRA. Cambiar los dos
//! canales una vez por fotograma de cámara —que es pequeño— sale mucho más
//! barato que hacerlo sobre el escritorio entero, y deja [`super::compose`] sin
//! una sola conversión.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use nokhwa::pixel_format::RgbAFormat;
use nokhwa::utils::{
    ApiBackend, CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType,
    Resolution,
};

use super::compose::Frame;
use crate::error::{RecordError, Result};

/// Resolución que se le pide a la cámara.
///
/// La cámara se ve a un quinto de la anchura del vídeo, así que pedir lo máximo
/// que dé el sensor sería decodificar 4K por fotograma para tirar el 96 % al
/// reducirlo. 720p sobra y baja el coste a algo que no se nota.
const WANTED: (u32, u32) = (1280, 720);

/// Cadencia que se le pide.
const WANTED_FPS: u32 = 30;

/// Cuánto se espera al primer fotograma antes de darse por vencido.
///
/// Una cámara con luz automática tarda en dar el primero: enciende, mide y
/// ajusta. Dos segundos es de sobra y no deja al usuario mirando un botón.
const FIRST_FRAME: Duration = Duration::from_secs(2);

/// Cada cuánto se pregunta por un fotograma nuevo cuando no hay ninguno.
const TICK: Duration = Duration::from_millis(5);

/// Una cámara que el sistema conoce.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    /// Índice con el que se abre.
    pub index: u32,
    /// Nombre legible, para enseñarlo en los ajustes.
    pub label: String,
}

/// Las cámaras disponibles ahora mismo.
///
/// Devuelve una lista vacía si no hay ninguna, que es un caso corriente y no un
/// fallo: un sobremesa sin webcam es un sobremesa normal.
#[must_use]
pub fn available() -> Vec<Device> {
    crate::com::ensure_apartment();

    match nokhwa::query(ApiBackend::Auto) {
        Ok(found) => found
            .into_iter()
            .map(|info| Device {
                index: match info.index() {
                    CameraIndex::Index(index) => *index,
                    // Un índice por cadena no lo entrega el backend de Windows;
                    // si apareciera, no se sabría con qué número abrirlo.
                    CameraIndex::String(_) => u32::MAX,
                },
                label: info.human_name(),
            })
            .filter(|device| device.index != u32::MAX)
            .collect(),
        Err(err) => {
            tracing::warn!(%err, "no se pudo consultar las cámaras");
            Vec::new()
        }
    }
}

/// Una cámara abierta, entregando fotogramas a una hebra propia.
pub struct Camera {
    latest: Arc<Mutex<Option<Frame>>>,
    running: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    label: String,
}

impl Camera {
    /// Abre la cámara indicada y espera a su primer fotograma.
    ///
    /// Espera a propósito: las dimensiones del primer fotograma son lo que fija
    /// dónde cae el recuadro, y arrancar la grabación sin saberlo daría los
    /// primeros segundos sin cámara y un salto al aparecer.
    ///
    /// # Errors
    ///
    /// Devuelve [`RecordError::NoCamera`] si no está o no se puede abrir —lo
    /// habitual, que la tenga cogida una videollamada— y [`RecordError::Camera`]
    /// si se abre pero no entrega nada.
    pub fn start(index: u32) -> Result<Self> {
        crate::com::ensure_apartment();

        let latest = Arc::new(Mutex::new(None));
        let running = Arc::new(AtomicBool::new(true));

        // La cámara se abre **dentro** de la hebra. Los objetos de Media
        // Foundation que hay debajo no cruzan hebras, y aunque cruzaran, la
        // lección del audio (ver [`crate::com`]) es que conviene que todo lo que
        // habla con el sistema viva en una sola.
        //
        // Para no perder el aviso temprano —quien pide grabar tiene que saber
        // ahora si la cámara está cogida por una videollamada—, la hebra manda
        // de vuelta si se pudo abrir antes de ponerse a entregar.
        let (tell, listen) = std::sync::mpsc::channel::<Result<String>>();
        let slot = Arc::clone(&latest);
        let flag = Arc::clone(&running);

        let worker = std::thread::Builder::new()
            .name("snat-camara".to_owned())
            .spawn(move || {
                let ready = open(index).and_then(|mut camera| {
                    camera.open_stream().map_err(|err| RecordError::Camera {
                        reason: format!("no se pudo abrir el flujo: {err}"),
                    })?;
                    Ok(camera)
                });

                let mut camera = match ready {
                    Ok(camera) => {
                        let _ = tell.send(Ok(camera.info().human_name()));
                        camera
                    }
                    Err(err) => {
                        let _ = tell.send(Err(err));
                        return;
                    }
                };

                while flag.load(Ordering::Acquire) {
                    match camera.frame().and_then(|buffer| {
                        let size = buffer.resolution();
                        buffer.decode_image::<RgbAFormat>().map(|image| (size, image))
                    }) {
                        Ok((size, image)) => {
                            let frame = Frame {
                                width: size.width(),
                                height: size.height(),
                                pixels: to_bgra(image.into_raw()),
                            };
                            *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(frame);
                        }
                        Err(err) => {
                            // Un fotograma perdido no es el fin: la cámara puede
                            // reajustar la exposición y saltarse uno. Se sigue
                            // componiendo el anterior.
                            tracing::debug!(%err, "fotograma de cámara descartado");
                            std::thread::sleep(TICK);
                        }
                    }
                }

                if let Err(err) = camera.stop_stream() {
                    tracing::debug!(%err, "la cámara no cerró limpiamente");
                }
            })
            .map_err(|err| RecordError::Camera { reason: err.to_string() })?;

        let label = listen.recv().map_err(|_| RecordError::NoCamera {
            reason: "la cámara no llegó a arrancar".to_owned(),
        })??;

        let opened = Self { latest, running, worker: Some(worker), label };
        opened.wait_for_first_frame()?;

        tracing::info!(camara = opened.label, "cámara en marcha");
        Ok(opened)
    }

    /// El fotograma más reciente, si ya ha llegado alguno.
    #[must_use]
    pub fn latest(&self) -> Option<Frame> {
        self.latest.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Nombre de la cámara abierta.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Cierra la cámara.
    pub fn stop(mut self) {
        self.shut_down();
    }

    fn wait_for_first_frame(&self) -> Result<()> {
        let deadline = std::time::Instant::now() + FIRST_FRAME;

        while std::time::Instant::now() < deadline {
            if self.latest().is_some_and(|frame| frame.is_sound()) {
                return Ok(());
            }
            std::thread::sleep(TICK);
        }

        Err(RecordError::Camera {
            reason: format!("«{}» no entregó ningún fotograma", self.label)
        })
    }

    fn shut_down(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            tracing::debug!("la hebra de la cámara se interrumpió");
        }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        // Una cámara abandonada sin cerrar dejaría la luz encendida y el
        // dispositivo cogido para el resto de programas.
        self.shut_down();
    }
}

/// Abre la cámara pidiéndole el formato que interesa.
fn open(index: u32) -> Result<nokhwa::Camera> {
    let wanted = CameraFormat::new(
        Resolution::new(WANTED.0, WANTED.1),
        // MJPEG es lo que dan casi todas las webcam a 720p30; sin él muchas
        // bajan a 15 fps en formato sin comprimir.
        FrameFormat::MJPEG,
        WANTED_FPS,
    );

    let attempts = [
        RequestedFormatType::Closest(wanted),
        // Si no hay nada parecido —una cámara industrial, una virtual—, vale
        // cualquier cosa antes que no grabar.
        RequestedFormatType::AbsoluteHighestFrameRate,
    ];

    let mut last = None;
    for requested in attempts {
        match nokhwa::Camera::new(
            CameraIndex::Index(index),
            RequestedFormat::new::<RgbAFormat>(requested),
        ) {
            Ok(camera) => return Ok(camera),
            Err(err) => {
                tracing::debug!(%err, ?requested, "la cámara rechazó este formato");
                last = Some(err);
            }
        }
    }

    Err(RecordError::NoCamera {
        reason: last.map_or_else(|| "no se pudo abrir".to_owned(), |err| err.to_string()),
    })
}

/// Cambia RGBA por BGRA en el sitio.
///
/// Es el único punto de la tubería donde se tocan los canales; ver el encabezado
/// del módulo.
fn to_bgra(mut pixels: Vec<u8>) -> Vec<u8> {
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_intercambio_de_canales_solo_toca_el_rojo_y_el_azul() {
        // Confundirlos deja las caras azules, que es de los fallos que se ven
        // enseguida pero se explican tarde.
        let rgba = vec![10, 20, 30, 40];

        assert_eq!(to_bgra(rgba), vec![30, 20, 10, 40]);
    }

    #[test]
    fn intercambiar_dos_veces_devuelve_el_original() {
        let original = vec![1, 2, 3, 4, 5, 6, 7, 8];

        assert_eq!(to_bgra(to_bgra(original.clone())), original);
    }

    #[test]
    fn un_buffer_incompleto_no_revienta() {
        // El decodificador no debería entregarlo, pero si lo hiciera, más vale
        // un píxel sin convertir que un pánico en mitad de una grabación.
        let cojo = vec![1, 2, 3, 4, 5, 6];

        assert_eq!(to_bgra(cojo), vec![3, 2, 1, 4, 5, 6]);
    }

    #[test]
    fn consultar_las_camaras_nunca_falla() {
        // Un equipo sin cámara es un equipo normal: la lista sale vacía y no hay
        // error que enseñar.
        let _ = available();
    }

    #[test]
    fn abrir_una_camara_que_no_existe_se_explica() {
        // Y sin colgarse: la espera del primer fotograma tiene tope.
        let Err(fallo) = Camera::start(u32::MAX - 1) else {
            panic!("no hay tantas cámaras como para que esta exista");
        };

        assert!(
            matches!(fallo, RecordError::NoCamera { .. } | RecordError::Camera { .. }),
            "salió {fallo:?}"
        );
    }
}
