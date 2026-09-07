//! Atajos de teclado globales.
//!
//! Los atajos son de todo el sistema: funcionan con Snat en la bandeja y sin
//! foco. Se registran al arrancar y se vuelven a registrar cada vez que cambia
//! la configuración.

use std::collections::HashMap;
use std::str::FromStr as _;
use std::sync::{Mutex, PoisonError};

use snat_core::{CaptureKind, Config};
use tauri::{AppHandle, Manager as _};
use tauri_plugin_global_shortcut::{GlobalShortcutExt as _, Shortcut, ShortcutState};

use crate::actions::{self, Action};

/// Atajos registrados y la acción que dispara cada uno.
///
/// La clave es el [`Shortcut`] ya parseado, no la cadena de la configuración:
/// «Ctrl+Shift+S» y «control+shift+KeyS» son el mismo atajo, y comparar textos
/// haría que el manejador no encontrara la acción al pulsarlo.
#[derive(Default)]
pub struct Registry {
    bindings: Mutex<HashMap<Shortcut, Action>>,
}

impl Registry {
    /// Acción asociada a un atajo, si la hay.
    fn action_for(&self, shortcut: &Shortcut) -> Option<Action> {
        self.bindings.lock().unwrap_or_else(PoisonError::into_inner).get(shortcut).cloned()
    }

    /// Atajos registrados ahora mismo.
    fn registered(&self) -> Vec<Shortcut> {
        self.bindings.lock().unwrap_or_else(PoisonError::into_inner).keys().copied().collect()
    }

    /// Sustituye el mapa completo.
    fn replace(&self, bindings: HashMap<Shortcut, Action>) {
        *self.bindings.lock().unwrap_or_else(PoisonError::into_inner) = bindings;
    }
}

/// Aceleradores de la configuración emparejados con su acción.
///
/// El orden importa y no es alfabético: los presets van al final para que uno
/// pueda reasignar deliberadamente una combinación de las de por defecto. Un
/// acelerador vacío significa «sin atajo» y se omite.
fn bindings_from(config: &Config) -> Vec<(String, Action)> {
    let mut bindings = Vec::new();

    let general = [
        (&config.hotkeys.fullscreen, Action::Capture(CaptureKind::Monitor)),
        // El de región termina en el editor, como «abrir del portapapeles»:
        // se pidió así, con Ctrl+Alt+5 y Ctrl+Alt+1 comportándose igual.
        (&config.hotkeys.region, Action::Annotate(CaptureKind::Region)),
        (&config.hotkeys.window, Action::Capture(CaptureKind::Window)),
        (&config.hotkeys.clipboard, Action::OpenFromClipboard),
        (&config.hotkeys.latest, Action::OpenLatest),
    ];
    for (accelerator, action) in general {
        if !accelerator.trim().is_empty() {
            bindings.push((accelerator.clone(), action));
        }
    }

    for preset in &config.presets {
        if let Some(accelerator) = preset.hotkey.as_ref().filter(|a| !a.trim().is_empty()) {
            bindings.push((accelerator.clone(), Action::RunPreset(preset.id.clone())));
        }
    }

    bindings
}

/// Registra los atajos de la configuración, sustituyendo los anteriores.
///
/// Un acelerador inválido o ya tomado por otra aplicación se registra en el log
/// y se omite: perder un atajo no debe impedir que los demás funcionen ni que
/// Snat arranque.
///
/// # Errors
///
/// Devuelve el error de Tauri solo si el gestor de atajos no está disponible.
pub fn reload(app: &AppHandle) -> tauri::Result<()> {
    let registry = app.state::<Registry>();
    let manager = app.global_shortcut();

    for shortcut in registry.registered() {
        if let Err(err) = manager.unregister(shortcut) {
            tracing::debug!(?shortcut, ?err, "no se pudo liberar el atajo");
        }
    }

    let desired = bindings_from(&app.state::<crate::state::AppState>().config());
    let mut active: HashMap<Shortcut, Action> = HashMap::with_capacity(desired.len());

    for (accelerator, action) in desired {
        let Ok(shortcut) = Shortcut::from_str(&accelerator) else {
            tracing::warn!(accelerator, "acelerador con sintaxis inválida");
            continue;
        };

        // Registrar dos veces el mismo atajo duplicaría el evento; si un preset
        // reasigna una combinación, basta con sustituir su acción.
        if active.insert(shortcut, action.clone()).is_some() {
            tracing::debug!(accelerator, ?action, "atajo reasignado");
            continue;
        }

        if let Err(err) = manager.register(shortcut) {
            tracing::warn!(accelerator, ?err, "el atajo ya lo usa otra aplicación");
            active.remove(&shortcut);
            continue;
        }
        tracing::info!(accelerator, ?action, "atajo registrado");
    }

    registry.replace(active);
    Ok(())
}

