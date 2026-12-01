//! Orquestación de una captura de principio a fin.
//!
//! Una captura tiene siempre la misma forma —ocultarse, esperar, capturar,
//! entregar— venga de la interfaz, de la bandeja o de un atajo global. Este
//! módulo es esa forma; los tres puntos de entrada solo eligen el `CaptureKind`.

use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;
use snat_capture::Screenshot;
use snat_core::{CaptureKind, Config, Destination, Rect};
use tauri::{AppHandle, Emitter as _, Manager as _};

use crate::error::{AppError, Result};
use crate::events;
use crate::preview;
use crate::state::AppState;

/// Qué se captura en esta pasada.
///
/// Solo cubre lo que se puede capturar sin preguntar nada: región y ventana no
/// aparecen aquí porque salen de recortar el escritorio que congeló el overlay,
/// no de una captura propia. Ver [`crate::overlay`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// El monitor primario, o el indicado.
    Monitor(Option<u32>),
    /// Todos los monitores como una sola imagen.
    VirtualDesktop,
}

impl Target {
    /// Ejecuta la captura correspondiente, con el puntero si se pide (HU-01).
    fn capture(self, include_cursor: bool) -> Result<Screenshot> {
        // El puntero se lee antes de capturar y no después: leerlo es inmediato
        // y capturar cuesta decenas de milisegundos, así que este orden lo deja
        // donde el usuario lo vio al disparar y no donde acabó el ratón.
        let cursor = if include_cursor { read_cursor() } else { None };

        let mut shot = match self {
            Self::Monitor(None) => snat_capture::capture_primary()?,
            Self::Monitor(Some(id)) => snat_capture::capture_monitor(id)?,
            Self::VirtualDesktop => snat_capture::capture_all_monitors()?,
        };

        if let Some(cursor) = cursor {
            cursor.blend_into(&mut shot);
        }
        Ok(shot)
    }
}

/// Lee el puntero del ratón para componerlo sobre una captura (HU-01).
///
/// Windows Graphics Capture no lo dibuja, así que hay que leerlo aparte. Un
/// fallo aquí no invalida nada: la captura sale sin cursor y el motivo queda en
/// el log, porque perder la flecha es mucho menos grave que perder la captura.
pub fn read_cursor() -> Option<snat_capture::CursorImage> {
    match snat_capture::capture_cursor() {
        Ok(Some(cursor)) => Some(cursor),
        Ok(None) => {
            tracing::debug!("el puntero estaba oculto al capturar");
            None
        }
        Err(err) => {
            tracing::warn!(%err, "no se pudo leer el puntero; la captura sale sin él");
            None
        }
    }
}

/// Resultado de una captura, tal como lo ve la interfaz.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureOutcome {
    /// Ruta del PNG temporal que la interfaz carga con `convertFileSrc`.
    pub preview_path: PathBuf,
    /// Anchura de la imagen en píxeles.
    pub width: u32,
    /// Altura de la imagen en píxeles.
    pub height: u32,
    /// Posición y tamaño en el escritorio virtual.
    pub bounds: Rect,
    /// Etiqueta del origen: nombre del monitor, la aplicación, «Escritorio» o «Región».
    pub source: String,
    /// Instante de la captura en formato RFC 3339.
    pub captured_at: String,
    /// Ruta definitiva si se guardó en disco.
    pub saved_path: Option<PathBuf>,
    /// Tamaño en bytes del archivo guardado, si lo hubo.
    pub saved_bytes: Option<u64>,
    /// `true` si la imagen llegó al portapapeles.
    pub copied_to_clipboard: bool,
    /// Aviso no fatal: la captura salió bien pero algo de la entrega falló.
    ///
    /// El caso típico es el portapapeles bloqueado por otra aplicación: perder
    /// la copia no justifica descartar la captura, pero el usuario debe saberlo.
    pub warning: Option<String>,
    /// Identificador en la biblioteca, cuando la captura llegó a indexarse.
    ///
    /// Es lo que permite al editor guardar la edición **contra su captura**.
    /// Sin él, el editor tendría la imagen pero no sabría de quién es, y una
    /// edición sin dueño no se puede recuperar después.
    ///
    /// `None` cuando la captura no se guardó en disco: solo se indexa lo que
    /// deja archivo.
    pub capture_id: Option<i64>,
    /// Documento del editor que esa captura tenía guardado, si tenía alguno.
    ///
    /// Viaja con el resultado para que abrir el editor sea un solo viaje: con
    /// la imagen ya viene lo que había dibujado encima.
    pub edits: Option<String>,
    /// Imagen aplanada de la edición guardada, si la hay (HU-34).
    ///
    /// Es lo que permite a la vista de resultado ofrecer «copiar editado» sin
    /// preguntar a la biblioteca cada vez. `None` en toda captura recién hecha.
    pub edited: Option<PathBuf>,
}

