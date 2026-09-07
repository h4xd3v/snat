//! Acciones que Snat sabe ejecutar, y su despacho.
//!
//! La bandeja, los atajos globales y la interfaz piden lo mismo por tres vías
//! distintas. Todas convergen aquí, así que una historia de usuario se
//! implementa una vez y funciona desde los tres sitios.

use serde::{Deserialize, Serialize};
use snat_core::CaptureKind;
use tauri::{AppHandle, Emitter as _, Manager as _};

use crate::error::AppError;
use crate::events;
use crate::flow::{self, Delivery};
use crate::overlay;
use crate::state::AppState;

/// Algo que el usuario puede pedir.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "value")]
pub enum Action {
    /// Capturar con los ajustes globales.
    Capture(CaptureKind),
    /// Capturar y abrir el resultado en el editor, con Snat al frente (HU-33).
    ///
    /// Es lo que hace el atajo de región: pulsar Ctrl+Alt+5 es querer anotar
    /// lo que se recorta, igual que Ctrl+Alt+1 es querer anotar lo que se
    /// pegó. La entrega —guardar, indexar, portapapeles— sigue siendo la de los
    /// ajustes; lo que cambia es que al terminar el editor se abre siempre, sin
    /// mirar «abrir el editor tras capturar», y la ventana viene delante.
    Annotate(CaptureKind),
    /// Ejecutar un preset por su identificador (HU-07).
    RunPreset(String),
    /// Abrir en el editor la imagen que haya en el portapapeles (HU-33).
    OpenFromClipboard,
    /// Abrir en el editor la última captura de la biblioteca (HU-33).
    OpenLatest,
}

/// Ejecuta una acción sin bloquear a quien la pidió.
///
/// La bandeja y los atajos se despachan en el hilo de la interfaz; una captura
/// tarda decenas de milisegundos y con retraso configurado, hasta un minuto.
pub fn dispatch(app: &AppHandle, action: Action) {
    let app = app.clone();

    tauri::async_runtime::spawn(async move {
        if let Err(err) = execute(&app, action).await {
            report(&app, &err);
        }
    });
}

/// Resuelve la acción y la ejecuta.
async fn execute(app: &AppHandle, action: Action) -> Result<(), AppError> {
    match action {
        Action::Capture(kind) => {
            let delivery = Delivery::from_config(&app.state::<AppState>().config());
            capture(app, kind, delivery, false).await
        }
        Action::Annotate(kind) => {
            let delivery = Delivery::from_config(&app.state::<AppState>().config());
            capture(app, kind, delivery, true).await
        }
        Action::RunPreset(id) => run_preset(app, &id).await,
        Action::OpenFromClipboard => open_from_clipboard(app).await,
        Action::OpenLatest => open_latest(app).await,
    }
}

/// Trae la imagen del portapapeles y la abre en el editor (HU-33).
///
/// Entra por el mismo camino que una captura recién hecha: se entrega según los
/// ajustes —se guarda, se indexa— y se abre el editor. Así se puede anotar,
/// guardar y encontrar luego en la biblioteca, que es lo que uno espera de algo
/// que ha traído a Snat a propósito.
///
/// Un portapapeles sin imagen **no es un error**: es lo más normal del mundo si
/// alguien pulsa el atajo sin haber copiado nada. Se avisa y no pasa nada más.
async fn open_from_clipboard(app: &AppHandle) -> Result<(), AppError> {
    let leida = tauri::async_runtime::spawn_blocking(snat_capture::read_image)
        .await
        .map_err(|err| AppError::Task { reason: err.to_string() })??;

    let Some(shot) = leida else {
        let _ = app.emit(
            events::CAPTURE_FAILED,
            "No hay ninguna imagen en el portapapeles. Copia una y vuelve a intentarlo.",
        );
        return Ok(());
    };

    let config = app.state::<AppState>().config();
    let delivery = Delivery::from_config(&config);

    let indexer = app.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        flow::deliver_and_index(&indexer, &shot, &config, delivery)
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })??;

    // Se pide el editor explícitamente y no se deja en manos del ajuste «abrir
    // el editor tras capturar»: quien pulsa «abrir desde el portapapeles» está
    // diciendo que quiere abrirlo, no capturando.
    let _ = app.emit(events::OPEN_EDITOR, outcome);
    editor_al_frente(app);
    Ok(())
}

/// Trae la ventana principal delante, con el editor ya abierto.
///
/// Los atajos que abren el editor llegan con Snat escondido en la bandeja o
/// detrás de la aplicación desde la que se pulsó. Sin esto el editor se abría
/// **en segundo plano**: la imagen quedaba cargada en una ventana que nadie
/// veía y el usuario tenía que ir a buscarla a mano. Se reportó justamente así.
///
/// Va después de emitir el evento a propósito: lo que se enseña al traer la
/// ventana es ya el editor, no la pestaña de capturar durante un instante.
fn editor_al_frente(app: &AppHandle) {
    crate::tray::show_main_window(app);
}

