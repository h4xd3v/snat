//! Captura de audio del sistema operativo, a través de WASAPI.
//!
//! # Por qué WASAPI y no FFmpeg
//!
//! FFmpeg sabe grabar audio en Windows por DirectShow, y para el micrófono
//! bastaría. Pero **el audio del sistema no es un dispositivo**: no existe si el
//! fabricante no dejó activado un «Stereo Mix», y en esta máquina —como en la
//! mayoría de portátiles modernos— no está. Comprobado enumerando los
//! dispositivos: solo aparece el micrófono.
//!
//! Lo que sí existe siempre es el *modo escucha* de WASAPI: abrir el punto de
//! **reproducción** como si fuera de captura y recibir lo que se está enviando a
//! los altavoces. No necesita hardware, ni un cable virtual, ni permisos
//! especiales. Es la única forma de cumplir la historia en un equipo normal.
//!
//! Y una vez aquí, el micrófono sale gratis: es la misma secuencia sobre el
//! punto de captura, sin la bandera de escucha. Una ruta de código y no dos.
//!
//! # El hueco del silencio
//!
//! Un punto de reproducción en modo escucha **no entrega nada** mientras no
//! suena nada; no manda ceros, manda cero paquetes. Si el archivo se limita a
//! concatenar lo que llega, treinta segundos de grabación con diez de música dan
//! diez segundos de audio, y al juntarlo con el vídeo todo suena adelantado.
//!
//! Por eso el bucle no escribe «lo que llega» sino «lo que toca»: mide el tiempo
//! transcurrido, calcula cuántos instantes debería haber a estas alturas y
//! rellena con silencio los que falten. Ver [`Session::run`].

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX,
    WAVEFORMATEXTENSIBLE, eCapture, eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};

use super::wav::{Format, Source as SampleSource, Writer};
use crate::error::{RecordError, Result};
use crate::session::Clock;

/// De dónde sale el audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// El micrófono predeterminado del sistema.
    Microphone,
    /// Lo que suena por los altavoces, en modo escucha.
    System,
}

impl Origin {
    /// Nombre corto para los registros y para el archivo intermedio.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Microphone => "microfono",
            Self::System => "sistema",
        }
    }
}

/// Cuánto audio cabe en el búfer del dispositivo, en unidades de 100 ns.
///
/// Doscientos milisegundos: suficiente para que un pico de carga no tire
/// muestras y poco para que parar la grabación no arrastre una cola audible.
const BUFFER_100NS: i64 = 2_000_000;

/// Cada cuánto se mira si hay audio nuevo.
///
/// Bastante más corto que el búfer, para no llegar tarde a vaciarlo.
const TICK: Duration = Duration::from_millis(20);

/// Desfase que se tolera antes de rellenar con silencio.
///
/// El audio llega a ráfagas, así que ir un poco por detrás del reloj es lo
/// normal y corregirlo cada vuelta metería chasquidos en mitad de una frase.
/// Solo se rellena cuando el hueco ya no se explica por el ritmo de entrega.
const SLACK: Duration = Duration::from_millis(120);

/// Una fuente de audio grabándose a su propio archivo.
pub struct Track {
    origin: Origin,
    path: PathBuf,
    running: Arc<AtomicBool>,
    writing: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<()>>>,
}

