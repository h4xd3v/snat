//! El grabador: une los fotogramas en vivo con el codificador (HU-08).
//!
//! # Las tres hebras y por qué son tres
//!
//! 1. **Captura.** La lleva `windows-capture`: mantiene abierta la sesión de
//!    Windows Graphics Capture y llama a un manejador cada vez que el escritorio
//!    cambia. No entrega fotogramas a cadencia fija —si nada se mueve, no
//!    manda nada— y no se le puede pedir que espere.
//! 2. **Escritura.** Es de Snat. Cada `1/fps` toma el último fotograma que haya
//!    y lo empuja a FFmpeg, repitiendo el anterior si no llegó ninguno nuevo.
//!    Eso convierte un flujo irregular en uno de cadencia constante, que es lo
//!    único que un MP4 sabe reproducir a la velocidad correcta.
//! 3. **FFmpeg.** Proceso aparte, comiendo por su entrada estándar.
//!
//! Sin la hebra intermedia, un escritorio quieto durante diez segundos daría un
//! vídeo en el que esos diez segundos no existen y todo va acelerado.
//!
//! # Qué pasa al pausar
//!
//! La escritura se detiene y la captura sigue. El tramo en pausa no llega a
//! FFmpeg, así que **no aparece en el vídeo**: reanudar continúa justo donde se
//! dejó. Es lo que se espera de una pausa, y por eso el cronómetro que ve el
//! usuario descuenta ese tiempo (ver [`crate::session::Clock`]).

use std::io::Write as _;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows_capture::capture::{CaptureControl, Context, GraphicsCaptureApiHandler};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::InternalCaptureControl;
use windows_capture::monitor::Monitor;
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};

use crate::encoder::{StreamSpec, encode_args, frame_bytes};
use crate::error::{RecordError, Result};
use crate::session::{Clock, State, frames_due};
use snat_core::RecordingSettings;

/// Cuánto se espera al primer fotograma antes de darse por vencido.
///
/// Un escritorio quieto puede tardar en producir el primero, pero varios
/// segundos ya significan que la sesión de captura no arrancó.
const FIRST_FRAME_TIMEOUT: Duration = Duration::from_secs(5);

/// Cada cuánto despierta la hebra de escritura.
///
/// Más corto que cualquier cadencia admitida, para que el bucle pueda acertar
/// el instante de cada fotograma en vez de arrastrar retraso.
/// Segundos de retraso que se toleran antes de rendirse y descartar.
const BACKLOG_LIMIT: u64 = 2;

const WRITER_TICK: Duration = Duration::from_millis(4);

/// Lo que comparten la hebra de captura y la de escritura.
struct Shared {
    /// Último fotograma recibido, en BGRA sin relleno entre filas.
    latest: Mutex<Vec<u8>>,
    /// Dimensiones del fotograma, fijadas por el primero que llega.
    size: Mutex<Option<(u32, u32)>>,
    /// `false` mientras la grabación está pausada.
    writing: AtomicBool,
    /// Pasa a `true` cuando hay que terminar.
    finished: AtomicBool,
}

impl Shared {
    fn new() -> Self {
        Self {
            latest: Mutex::new(Vec::new()),
            size: Mutex::new(None),
            writing: AtomicBool::new(true),
            finished: AtomicBool::new(false),
        }
    }

    /// Copia del último fotograma, o `None` si todavía no llegó ninguno.
    fn snapshot(&self) -> Option<Vec<u8>> {
        let latest = self.latest.lock().unwrap_or_else(PoisonError::into_inner);
        if latest.is_empty() { None } else { Some(latest.clone()) }
    }