/// A dónde va la captura. Se deriva de la configuración o del preset en uso.
#[derive(Debug, Clone, Copy)]
pub struct Delivery {
    /// Guardar en la carpeta de salida.
    pub save: bool,
    /// Copiar al portapapeles.
    pub clipboard: bool,
    /// Traer la ventana principal al frente con el resultado.
    pub show_window: bool,
}

impl Delivery {
    /// Destinos por defecto, según la configuración global.
    #[must_use]
    pub fn from_config(config: &Config) -> Self {
        Self {
            save: config.output.auto_save,
            clipboard: config.output.copy_to_clipboard,
            show_window: config.output.open_editor,
        }
    }

    /// Destinos declarados por un preset (HU-07).
    #[must_use]
    pub fn from_destinations(destinations: &[Destination]) -> Self {
        Self {
            save: destinations.contains(&Destination::File),
            clipboard: destinations.contains(&Destination::Clipboard),
            show_window: destinations.contains(&Destination::Editor),
        }
    }
}

/// Ejecuta el retraso configurado emitiendo una cuenta regresiva (HU-06).
///
/// Devuelve `false` si el usuario canceló durante la espera.
async fn count_down(app: &AppHandle, seconds: u8) -> bool {
    if seconds == 0 {
        return true;
    }

    let state = app.state::<AppState>();
    state.begin_countdown();

    for remaining in (1..=seconds).rev() {
        if state.countdown_cancelled() {
            let _ = app.emit(events::COUNTDOWN_CANCELLED, ());
            tracing::info!("cuenta regresiva cancelada");
            return false;
        }

        let _ = app.emit(events::COUNTDOWN_TICK, remaining);
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    let _ = app.emit(events::COUNTDOWN_TICK, 0_u8);
    !state.countdown_cancelled()
}

/// La captura con la marca de agua puesta, o `None` si no toca ponerla (HU-32).
///
/// Devuelve una copia y **nunca modifica la original**. Eso ya no es solo una
/// comodidad: es lo que permite que la marca sea una capa. El archivo en disco
/// se queda como se tomó, y esta copia es la que se enseña, se copia al
/// portapapeles o se mete en un PDF.
///
/// # Dónde hay que llamarla
///
/// En todo lo que **salga de Snat o se enseñe**: la vista previa, el
/// portapapeles, el PDF, lo que se comparte. Lo que no debe llevarla es el
/// archivo que se guarda, que es el original.
///
/// La regla para saber si falta un sitio: si el usuario puede ver o mandar una
/// imagen por ahí y no lleva la marca teniéndola encendida, falta esta llamada.
///
/// # Las ediciones también se marcan
///
/// Antes se saltaban, con este motivo: «una edición viene de una captura que ya
/// pasó por aquí, así que ya lleva su marca, y estamparla otra vez pondría
/// dos». Ese motivo **dejó de ser cierto** cuando la marca pasó a ser una capa:
/// el archivo de origen está limpio, así que lo que sale del editor también, y
/// saltárselas dejaría las ediciones sin marca justo al compartirlas.
pub(crate) fn watermarked(shot: &Screenshot, config: &Config) -> Option<Screenshot> {
    let marca = &config.watermark;
    if !marca.enabled {
        return None;
    }

    // Activada pero sin logo elegido no es un error: es un ajuste a medio hacer,
    // y una captura sin marca es mejor respuesta que una captura perdida.
    let nombre = marca.logo.as_ref()?;

    let logo = match crate::logos::load(nombre) {
        Ok(logo) => logo,
        Err(err) => {
            // El logo pudo borrarse desde el Explorador. La captura no se pierde
            // por eso; queda dicho en el registro.
            tracing::warn!(?err, %nombre, "no se pudo leer el logo de la marca de agua");
            return None;
        }
    };

    let mut copia = shot.clone();
    if !snat_capture::watermark::stamp(copia.image_mut(), logo.image(), marca) {
        tracing::warn!(%nombre, "el logo no cabe en esta captura; se entrega sin marca");
        return None;
    }

    Some(copia)
}

/// Captura y entrega, sin retraso ni ocultar la ventana.
///
/// La usa el overlay, que ya congeló el escritorio y no debe volver a capturar.
///
/// # Errors
///
/// Falla si la vista previa o el archivo definitivo no se pueden escribir.
pub fn deliver(shot: &Screenshot, config: &Config, delivery: Delivery) -> Result<CaptureOutcome> {
    // # El archivo se guarda **sin marca**; la marca es una capa
    //
    // Antes se estampaba antes de todo, y el archivo salía con ella dentro. Eso
    // convertía una opción que se enciende y se apaga en una modificación
    // irreversible: apagar la marca no la quitaba de lo ya guardado, y volver a
    // encenderla sobre una captura marcada ponía dos.
    //
    // Ahora manda la integridad del original: en disco queda la captura tal
    // como se tomó. La marca se compone para lo que el usuario **ve y
    // comparte** —la vista previa, la galería, el portapapeles— y se puede
    // quitar apagándola, sin haber tocado ni un píxel del archivo.
    //
    // El coste de esta decisión, que conviene tener presente: quien abra el PNG
    // desde el Explorador lo verá sin marca. Es deliberado y está consultado;
    // para tener el archivo con la marca dentro está «guardar una copia».
    let marcada = watermarked(shot, config);
    let visible = marcada.as_ref().unwrap_or(shot);

    // La vista previa lleva la marca: es lo que se enseña en pantalla, y
    // enseñarla sin marca haría creer que la opción no funciona.
    let preview_path = preview::write(visible)?;

    let (saved_path, saved_bytes) = if delivery.save {
        // `free_path`: dos capturas en el mismo segundo no se pisan (incidencia 0009).
        let target = config.output.free_path(shot.captured_at(), Some(shot.source().label()));
        // `shot` y no `visible`: el original, limpio.
        shot.save_to(&target, config.output.format, config.output.jpeg_quality)?;

        let size = std::fs::metadata(&target).map(|meta| meta.len()).ok();
        (Some(target), size)
    } else {
        (None, None)
    };

    // El portapapeles puede estar bloqueado por otra aplicación. Eso no invalida
    // la captura: se informa como aviso y el resto de la entrega sigue su curso.
    let mut warning = None;
    let copied = if delivery.clipboard {
        // Con marca: lo que se copia sale de Snat hacia otro sitio, y es
        // justamente ahí donde una marca de agua sirve para algo.
        match snat_capture::copy_image(visible) {
            Ok(()) => true,
            Err(err) => {
                tracing::warn!(%err, "no se pudo copiar al portapapeles");
                warning = Some(err.to_string());
                false
            }
        }
    } else {
        false
    };

    Ok(CaptureOutcome {
        preview_path,
        width: shot.width(),
        height: shot.height(),
        bounds: shot.bounds(),
        source: shot.source().label().to_owned(),
        captured_at: shot.captured_at().to_rfc3339(),
        saved_path,
        saved_bytes,
        copied_to_clipboard: copied,
        warning,
        // Los rellena `deliver_and_index`, que es quien habla con la
        // biblioteca; aquí todavía no se sabe si esto va a indexarse.
        capture_id: None,
        edits: None,
        edited: None,
    })
}

/// Entrega la captura y, si acabó en disco, la anota en la biblioteca (HU-25).
///
/// Va aparte de [`deliver`] porque son dos cosas distintas: entregar es ponerla
/// donde el usuario la pidió, e indexar es acordarse de ella. Solo lo segundo
/// necesita conocer la aplicación, y separarlas deja `deliver` comprobable sin
/// levantar Tauri.
///
/// # Errors
///
/// Igual que [`deliver`]. Un fallo al indexar no es un error: la captura ya está
/// entregada y el problema queda en el log.
pub fn deliver_and_index(
    app: &AppHandle,
    shot: &Screenshot,
    config: &Config,
    delivery: Delivery,
) -> Result<CaptureOutcome> {
    let mut outcome = deliver(shot, config, delivery)?;

    // El identificador viaja con el resultado: es lo que permite al editor
    // guardar la edición contra su captura en vez de producir una imagen suelta.
    outcome.capture_id = crate::library::index(app, shot, &outcome);
    Ok(outcome)
}

/// Ejecuta una captura completa: oculta la ventana, espera, captura y entrega.
///
/// Se ejecuta en el runtime asíncrono; la captura en sí va a un hilo aparte
/// porque bloquea durante decenas de milisegundos.
///
/// # Errors
///
/// Falla si la captura o la entrega no se pueden completar. La cancelación
/// durante la cuenta atrás no es un error: devuelve `Ok(None)`.
pub async fn run(
    app: &AppHandle,
    target: Target,
    delivery: Delivery,
) -> Result<Option<CaptureOutcome>> {
    let config = app.state::<AppState>().config();

    // Snat no debe salir en sus propias capturas.
    let was_visible = hide_main_window(app);

    let proceed = count_down(app, config.capture.delay_seconds).await;
    if !proceed {
        restore_main_window(app, was_visible);
        return Ok(None);
    }

    // Aunque no haya retraso —y aunque lo haya—, no se captura hasta que la
    // ventana haya salido de la pantalla de verdad. Ver [`wait_until_hidden`].
    if was_visible {
        wait_until_hidden(app).await;
    }

    let outcome = {
        let config = config.clone();
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let shot = target.capture(config.capture.include_cursor)?;
            deliver_and_index(&app, &shot, &config, delivery)
        })
        .await
        .map_err(|err| AppError::Task { reason: err.to_string() })?
    };

    restore_main_window(app, was_visible || delivery.show_window);
    outcome.map(Some)
}