impl Track {
    /// Arranca la captura de una fuente hacia un WAV.
    ///
    /// La hebra queda escribiendo hasta que se llame a [`Track::stop`].
    ///
    /// # Errors
    ///
    /// Devuelve [`RecordError::NoAudioDevice`] si no hay un dispositivo
    /// predeterminado para esa fuente —un equipo sin micrófono, por ejemplo— y
    /// [`RecordError::AudioDevice`] si el sistema lo rechaza por otro motivo.
    pub fn start(origin: Origin, path: &Path) -> Result<Self> {
        let running = Arc::new(AtomicBool::new(true));
        let writing = Arc::new(AtomicBool::new(true));

        // El reloj del audio arranca **aquí**, no cuando el dispositivo empieza
        // a entregar. Abrir un micrófono tarda: medido en esta máquina, cerca de
        // un segundo entre pedirlo y recibir la primera muestra. Si el reloj
        // arrancara después, al archivo le faltaría ese trozo por delante y todo
        // el sonido se oiría adelantado respecto a la imagen.
        //
        // Con el reloj puesto antes, ese hueco se rellena solo: la primera
        // vuelta ve que va un segundo por detrás y lo tapa con silencio.
        let began = Instant::now();

        // Todo lo que toca COM ocurre **dentro de la hebra**: abrir, capturar y
        // cerrar. El modelo de hilos de COM se inicializa por hebra, así que
        // abrir aquí y cerrar allí dejaba el apartamento de quien llamó cerrado
        // a medias; costó una violación de acceso descubrirlo.
        //
        // Para no perder el aviso temprano —quien pide grabar tiene que saber
        // ahora si no hay micrófono, no al cerrar con un archivo vacío—, la
        // hebra manda de vuelta si el dispositivo abrió antes de ponerse a
        // grabar.
        let (tell, listen) = std::sync::mpsc::channel::<Result<()>>();
        let flags = (Arc::clone(&running), Arc::clone(&writing));
        let target = path.to_path_buf();

        let worker = std::thread::Builder::new()
            .name(format!("snat-audio-{}", origin.slug()))
            .spawn(move || {
                crate::com::ensure_apartment();

                let ready = Session::open(origin).and_then(|session| {
                    let writer = Writer::create(&target, session.format)?;
                    Ok((session, writer))
                });

                let (session, writer) = match ready {
                    Ok(pair) => {
                        let _ = tell.send(Ok(()));
                        pair
                    }
                    Err(err) => {
                        let _ = tell.send(Err(err));
                        return Ok(());
                    }
                };

                session.run(writer, &flags.0, &flags.1, began)
            })
            .map_err(RecordError::Audio)?;

        // Se espera al veredicto del dispositivo, no a la primera muestra.
        listen.recv().map_err(|_| RecordError::AudioDevice {
            origin: origin.slug(),
            reason: "la captura de audio no llegó a arrancar".to_owned(),
        })??;

        tracing::info!(fuente = origin.slug(), ruta = %path.display(), "audio en marcha");
        Ok(Self { origin, path: path.to_path_buf(), running, writing, worker: Some(worker) })
    }

    /// Pausa o reanuda la escritura, siguiendo a la del vídeo.
    ///
    /// En pausa el reloj del audio también se detiene y lo que llegue se tira.
    /// Si siguiera grabando, al reanudar el sonido duraría más que la imagen y
    /// todo lo dicho después de la pausa se oiría antes de lo que se ve.
    pub fn set_writing(&self, writing: bool) {
        self.writing.store(writing, Ordering::Release);
    }

    /// Detiene la captura y cierra el archivo.
    ///
    /// # Errors
    ///
    /// Si la hebra terminó con un fallo de escritura o de dispositivo.
    pub fn stop(mut self) -> Result<PathBuf> {
        self.running.store(false, Ordering::Release);

        if let Some(worker) = self.worker.take() {
            // Que la hebra haya entrado en pánico no debe llevarse por delante
            // el vídeo, que es lo que de verdad se estaba grabando.
            match worker.join() {
                Ok(result) => result?,
                Err(_) => {
                    return Err(RecordError::AudioDevice {
                        origin: self.origin.slug(),
                        reason: "la captura de audio se interrumpió".to_owned(),
                    });
                }
            }
        }

        Ok(self.path.clone())
    }
}

impl Drop for Track {
    fn drop(&mut self) {
        // Si nadie llamó a `stop` —porque la grabación se cayó por otro lado—,
        // al menos que la hebra no quede girando contra un archivo huérfano.
        self.running.store(false, Ordering::Release);
    }
}

/// Un cliente de audio ya abierto y listo para entregar muestras.
struct Session {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    format: Format,
    origin: Origin,
}

impl Session {
    /// Abre el dispositivo predeterminado de la fuente indicada.
    fn open(origin: Origin) -> Result<Self> {
        // SAFETY: toda la secuencia es la documentada para WASAPI en modo
        // compartido; cada puntero que sale de una llamada se comprueba por su
        // `HRESULT` antes de usarlo, y el formato de mezcla se libera con el
        // mismo asignador que lo entregó.
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|err| {
                    Self::fault(origin, "no se pudo abrir el sistema de audio", &err)
                })?;

            // El modo escucha se pide sobre el punto de **reproducción**: es lo
            // que hace que lo que sale por los altavoces vuelva como entrada.
            let flow = match origin {
                Origin::Microphone => eCapture,
                Origin::System => eRender,
            };

            let device = enumerator
                .GetDefaultAudioEndpoint(flow, eConsole)
                .map_err(|_| RecordError::NoAudioDevice { origin: origin.slug() })?;