    fn dimensions(&self) -> Option<(u32, u32)> {
        *self.size.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Manejador que `windows-capture` invoca en su propia hebra.
struct FrameSink {
    shared: Arc<Shared>,
}

impl GraphicsCaptureApiHandler for FrameSink {
    type Flags = Arc<Shared>;
    type Error = std::convert::Infallible;

    fn new(context: Context<Self::Flags>) -> std::result::Result<Self, Self::Error> {
        Ok(Self { shared: context.flags })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        capture_control: InternalCaptureControl,
    ) -> std::result::Result<(), Self::Error> {
        if self.shared.finished.load(Ordering::Acquire) {
            capture_control.stop();
            return Ok(());
        }

        let (width, height) = (frame.width(), frame.height());

        let Ok(buffer) = frame.buffer() else {
            // Un fotograma ilegible no es motivo para tumbar la grabación: se
            // salta y el escritor repetirá el anterior.
            tracing::debug!("fotograma descartado: no se pudo leer su búfer");
            return Ok(());
        };

        // `as_nopadding_buffer` quita el relleno que Direct3D deja al final de
        // cada fila; FFmpeg espera las filas pegadas.
        let mut scratch = Vec::new();
        let pixels = buffer.as_nopadding_buffer(&mut scratch);

        {
            let mut latest = self.shared.latest.lock().unwrap_or_else(PoisonError::into_inner);
            latest.clear();
            latest.extend_from_slice(pixels);
        }

        let mut size = self.shared.size.lock().unwrap_or_else(PoisonError::into_inner);
        if size.is_none() {
            *size = Some((width, height));
        }

        Ok(())
    }

    fn on_closed(&mut self) -> std::result::Result<(), Self::Error> {
        self.shared.finished.store(true, Ordering::Release);
        Ok(())
    }
}

/// Una grabación en curso.
pub struct Recording {
    shared: Arc<Shared>,
    clock: Clock,
    state: State,
    spec: StreamSpec,
    output: std::path::PathBuf,
    writer: Option<JoinHandle<Result<()>>>,
    encoder: Arc<Mutex<Option<Child>>>,
    capture: Option<Box<dyn FnOnce() + Send>>,
    audio: Option<crate::audio::Recording>,
}

/// Lo que queda de una grabación terminada.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finished {
    /// Archivo escrito.
    pub path: std::path::PathBuf,
    /// Duración **del archivo**, medida sobre el vídeo escrito.
    ///
    /// No es lo mismo que lo que duró la sesión: si el codificador no siguió el
    /// ritmo de la pantalla, los fotogramas que no llegaron no se escribieron y
    /// el archivo dura menos. Se enseña esta porque es la que describe lo que
    /// hay en el disco, y es la que acota la línea de tiempo (HU-12).
    ///
    /// Se serializa en segundos: la interfaz la formatea a su manera y un
    /// objeto con segundos y nanosegundos no le sirve de nada.
    #[serde(serialize_with = "as_seconds")]
    pub duration: Duration,
    /// Tamaño del archivo en bytes.
    pub bytes: u64,
    /// Dimensiones del vídeo.
    pub size: (u32, u32),
}

/// Serializa una duración como segundos con decimales.
fn as_seconds<S: serde::Serializer>(
    duration: &Duration,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    serializer.serialize_f64(duration.as_secs_f64())
}

impl Recording {
    /// Arranca una grabación del monitor indicado (HU-08).
    ///
    /// Bloquea hasta que llega el primer fotograma, que es lo que fija las
    /// dimensiones del vídeo. Con `monitor_index` a `None` graba el primario.
    ///
    /// # Errors
    ///
    /// Devuelve [`RecordError::NoFfmpeg`] si no hay codificador,
    /// [`RecordError::Capture`] si la sesión de captura no arranca y
    /// [`RecordError::Spawn`] si FFmpeg no se puede lanzar.
    pub fn start(settings: &RecordingSettings, monitor_index: Option<usize>) -> Result<Self> {
        Self::start_with(settings, monitor_index, None)
    }