/// Manejador que Tauri invoca en cada pulsación de un atajo registrado.
///
/// Solo reacciona a la pulsación, no a la suelta: sin este filtro cada atajo
/// dispararía dos capturas.
pub fn on_shortcut(app: &AppHandle, shortcut: &Shortcut, state: ShortcutState) {
    if state != ShortcutState::Pressed {
        return;
    }

    let Some(action) = app.state::<Registry>().action_for(shortcut) else {
        tracing::debug!(?shortcut, "atajo sin acción asociada");
        return;
    };

    actions::dispatch(app, action);
}

#[cfg(test)]
mod tests {
    use snat_core::Preset;

    use super::*;

    /// Busca la acción de un acelerador comparando atajos ya parseados, igual
    /// que hace `reload`.
    fn action_for(bindings: &[(String, Action)], accelerator: &str) -> Option<Action> {
        let wanted = Shortcut::from_str(accelerator).expect("acelerador de prueba válido");
        // El último gana, como en `reload`.
        bindings
            .iter()
            .rfind(|(a, _)| Shortcut::from_str(a).is_ok_and(|s| s == wanted))
            .map(|(_, action)| action.clone())
    }

    #[test]
    fn the_default_shortcuts_are_all_bound() {
        // Cada atajo con acelerador por defecto tiene que quedar enlazado. Se
        // cuentan los que trae la configuración en vez de escribir un número:
        // el número había que corregirlo cada vez que se añadía uno, y una
        // prueba que se corrige sola no comprueba nada.
        let config = Config::with_defaults();
        let con_acelerador = [
            &config.hotkeys.fullscreen,
            &config.hotkeys.region,
            &config.hotkeys.window,
            &config.hotkeys.clipboard,
            &config.hotkeys.latest,
        ]
        .iter()
        .filter(|a| !a.trim().is_empty())
        .count();

        assert_eq!(bindings_from(&config).len(), con_acelerador);
    }

    #[test]
    fn los_atajos_pedidos_hacen_lo_que_dicen() {
        // Los cuatro que se pidieron, cada uno con su acción. La tabla está
        // escrita a la vista del menú que los definió: Ctrl+Alt+5 área,
        // Ctrl+Alt+6 pantalla completa, Ctrl+Alt+1 portapapeles, Ctrl+Alt+0 la
        // última. Si alguien cambia un defecto sin querer, esto lo dice.
        let config = Config::with_defaults();
        let bindings = bindings_from(&config);

        let esperado = [
            // Región abre el editor: es el criterio añadido el 2026-09-07.
            ("Ctrl+Alt+5", Action::Annotate(CaptureKind::Region)),
            ("Ctrl+Alt+6", Action::Capture(CaptureKind::Monitor)),
            ("Ctrl+Alt+1", Action::OpenFromClipboard),
            ("Ctrl+Alt+0", Action::OpenLatest),
        ];

        for (acelerador, accion) in esperado {
            assert_eq!(
                action_for(&bindings, acelerador),
                Some(accion.clone()),
                "{acelerador} no dispara {accion:?}"
            );
        }
    }

    #[test]
    fn los_atajos_nuevos_se_pueden_reasignar() {
        // «Y los nuevos para configurar»: si no se pudieran cambiar serían dos
        // combinaciones impuestas, no ajustes.
        let mut config = Config::with_defaults();
        config.hotkeys.clipboard = "Ctrl+Shift+V".to_owned();
        config.hotkeys.latest = "Ctrl+Shift+L".to_owned();

        let bindings = bindings_from(&config);

        assert_eq!(action_for(&bindings, "Ctrl+Shift+V"), Some(Action::OpenFromClipboard));
        assert_eq!(action_for(&bindings, "Ctrl+Shift+L"), Some(Action::OpenLatest));
        assert_eq!(action_for(&bindings, "Ctrl+Alt+1"), None, "el anterior debería haberse ido");
    }