            let client: IAudioClient = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|err| Self::fault(origin, "no se pudo activar el dispositivo", &err))?;

            let mix = client
                .GetMixFormat()
                .map_err(|err| Self::fault(origin, "no se pudo leer el formato", &err))?;
            let read = read_format(mix);

            let flags = match origin {
                Origin::Microphone => 0,
                Origin::System => AUDCLNT_STREAMFLAGS_LOOPBACK,
            };

            // Se inicializa con el formato **tal cual lo dio Windows**: en modo
            // compartido el mezclador no negocia, y pasarle una versión propia
            // ya convertida a dieciséis bits lo rechazaría. La conversión es
            // cosa nuestra, al escribir.
            let started = client
                .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, BUFFER_100NS, 0, mix, None)
                .map_err(|err| Self::fault(origin, "no se pudo preparar la captura", &err));

            // Lo asignó COM y ya no hace falta, pase lo que pase con el paso
            // anterior.
            CoTaskMemFree(Some(mix.cast()));
            started?;

            let format = read.ok_or_else(|| RecordError::AudioDevice {
                origin: origin.slug(),
                reason: "el dispositivo entrega un formato que Snat no sabe leer".to_owned(),
            })?;

            let capture: IAudioCaptureClient = client
                .GetService()
                .map_err(|err| Self::fault(origin, "no se pudo obtener el flujo", &err))?;

            tracing::debug!(
                fuente = origin.slug(),
                canales = format.channels,
                frecuencia = format.sample_rate,
                "dispositivo de audio abierto"
            );

            Ok(Self { client, capture, format, origin })
        }
    }

    /// Bucle de captura: vacía el dispositivo y tapa los huecos con silencio.
    ///
    /// `began` es el instante en que se pidió grabar; ver [`Track::start`].
    fn run(
        self,
        mut writer: Writer,
        running: &AtomicBool,
        writing: &AtomicBool,
        began: Instant,
    ) -> Result<()> {
        // SAFETY: el cliente se arrancó y se para en esta misma hebra, y los
        // punteros que devuelve `GetBuffer` solo se leen entre esa llamada y su
        // `ReleaseBuffer`, que es el contrato de la interfaz.
        unsafe {
            self.client
                .Start()
                .map_err(|err| Self::fault(self.origin, "no se pudo arrancar la captura", &err))?;

            tracing::debug!(
                fuente = self.origin.slug(),
                arranque_ms = began.elapsed().as_millis(),
                "el dispositivo tardó esto en ponerse en marcha"
            );

            // El mismo reloj que lleva el vídeo, para que pausar y reanudar
            // signifique exactamente lo mismo en los dos.
            let mut clock = Clock::new();
            clock.resume(began);

            while running.load(Ordering::Acquire) {
                let paused = !writing.load(Ordering::Acquire);
                if paused {
                    clock.pause(Instant::now());
                } else {
                    clock.resume(Instant::now());
                }

                let mut got_any = false;

                // De golpe todo lo que haya: si se saliera tras un paquete, con
                // el búfer lleno nunca se alcanzaría al dispositivo.
                loop {
                    let packet = self.capture.GetNextPacketSize().map_err(|err| {
                        Self::fault(self.origin, "se perdió el flujo de audio", &err)
                    })?;
                    if packet == 0 {
                        break;
                    }

                    let mut data = std::ptr::null_mut();
                    let mut frames = 0_u32;
                    let mut flags = 0_u32;
                    self.capture
                        .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                        .map_err(|err| {
                            Self::fault(self.origin, "no se pudo leer el audio", &err)
                        })?;

                    // En pausa se vacía el dispositivo igual, pero se tira: si
                    // se dejara acumular, al reanudar entraría de golpe todo lo
                    // que sonó mientras estaba parado.
                    if frames > 0 && !paused {
                        // El dispositivo puede avisar de que el bloque es
                        // silencio y no molestarse en rellenarlo: leerlo sería
                        // leer basura.
                        if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                            writer.push_silence(u64::from(frames))?;
                        } else {
                            let bytes = frames as usize
                                * self.format.channels as usize
                                * self.format.source.width();
                            writer.push(std::slice::from_raw_parts(data, bytes))?;
                        }
                        got_any = true;
                    }

                    self.capture.ReleaseBuffer(frames).map_err(|err| {
                        Self::fault(self.origin, "no se pudo soltar el búfer", &err)
                    })?;
                }

                if !paused {
                    self.fill_gap(&mut writer, clock.elapsed(Instant::now()))?;
                }

                if !got_any || paused {
                    std::thread::sleep(TICK);
                }
            }

            // Última pasada: el reloj de la grabación llega hasta aquí, así que
            // el audio también tiene que llegar, sonara algo o no.
            clock.pause(Instant::now());
            self.fill_gap(&mut writer, clock.elapsed(Instant::now()))?;
            let _ = self.client.Stop();
        }

        let frames = writer.frames();
        writer.finish()?;
        tracing::info!(
            fuente = self.origin.slug(),
            segundos = frames as f64 / f64::from(self.format.sample_rate),
            "audio cerrado"
        );
        Ok(())
    }

    /// Rellena con silencio lo que falte para cuadrar con el reloj.
    fn fill_gap(&self, writer: &mut Writer, elapsed: Duration) -> Result<()> {
        let missing = gap_frames(elapsed, writer.frames(), self.format.sample_rate);
        if missing > 0 {
            writer.push_silence(missing)?;
        }
        Ok(())
    }

    /// Construye el error de dispositivo con el motivo que dio Windows.
    fn fault(origin: Origin, what: &str, err: &windows::core::Error) -> RecordError {
        RecordError::AudioDevice { origin: origin.slug(), reason: format!("{what}: {err}") }
    }
}