    /// Igual que [`Recording::start`] pero con una fuente de superposición dada.
    ///
    /// Existe para poder ejercitar la composición sin una webcam; ver
    /// [`crate::camera::Feed`]. Con `feed` a `None` se abre la cámara que digan
    /// los ajustes, que es lo que hace [`Recording::start`].
    ///
    /// # Errors
    ///
    /// Los mismos que [`Recording::start`].
    pub fn start_with(
        settings: &RecordingSettings,
        monitor_index: Option<usize>,
        feed: Option<Box<dyn crate::camera::Feed>>,
    ) -> Result<Self> {
        settings.validate()?;

        let binary = crate::ffmpeg::resolve()?;
        // Que dos grabaciones en el mismo segundo no se pisen (incidencia 0009).
        let output = snat_core::paths::unique_path(&settings.resolve_path(chrono::Local::now()));
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent).map_err(|err| RecordError::io(parent, err))?;
        }

        let monitor = match monitor_index {
            Some(index) => Monitor::from_index(index),
            None => Monitor::primary(),
        }
        .map_err(RecordError::capture)?;

        // El audio arranca **antes** que la espera del primer fotograma: abrir un
        // micrófono tarda cerca de un segundo y esperar a tenerlo listo para
        // empezar a capturar pantalla dejaría al usuario mirando un botón. Cada
        // fuente ancla su propio reloj al momento en que se le pide, así que
        // adelantarla no la desincroniza. Ver [`crate::audio::capture`].
        let sources = crate::audio::Sources {
            microphone: settings.microphone,
            system: settings.system_audio,
        };
        let audio = crate::audio::Recording::start(sources, &output);

        // La cámara, como el audio, no interrumpe la grabación si falla: que la
        // tenga cogida una videollamada es lo más corriente del mundo, y lo que
        // el usuario pidió sigue siendo grabar la pantalla.
        // Si ya viene una fuente dada, no se abre ninguna cámara: no tendría a
        // dónde ir y encendería la luz de la webcam por nada.
        let camera = (settings.camera && feed.is_none()).then(|| {
            crate::camera::Camera::start(settings.camera_index)
                .inspect_err(|err| tracing::warn!(%err, "se graba sin cámara"))
                .ok()
        });
        let camera = camera.flatten();

        let shared = Arc::new(Shared::new());
        let control = start_capture(monitor, settings, &shared)?;

        let (width, height) = wait_for_first_frame(&shared).inspect_err(|_| {
            shared.finished.store(true, Ordering::Release);
        })?;

        let spec = StreamSpec { width, height, fps: settings.fps, crf: settings.quality.crf() };