    #[test]
    fn un_atajo_nuevo_se_puede_dejar_sin_asignar() {
        // Dejar el campo vacío es «no quiero atajo para esto», y tiene que
        // valer igual que para los que ya existían.
        let mut config = Config::with_defaults();
        config.hotkeys.clipboard = String::new();

        assert_eq!(action_for(&bindings_from(&config), "Ctrl+Alt+1"), None);
    }

    #[test]
    fn ningun_atajo_por_defecto_choca_con_otro() {
        // Dos acciones en la misma combinación harían que una no funcionara
        // nunca, y sin decirlo: `reload` se queda con la última y la otra
        // desaparece en silencio.
        let bindings = bindings_from(&Config::with_defaults());

        let mut vistos: Vec<Shortcut> = Vec::new();
        for (acelerador, _) in &bindings {
            let atajo = Shortcut::from_str(acelerador).expect("acelerador por defecto válido");
            assert!(!vistos.contains(&atajo), "{acelerador} está asignado dos veces");
            vistos.push(atajo);
        }
    }

    #[test]
    fn every_default_accelerator_parses() {
        for (accelerator, _) in bindings_from(&Config::with_defaults()) {
            assert!(Shortcut::from_str(&accelerator).is_ok(), "no parsea: {accelerator}");
        }
    }

    #[test]
    fn el_atajo_de_pantalla_completa_es_el_de_la_configuracion() {
        // Contra la configuración y no contra una cadena escrita aquí: el
        // acelerador por defecto cambió una vez —de `PrintScreen`, que se la
        // disputan media docena de programas, a `Ctrl+Alt+6`— y puede volver a
        // cambiar. Lo que no puede cambiar es que el que diga la configuración
        // sea el que capture la pantalla.
        let config = Config::with_defaults();
        let bindings = bindings_from(&config);

        assert_eq!(
            action_for(&bindings, &config.hotkeys.fullscreen),
            Some(Action::Capture(CaptureKind::Monitor))
        );
    }

    #[test]
    fn the_region_shortcut_survives_the_parse_roundtrip() {
        let config = Config::with_defaults();
        let bindings = bindings_from(&config);

        assert_eq!(
            action_for(&bindings, &config.hotkeys.region),
            Some(Action::Annotate(CaptureKind::Region))
        );
    }

    #[test]
    fn accelerators_that_differ_only_in_spelling_are_the_same_shortcut() {
        let written = Shortcut::from_str("Ctrl+Shift+S").unwrap();
        let normalized = Shortcut::from_str(&written.into_string()).unwrap();

        assert_eq!(written, normalized);
    }

    #[test]
    fn a_blank_accelerator_binds_nothing() {
        let completos = bindings_from(&Config::with_defaults()).len();

        let mut config = Config::with_defaults();
        config.hotkeys.window = "  ".to_owned();

        assert_eq!(bindings_from(&config).len(), completos - 1);
    }

    #[test]
    fn a_preset_hotkey_is_bound_to_its_id() {
        let mut config = Config::with_defaults();
        config.presets =
            vec![Preset::new("clip", "Al portapapeles", CaptureKind::Region).with_hotkey("Alt+1")];

        let bindings = bindings_from(&config);
        assert_eq!(action_for(&bindings, "Alt+1"), Some(Action::RunPreset("clip".to_owned())));
    }

    #[test]
    fn a_preset_without_hotkey_binds_nothing_extra() {
        let completos = bindings_from(&Config::with_defaults()).len();

        let mut config = Config::with_defaults();
        config.presets = vec![Preset::new("x", "Rápida", CaptureKind::Monitor)];

        assert_eq!(bindings_from(&config).len(), completos);
    }

    #[test]
    fn a_preset_can_override_a_default_shortcut() {
        let mut config = Config::with_defaults();
        config.presets =
            vec![Preset::new("x", "Rápida", CaptureKind::Monitor).with_hotkey("PrintScreen")];

        let bindings = bindings_from(&config);
        assert_eq!(action_for(&bindings, "PrintScreen"), Some(Action::RunPreset("x".to_owned())));
    }
}