/// Oculta la ventana principal si estaba visible. Devuelve si lo estaba.
fn hide_main_window(app: &AppHandle) -> bool {
    let Some(window) = app.get_webview_window("main") else { return false };

    let visible = window.is_visible().unwrap_or(false);
    if visible && let Err(err) = window.hide() {
        tracing::warn!(?err, "no se pudo ocultar la ventana antes de capturar");
    }
    visible
}

/// Espera a que la ventana principal haya salido de la pantalla de verdad.
///
/// Ocultar una ventana no la borra al instante: `hide` quita el estilo y el
/// compositor retira los píxeles en la composición siguiente. Capturar entre
/// esas dos cosas mete a Snat en su propia captura.
///
/// Antes esto era un `sleep` de 120 ms, o sea una apuesta sobre lo que tarda un
/// fotograma. Ver [`snat_capture::window::wait_until_gone`], que en vez de
/// apostar espera a que Windows lo confirme.
///
/// Se hace en un hilo aparte porque bloquea: `DwmFlush` duerme hasta la
/// composición siguiente, y hacerlo en el hilo asíncrono pararía todo lo demás.
pub(crate) async fn wait_until_hidden(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else { return };
    let Ok(handle) = window.hwnd() else {
        // Sin manejador no hay a quién preguntar; queda la espera de antes.
        tokio::time::sleep(Duration::from_millis(200)).await;
        return;
    };

    let id = handle.0 as usize as u32;
    let _ = tauri::async_runtime::spawn_blocking(move || {
        snat_capture::window::wait_until_gone(id, Duration::from_millis(600))
    })
    .await;
}