        let child = Command::new(&binary)
            .args(encode_args(&spec, &output))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|source| RecordError::Spawn { path: binary.clone(), source })?;

        let encoder = Arc::new(Mutex::new(Some(child)));
        let mut clock = Clock::new();
        clock.resume(Instant::now());

        // El nombre, antes de entregarla al escritor.
        let camara = camera.as_ref().map(|camera| camera.label().to_owned());
        let feed =
            feed.or_else(|| camera.map(|camera| Box::new(camera) as Box<dyn crate::camera::Feed>));

        let writer = spawn_writer(
            Arc::clone(&shared),
            Arc::clone(&encoder),
            spec,
            feed.map(|feed| (feed, settings.camera_overlay)),
        );

        tracing::info!(
            path = %output.display(),
            width, height, fps = spec.fps,
            pistas_de_audio = audio.started(),
            camara,
            "grabación iniciada"
        );

        Ok(Self {
            shared,
            clock,
            state: State::Recording,
            spec,
            output,
            writer: Some(writer),
            encoder,
            audio: Some(audio),
            capture: Some(Box::new(move || {
                if let Err(err) = control.stop() {
                    tracing::debug!(?err, "la sesión de captura no cerró limpiamente");
                }
            })),
        })
    }

    /// En qué punto está la grabación.
    #[must_use]
    pub const fn state(&self) -> State {
        self.state
    }

    /// Tiempo grabado hasta ahora, sin contar las pausas.
    #[must_use]
    pub fn elapsed(&self) -> Duration {
        self.clock.elapsed(Instant::now())
    }

    /// Dimensiones del vídeo.
    #[must_use]
    pub const fn size(&self) -> (u32, u32) {
        (self.spec.width, self.spec.height)
    }

    /// Archivo que se está escribiendo.
    #[must_use]
    pub fn path(&self) -> &std::path::Path {
        &self.output
    }

    /// Detiene la escritura sin cerrar el archivo (HU-08).
    ///
    /// # Errors
    ///
    /// Devuelve [`RecordError::WrongState`] si no había nada que pausar.
    pub fn pause(&mut self) -> Result<()> {
        if self.state != State::Recording {
            return Err(RecordError::WrongState { action: "pausar" });
        }

        self.shared.writing.store(false, Ordering::Release);
        self.clock.pause(Instant::now());
        if let Some(audio) = self.audio.as_ref() {
            audio.set_writing(false);
        }
        self.state = State::Paused;

        tracing::info!(elapsed = ?self.elapsed(), "grabación pausada");
        Ok(())
    }

    /// Reanuda una grabación pausada.
    ///
    /// # Errors
    ///
    /// Devuelve [`RecordError::WrongState`] si no estaba pausada.
    pub fn resume(&mut self) -> Result<()> {
        if self.state != State::Paused {
            return Err(RecordError::WrongState { action: "reanudar" });
        }

        self.clock.resume(Instant::now());
        self.shared.writing.store(true, Ordering::Release);
        if let Some(audio) = self.audio.as_ref() {
            audio.set_writing(true);
        }
        self.state = State::Recording;

        tracing::info!("grabación reanudada");
        Ok(())
    }

    /// Cierra la grabación y devuelve el archivo resultante.
    ///
    /// Cerrar la entrada de FFmpeg es lo que le dice que termine: escribe el
    /// índice del MP4 y sale. Por eso hay que esperarlo antes de dar el archivo
    /// por bueno.
    ///
    /// # Errors
    ///
    /// Devuelve [`RecordError::Encoding`] si FFmpeg terminó mal.
    pub fn stop(mut self) -> Result<Finished> {
        self.clock.pause(Instant::now());
        let duration = self.clock.elapsed(Instant::now());

        // Ordenar la parada antes de nada: la hebra de escritura la comprueba en
        // cada vuelta y la de captura en cada fotograma.
        self.shared.finished.store(true, Ordering::Release);

        if let Some(stop_capture) = self.capture.take() {
            stop_capture();
        }

        // Se para a la vez que la captura para que las dos duraciones se cierren
        // en el mismo instante.
        let tracks = self.audio.take().map(crate::audio::Recording::stop).unwrap_or_default();

        if let Some(writer) = self.writer.take()
            && let Err(err) = writer.join().map_err(|_| RecordError::WrongState {
                action: "esperar a la hebra de escritura",
            })?
        {
            tracing::warn!(?err, "la escritura de fotogramas terminó con error");
        }

        let child = self.encoder.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(mut child) = child {
            // Cerrar la tubería es la señal de fin para FFmpeg.
            drop(child.stdin.take());

            let output = child.wait_with_output().map_err(RecordError::BrokenPipe)?;
            if !output.status.success() {
                return Err(RecordError::Encoding {
                    details: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
                });
            }
        }

        // El sonido se une cuando el vídeo ya está cerrado y tiene índice: hasta
        // aquí el archivo no se puede leer entero, y multiplexar necesita
        // leerlo. Si falla, queda la grabación muda, que es mejor que nada.
        if !tracks.is_empty()
            && let Err(err) = crate::audio::finish(&self.output, tracks)
        {
            tracing::warn!(%err, "no se pudo unir el audio; queda el vídeo sin sonido");
        }

        let bytes = std::fs::metadata(&self.output).map(|meta| meta.len()).unwrap_or(0);

        // Lo que dura el archivo, no lo que duró la sesión: si el codificador no
        // siguió el ritmo, hay fotogramas que no se escribieron. Ver
        // [`crate::ffmpeg::duration_of`].
        let written = crate::ffmpeg::duration_of(&self.output).unwrap_or(duration);
        if written.abs_diff(duration) > Duration::from_secs(1) {
            tracing::warn!(
                ?duration,
                ?written,
                "el vídeo dura menos que la sesión: se perdieron fotogramas"
            );
        }

        tracing::info!(path = %self.output.display(), ?written, bytes, "grabación terminada");

        Ok(Finished {
            path: self.output.clone(),
            duration: written,
            bytes,
            size: (self.spec.width, self.spec.height),
        })
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        // Una grabación abandonada sin `stop` dejaría FFmpeg vivo y el archivo
        // sin índice; al menos se corta todo.
        self.shared.finished.store(true, Ordering::Release);

        if let Some(stop_capture) = self.capture.take() {
            stop_capture();
        }

        if let Some(mut child) = self.encoder.lock().unwrap_or_else(PoisonError::into_inner).take()
        {
            drop(child.stdin.take());
            let _ = child.wait();
        }
    }
}