/// Instantes de silencio que faltan para que el audio cuadre con el reloj.
///
/// Devuelve cero mientras el desfase quepa en [`SLACK`]: el audio llega a
/// ráfagas, así que ir un poco por detrás es el funcionamiento normal y
/// corregirlo cada vuelta metería un chasquido en mitad de una frase.
#[must_use]
fn gap_frames(elapsed: Duration, written: u64, sample_rate: u32) -> u64 {
    let rate = f64::from(sample_rate);
    #[expect(clippy::cast_possible_truncation, reason = "una grabación no llega a 2^53 instantes")]
    #[expect(clippy::cast_sign_loss, reason = "ambos factores son positivos")]
    let due = (elapsed.as_secs_f64() * rate) as u64;
    #[expect(clippy::cast_possible_truncation, reason = "son décimas de segundo")]
    #[expect(clippy::cast_sign_loss, reason = "la holgura es positiva")]
    let slack = (SLACK.as_secs_f64() * rate) as u64;

    if due > written + slack { due - written } else { 0 }
}

/// Lee el formato de mezcla que entrega Windows.
///
/// Devuelve `None` si es uno que no se sabe convertir, que en modo compartido no
/// debería pasar: Windows mezcla en coma flotante de 32 bits.
///
/// # Safety
///
/// `mix` debe ser el puntero que devolvió `GetMixFormat` y seguir siendo válido.
unsafe fn read_format(mix: *const WAVEFORMATEX) -> Option<Format> {
    // Etiquetas del formato de onda, tal y como las define Windows.
    const PCM: u16 = 1;
    const FLOAT: u16 = 3;
    const EXTENSIBLE: u16 = 0xFFFE;

    let base = unsafe { *mix };

    // En el formato extendido la etiqueta real vive en el primer campo del GUID
    // de subformato: los dos que interesan son `...0001-...` para entero y
    // `...0003-...` para coma flotante, los mismos números que las etiquetas
    // sueltas. Así no hace falta arrastrar las constantes de KernelStreaming.
    let tag = if base.wFormatTag == EXTENSIBLE {
        let extended = mix.cast::<WAVEFORMATEXTENSIBLE>();
        #[expect(clippy::cast_possible_truncation, reason = "el campo es una etiqueta de 16 bits")]
        {
            unsafe { (*extended).SubFormat.data1 as u16 }
        }
    } else {
        base.wFormatTag
    };

    let source = match (tag, base.wBitsPerSample) {
        (FLOAT, 32) => SampleSource::Float32,
        (PCM, 16) => SampleSource::Int16,
        (PCM, 32) => SampleSource::Int32,
        _ => return None,
    };

    // Sin canales o sin frecuencia no hay formato que valga, y además sería
    // mortal: `frame_bytes()` vale `canales * 2`, y el contador de instantes
    // divide entre él. Un cero ahí es una división entera por cero, o sea un
    // pánico en la hebra del audio; en release, Snat cerrándose a mitad de una
    // grabación sin decir nada.
    // Se copian a locales antes de mirarlos: `WAVEFORMATEX` viene empaquetado y
    // tomar prestado uno de sus campos no está alineado.
    let (channels, sample_rate) = (base.nChannels, base.nSamplesPerSec);
    if channels == 0 || sample_rate == 0 {
        tracing::warn!(channels, sample_rate, "el dispositivo declara un formato imposible");
        return None;
    }

    Some(Format { channels, sample_rate, source })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_fuente_tiene_su_nombre() {
        // El nombre va al archivo intermedio; si coincidieran, una fuente
        // pisaría a la otra.
        assert_ne!(Origin::Microphone.slug(), Origin::System.slug());
    }

    #[test]
    fn un_desfase_pequeno_no_se_toca() {
        // Cincuenta milisegundos por detrás del reloj es el ritmo normal de
        // entrega, no un hueco.
        let escritos = (0.45 * 48_000.0) as u64;

        assert_eq!(gap_frames(Duration::from_millis(500), escritos, 48_000), 0);
    }

    #[test]
    fn un_hueco_de_verdad_se_rellena_entero() {
        // Medio segundo de reloj sin que haya sonado nada: el modo escucha no
        // entrega paquetes, así que no hay nada escrito.
        assert_eq!(gap_frames(Duration::from_millis(500), 0, 48_000), 24_000);
    }

    #[test]
    fn ir_por_delante_del_reloj_no_resta() {
        // Puede pasar por redondeo al vaciar una ráfaga; quitar muestras sería
        // cortar audio bueno.
        assert_eq!(gap_frames(Duration::from_millis(100), 48_000, 48_000), 0);
    }

    #[test]
    fn el_relleno_deja_el_audio_a_la_hora() {
        // Lo que importa de verdad: tras rellenar, lo escrito equivale al tiempo
        // transcurrido. Si no, el vídeo y el sonido se separan.
        let hueco = gap_frames(Duration::from_secs(30), 0, 48_000);

        assert_eq!(hueco as f64 / 48_000.0, 30.0);
    }

    #[test]
    fn un_formato_sin_canales_no_se_acepta() {
        // Esta prueba estaba mal escrita: comprobaba que `frame_bytes()` valía
        // cero, o sea **afirmaba que el fallo existe** en vez de comprobar que
        // está prevenido. Habría seguido en verde con el defecto dentro.
        //
        // Lo que hay que comprobar es que un formato así no llega a usarse
        // nunca, porque el contador de instantes divide entre `frame_bytes()` y
        // un cero ahí es un pánico en la hebra del audio.
        let imposible = WAVEFORMATEX {
            wFormatTag: 3,
            nChannels: 0,
            nSamplesPerSec: 48_000,
            wBitsPerSample: 32,
            ..Default::default()
        };

        // SAFETY: es una estructura propia, viva durante toda la llamada.
        let leido = unsafe { read_format(&raw const imposible) };

        assert!(leido.is_none(), "un dispositivo sin canales no puede aceptarse");
    }

    #[test]
    fn un_formato_sin_frecuencia_tampoco() {
        // Dividiría por cero al calcular cuántos instantes tocan por segundo.
        let imposible = WAVEFORMATEX {
            wFormatTag: 3,
            nChannels: 2,
            nSamplesPerSec: 0,
            wBitsPerSample: 32,
            ..Default::default()
        };

        // SAFETY: igual que arriba.
        let leido = unsafe { read_format(&raw const imposible) };

        assert!(leido.is_none());
    }

    #[test]
    fn un_formato_normal_si_se_acepta() {
        // El contrapeso: sin esto, devolver siempre `None` pasaría las dos
        // pruebas de arriba y dejaría el audio sin funcionar.
        let corriente = WAVEFORMATEX {
            wFormatTag: 3,
            nChannels: 2,
            nSamplesPerSec: 48_000,
            wBitsPerSample: 32,
            ..Default::default()
        };

        // SAFETY: igual que arriba.
        let leido = unsafe { read_format(&raw const corriente) }.expect("es un formato válido");

        assert_eq!(leido.channels, 2);
        assert_eq!(leido.sample_rate, 48_000);
        assert!(leido.frame_bytes() > 0, "hace falta para no dividir por cero");
    }

    #[test]
    fn un_formato_con_canales_da_instantes_de_tamano_conocido() {
        let estereo = Format { channels: 2, sample_rate: 48_000, source: SampleSource::Float32 };

        assert_eq!(estereo.frame_bytes(), 4);
    }
}