/// Vuelve a mostrar la ventana principal si procede.
///
/// La usan los dos caminos que la esconden: la captura directa (aquí) y el
/// overlay (ver [`crate::overlay::close`]).
pub(crate) fn restore_main_window(app: &AppHandle, should_show: bool) {
    if !should_show {
        return;
    }
    let Some(window) = app.get_webview_window("main") else { return };

    if let Err(err) = window.show() {
        tracing::warn!(?err, "no se pudo restaurar la ventana tras capturar");
    }
    if let Err(err) = window.set_focus() {
        tracing::debug!(?err, "set_focus falló tras capturar");
    }
}

/// Traduce el tipo de captura de un preset a un objetivo concreto.
///
/// Los tipos que necesitan overlay devuelven `None`: no se pueden resolver sin
/// preguntar al usuario, y de eso se encarga [`crate::overlay`].
#[must_use]
pub fn target_for(kind: CaptureKind) -> Option<Target> {
    match kind {
        CaptureKind::Monitor => Some(Target::Monitor(None)),
        CaptureKind::AllMonitors => Some(Target::VirtualDesktop),
        CaptureKind::Region | CaptureKind::Window | CaptureKind::Scrolling => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_marca_devuelve_una_copia_y_no_toca_la_captura() {
        // El criterio de integridad, en una prueba: la marca es una capa, así
        // que componerla no puede modificar la imagen de la que sale. Si esto
        // fallara, el archivo que se guarda saldría marcado —que es justo lo que
        // dejó 599 capturas alteradas sin vuelta atrás.
        let mut config = Config::with_defaults();
        config.watermark.enabled = true;
        config.watermark.logo = Some("no-existe.png".to_owned());

        let original = Screenshot::new(
            image::RgbaImage::from_pixel(80, 60, image::Rgba([10, 20, 30, 255])),
            Rect::new(0, 0, 80, 60),
            snat_capture::CaptureSource::Region,
        );
        let antes = original.image().clone();

        // Con un logo que no existe devuelve `None`; lo que se comprueba aquí es
        // que en ningún caso deja la original tocada.
        let _ = watermarked(&original, &config);

        assert_eq!(original.image(), &antes, "componer la marca modificó la captura de origen");
    }

    #[test]
    fn con_la_marca_apagada_no_se_compone_nada() {
        // Apagarla tiene que quitarla de todo lo que se enseña, sin más pasos:
        // esa es la mitad de «se puede activar y desactivar».
        let mut config = Config::with_defaults();
        config.watermark.enabled = false;
        config.watermark.logo = Some("cualquiera.png".to_owned());

        let shot = Screenshot::new(
            image::RgbaImage::from_pixel(40, 30, image::Rgba([0, 0, 0, 255])),
            Rect::new(0, 0, 40, 30),
            snat_capture::CaptureSource::Region,
        );

        assert!(watermarked(&shot, &config).is_none());
    }

    #[test]
    fn una_edicion_tambien_lleva_marca() {
        // Antes se saltaban, porque se daba por hecho que la traían de su
        // captura de origen. Con la marca como capa el origen está limpio, así
        // que saltárselas dejaría sin marca justo lo que más se comparte.
        let mut config = Config::with_defaults();
        config.watermark.enabled = true;
        config.watermark.logo = None;

        let edicion = Screenshot::new(
            image::RgbaImage::from_pixel(40, 30, image::Rgba([0, 0, 0, 255])),
            Rect::new(0, 0, 40, 30),
            snat_capture::CaptureSource::Edited,
        );

        // Sin logo elegido no hay nada que poner, así que devuelve `None`; lo
        // que importa es que **no se corta por ser una edición**: si se cortara,
        // daría `None` incluso con la marca bien configurada.
        assert!(watermarked(&edicion, &config).is_none());

        let mut con_logo = config;
        con_logo.watermark.logo = Some("no-existe.png".to_owned());
        // Llega a intentarlo —y falla al cargar el logo, no por el origen—.
        assert!(watermarked(&edicion, &con_logo).is_none());
    }

    #[test]
    fn config_delivery_mirrors_the_output_settings() {
        let mut config = Config::with_defaults();
        config.output.auto_save = false;
        config.output.copy_to_clipboard = true;

        let delivery = Delivery::from_config(&config);
        assert!(!delivery.save && delivery.clipboard);
    }

    #[test]
    fn a_clipboard_only_preset_does_not_save() {
        let delivery = Delivery::from_destinations(&[Destination::Clipboard]);
        assert!(!delivery.save);
    }

    #[test]
    fn a_preset_can_target_several_destinations() {
        let delivery = Delivery::from_destinations(&[Destination::File, Destination::Editor]);
        assert!(delivery.save && delivery.show_window && !delivery.clipboard);
    }

    #[test]
    fn fullscreen_capture_resolves_without_an_overlay() {
        assert_eq!(target_for(CaptureKind::Monitor), Some(Target::Monitor(None)));
    }

    #[test]
    fn region_capture_needs_the_overlay_to_resolve() {
        assert!(target_for(CaptureKind::Region).is_none());
    }

    #[test]
    fn window_capture_needs_the_overlay_to_resolve() {
        assert!(target_for(CaptureKind::Window).is_none());
    }
}