/// Abre la sesión de captura, cediendo en el borde si el sistema no lo admite.
///
/// El borde amarillo que Windows dibuja alrededor de lo que se está capturando
/// no debería salir en el vídeo, pero `SetIsBorderRequired` no existe en todas
/// las versiones: en las que no, pedir que se quite hace fallar la sesión
/// entera. Grabar con borde es peor que grabar sin él, pero infinitamente mejor
/// que no grabar.
fn start_capture(
    monitor: Monitor,
    settings: &RecordingSettings,
    shared: &Arc<Shared>,
) -> Result<CaptureControl<FrameSink, std::convert::Infallible>> {
    let cursor = if settings.include_cursor {
        CursorCaptureSettings::WithCursor
    } else {
        CursorCaptureSettings::WithoutCursor
    };

    let build = |border| {
        Settings::new(
            monitor,
            cursor,
            border,
            SecondaryWindowSettings::Default,
            MinimumUpdateIntervalSettings::Default,
            DirtyRegionSettings::Default,
            // BGRA es lo que FFmpeg recibe sin conversión intermedia.
            ColorFormat::Bgra8,
            Arc::clone(shared),
        )
    };

    match FrameSink::start_free_threaded(build(DrawBorderSettings::WithoutBorder)) {
        Ok(control) => Ok(control),
        Err(err) => {
            tracing::info!(
                %err,
                "este Windows no deja quitar el borde de captura; se graba con él"
            );
            FrameSink::start_free_threaded(build(DrawBorderSettings::Default))
                .map_err(RecordError::capture)
        }
    }
}

/// Espera al primer fotograma, que es lo que fija las dimensiones del vídeo.
fn wait_for_first_frame(shared: &Arc<Shared>) -> Result<(u32, u32)> {
    let deadline = Instant::now() + FIRST_FRAME_TIMEOUT;

    while Instant::now() < deadline {
        if let Some(size) = shared.dimensions() {
            return Ok(size);
        }
        if shared.finished.load(Ordering::Acquire) {
            return Err(RecordError::capture("la sesión de captura se cerró al arrancar"));
        }
        std::thread::sleep(WRITER_TICK);
    }

    Err(RecordError::capture("no llegó ningún fotograma en cinco segundos"))
}

