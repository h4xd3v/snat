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
    /// Ejecutar un preset por su identificador (HU-07).
    RunPreset(String),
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
            capture(app, kind, delivery).await
        }
        Action::RunPreset(id) => run_preset(app, &id).await,
    }
}

/// Ejecuta una captura del tipo indicado.
///
/// Los tipos que necesitan elegir algo abren el overlay; el resto capturan ya.
async fn capture(app: &AppHandle, kind: CaptureKind, delivery: Delivery) -> Result<(), AppError> {
    if let Some(target) = flow::target_for(kind) {
        if let Some(outcome) = flow::run(app, target, delivery).await? {
            let _ = app.emit(events::CAPTURE_DONE, outcome);
        }
        return Ok(());
    }

    match kind {
        CaptureKind::Region => overlay::open(app, overlay::Mode::Region).await,
        CaptureKind::Window => overlay::open(app, overlay::Mode::Window).await,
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
    capture(app, preset.kind, delivery).await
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