/// Abre en el editor la última captura de la biblioteca (HU-33).
///
/// # Errors
///
/// Si la biblioteca está vacía se avisa y no pasa nada: no hay nada que abrir,
/// y eso no es una avería.
async fn open_latest(app: &AppHandle) -> Result<(), AppError> {
    let ultima = app
        .state::<AppState>()
        .with_library(|library| {
            library.list(&snat_library::Query { limit: 1, ..Default::default() })
        })
        .transpose()
        .map_err(AppError::from)?
        .and_then(|lista| lista.into_iter().next());

    let Some(captura) = ultima else {
        let _ = app.emit(events::CAPTURE_FAILED, "Todavía no hay ninguna captura que abrir.");
        return Ok(());
    };

    let outcome = crate::commands::open_for_editing(app, captura).await?;
    let _ = app.emit(events::OPEN_EDITOR, outcome);
    // Mismo trato que «abrir del portapapeles»: abrir el editor es querer verlo.
    editor_al_frente(app);
    Ok(())
}

/// Ejecuta una captura del tipo indicado.
///
/// Los tipos que necesitan elegir algo abren el overlay; el resto capturan ya.
/// Con `annotate`, el resultado abre el editor y trae Snat al frente en vez de
/// anunciarse como una captura más (ver [`Action::Annotate`]).
async fn capture(
    app: &AppHandle,
    kind: CaptureKind,
    delivery: Delivery,
    annotate: bool,
) -> Result<(), AppError> {
    if let Some(target) = flow::target_for(kind) {
        // Con el editor pedido, la ventana tiene que volver aunque los ajustes
        // no lo digan: es donde va a abrirse.
        let delivery = Delivery { show_window: delivery.show_window || annotate, ..delivery };
        if let Some(outcome) = flow::run(app, target, delivery).await? {
            if annotate {
                let _ = app.emit(events::OPEN_EDITOR, outcome);
                editor_al_frente(app);
            } else {
                let _ = app.emit(events::CAPTURE_DONE, outcome);
            }
        }
        return Ok(());
    }

    match kind {
        CaptureKind::Region => overlay::open(app, overlay::Mode::Region, annotate).await,
        CaptureKind::Window => overlay::open(app, overlay::Mode::Window, annotate).await,
        // La captura con desplazamiento llega en la Fase 5; hasta entonces el
        // usuario merece un mensaje claro en vez de un botón que no hace nada.
        CaptureKind::Scrolling => Err(AppError::NotImplemented {
            feature: "la captura con desplazamiento llega en una versión posterior",
        }),
        // `target_for` ya resolvió el resto.
        CaptureKind::Monitor | CaptureKind::AllMonitors => Ok(()),
    }
}

/// Ejecuta un preset guardado (HU-07).
async fn run_preset(app: &AppHandle, id: &str) -> Result<(), AppError> {
    let config = app.state::<AppState>().config();
    let preset = config
        .presets
        .iter()
        .find(|preset| preset.id == id)
        .ok_or_else(|| AppError::PresetNotFound { id: id.to_owned() })?;

    tracing::info!(preset = %preset.name, "ejecutando preset");
    let delivery = Delivery::from_destinations(&preset.destinations);
    capture(app, preset.kind, delivery, false).await
}

/// Comunica un fallo a la interfaz y al log.
///
/// Quien pidió la acción pudo ser la bandeja o un atajo, sin ventana abierta a
/// la que devolver un `Result`; el evento es el único camino de vuelta.
pub fn report(app: &AppHandle, err: &AppError) {
    tracing::error!(%err, "la acción falló");

    // `AppError` no es `Clone`, que es lo que exige `emit`; se envía ya
    // serializado para conservar tipo, mensaje y cadena de causas.
    match serde_json::to_value(err) {
        Ok(payload) => {
            let _ = app.emit(events::CAPTURE_FAILED, payload);
        }
        Err(err) => tracing::error!(?err, "el error no se pudo serializar"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capture_action_survives_a_json_roundtrip() {
        let action = Action::Capture(CaptureKind::Region);
        let json = serde_json::to_string(&action).unwrap();

        assert_eq!(serde_json::from_str::<Action>(&json).unwrap(), action);
    }

    #[test]
    fn a_preset_action_survives_a_json_roundtrip() {
        let action = Action::RunPreset("clip".to_owned());
        let json = serde_json::to_string(&action).unwrap();

        assert_eq!(serde_json::from_str::<Action>(&json).unwrap(), action);
    }
}