/// Arranca la hebra que empuja fotogramas a FFmpeg a cadencia constante.
fn spawn_writer(
    shared: Arc<Shared>,
    encoder: Arc<Mutex<Option<Child>>>,
    spec: StreamSpec,
    camera: Option<(Box<dyn crate::camera::Feed>, crate::camera::Overlay)>,
) -> JoinHandle<Result<()>> {
    std::thread::spawn(move || {
        let expected = frame_bytes(&spec);
        let mut written: u64 = 0;
        let mut clock = Clock::new();
        clock.resume(Instant::now());

        loop {
            if shared.finished.load(Ordering::Acquire) {
                return Ok(());
            }

            if !shared.writing.load(Ordering::Acquire) {
                // En pausa el reloj de la escritura también se detiene, para que
                // al reanudar no haya que recuperar de golpe los fotogramas del
                // tramo pausado.
                clock.pause(Instant::now());
                std::thread::sleep(WRITER_TICK);
                continue;
            }
            clock.resume(Instant::now());

            let due = frames_due(clock.elapsed(Instant::now()), spec.fps);
            if due <= written {
                std::thread::sleep(WRITER_TICK);
                continue;
            }

            let Some(mut frame) = shared.snapshot() else {
                std::thread::sleep(WRITER_TICK);
                continue;
            };

            // Un fotograma de tamaño distinto al declarado desincronizaría el
            // flujo entero: FFmpeg partiría los siguientes por donde no toca.
            if frame.len() != expected {
                tracing::warn!(
                    got = frame.len(),
                    expected,
                    "fotograma con tamaño inesperado; se descarta"
                );
                written = due;
                continue;
            }

            // La cámara se compone **aquí**, sobre el fotograma que va a salir,
            // y no en la hebra de captura: así se dibuja una vez por fotograma
            // escrito y no una por fotograma de pantalla, que a sesenta hercios
            // serían el doble de dibujados para el mismo vídeo.
            //
            // Se coge el fotograma de cámara más reciente en vez de esperar a
            // uno nuevo; ver [`crate::camera::device`].
            if let Some((camera, overlay)) = camera.as_ref()
                && let Some(face) = camera.latest()
            {
                crate::camera::compose::draw(&mut frame, (spec.width, spec.height), &face, overlay);
            }

            // Escribir los que se deban, repitiendo el último: así una pantalla
            // quieta ocupa su tiempo real en el vídeo.
            //
            // El tope reparte la puesta al día en varias vueltas en vez de soltar
            // un montón de golpe, pero la deuda **se conserva**: antes se ponía
            // `written = due` y lo que no cabía en la vuelta se perdía, con lo
            // que el vídeo salía más corto que la grabación. Medido: cuarenta
            // segundos de reloj daban treinta de vídeo. Con audio (HU-10) eso
            // además desincroniza, porque el sonido sí llega en tiempo real.
            let debt = due - written;
            let pending = debt.min(u64::from(spec.fps));
            for _ in 0..pending {
                let mut guard = encoder.lock().unwrap_or_else(PoisonError::into_inner);
                let Some(child) = guard.as_mut() else { return Ok(()) };
                let Some(stdin) = child.stdin.as_mut() else { return Ok(()) };

                if let Err(err) = stdin.write_all(&frame) {
                    // Que FFmpeg cierre la tubería en mitad de la grabación es
                    // un final, no un fallo que reintentar.
                    tracing::debug!(?err, "FFmpeg cerró la entrada");
                    return Err(RecordError::BrokenPipe(err));
                }
            }
            written += pending;

            // Si el retraso crece más allá de esto, el equipo no da para
            // codificar en tiempo real y arrastrar la deuda solo la haría mayor.
            // Se suelta, y se dice: el vídeo saldrá más corto que la grabación.
            if due - written > BACKLOG_LIMIT * u64::from(spec.fps) {
                tracing::warn!(
                    behind = due - written,
                    "el codificador no sigue el ritmo; se descartan fotogramas"
                );
                written = due;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_shared_slot_has_no_frame() {
        assert!(Shared::new().snapshot().is_none());
    }

    #[test]
    fn a_fresh_shared_slot_has_no_size() {
        assert!(Shared::new().dimensions().is_none());
    }

    #[test]
    fn a_shared_slot_starts_writing() {
        assert!(Shared::new().writing.load(Ordering::Acquire));
    }

    #[test]
    fn a_stored_frame_comes_back() {
        let shared = Shared::new();
        shared.latest.lock().unwrap().extend_from_slice(&[1, 2, 3, 4]);

        assert_eq!(shared.snapshot(), Some(vec![1, 2, 3, 4]));
    }

    #[test]
    fn waiting_for_a_frame_gives_up_when_the_capture_closes() {
        let shared = Arc::new(Shared::new());
        shared.finished.store(true, Ordering::Release);

        assert!(matches!(wait_for_first_frame(&shared), Err(RecordError::Capture { .. })));
    }
}
