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
/// Devuelve una copia y no modifica la original a propósito: quien llama a
/// [`deliver`] sigue teniendo su captura tal cual, y eso importa en el overlay,
/// donde el escritorio congelado se reutiliza.
///
/// # Qué no se marca
///
/// **Lo que sale del editor.** Una edición viene de una captura que ya pasó por
/// aquí, así que ya lleva su marca; volver a estamparla pondría dos, una encima
/// de otra y un poco desplazadas. Es el único caso, y se distingue por su
/// origen.
fn watermarked(shot: &Screenshot, config: &Config) -> Option<Screenshot> {
    let marca = &config.watermark;
    if !marca.enabled {
        return None;
    }
    if matches!(shot.source(), snat_capture::CaptureSource::Edited) {
        tracing::debug!("la edición ya trae la marca de su captura; no se estampa otra");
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
    // La marca va **antes** de todo lo demás, para que salga igual en la vista
    // previa, en el archivo y en el portapapeles. Estamparla en uno solo de los
    // tres dejaría al usuario con tres versiones distintas de su captura.
    let marcada = watermarked(shot, config);
    let shot = marcada.as_ref().unwrap_or(shot);

    let preview_path = preview::write(shot)?;

    let (saved_path, saved_bytes) = if delivery.save {
        let target = config.output.resolve_path(shot.captured_at(), Some(shot.source().label()));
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
        match snat_capture::copy_image(shot) {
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
    let outcome = deliver(shot, config, delivery)?;
    crate::library::index(app, shot, &outcome);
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
