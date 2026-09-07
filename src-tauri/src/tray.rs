//! Icono de bandeja del sistema y su menú.
//!
//! Snat vive en la bandeja: la ventana principal es opcional y el menú debe
//! poder capturar sin ella.

use snat_core::CaptureKind;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager as _};

use crate::actions::{self, Action};

/// Icono de la bandeja, incrustado en el ejecutable.
///
/// Va como `include_bytes!` y no como recurso del bundle para que la misma ruta
/// funcione en `tauri dev` y en el instalador, sin declararlo en la configuración.
const TRAY_ICON_PNG: &[u8] = include_bytes!("../icons/tray.png");

/// Entradas de captura del menú, en el orden en que se muestran.
const CAPTURE_ITEMS: [(&str, &str, CaptureKind); 4] = [
    ("capture_monitor", "Pantalla completa", CaptureKind::Monitor),
    ("capture_region", "Región…", CaptureKind::Region),
    ("capture_window", "Ventana…", CaptureKind::Window),
    ("capture_desktop", "Todos los monitores", CaptureKind::AllMonitors),
];

/// Crea el icono de bandeja con su menú y sus manejadores.
///
/// # Errors
///
/// Devuelve el error de Tauri si el icono no se puede decodificar o el sistema
/// rechaza crear el elemento de bandeja.
pub fn install(app: &AppHandle) -> tauri::Result<()> {
    let menu = build_menu(app)?;

    TrayIconBuilder::with_id("snat-tray")
        .icon(tauri::image::Image::from_bytes(TRAY_ICON_PNG)?)
        .tooltip("Snat — captura de pantalla")
        .menu(&menu)
        // El clic izquierdo abre la ventana; el menú se reserva al clic derecho.
        .show_menu_on_left_click(false)
        .on_menu_event(on_menu_event)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    tracing::info!("icono de bandeja instalado");
    Ok(())
}

/// Construye el menú: capturas, presets del usuario y las acciones de la app.
fn build_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(app)?;

    for (id, label, _) in CAPTURE_ITEMS {
        menu.append(&MenuItem::with_id(app, id, label, true, None::<&str>)?)?;
    }

    // Los presets del usuario van en su propio submenú para que el menú no
    // crezca sin control conforme los acumula (HU-07).
    let presets = app.state::<crate::state::AppState>().config().presets;
    if !presets.is_empty() {
        let submenu = Submenu::new(app, "Presets", true)?;
        for preset in &presets {
            let id = format!("preset:{}", preset.id);
            submenu.append(&MenuItem::with_id(app, id, &preset.name, true, None::<&str>)?)?;
        }
        menu.append(&PredefinedMenuItem::separator(app)?)?;
        menu.append(&submenu)?;
    }

    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "show_window", "Mostrar Snat", true, None::<&str>)?)?;
    menu.append(&MenuItem::with_id(app, "quit", "Salir", true, None::<&str>)?)?;

    Ok(menu)
}

/// Reconstruye el menú tras cambiar los presets.
///
/// # Errors
///
/// Devuelve el error de Tauri si el menú no se puede reconstruir o asignar.
pub fn refresh(app: &AppHandle) -> tauri::Result<()> {
    let Some(tray) = app.tray_by_id("snat-tray") else {
        tracing::debug!("no hay icono de bandeja que refrescar");
        return Ok(());
    };

    tray.set_menu(Some(build_menu(app)?))
}

/// Traduce el elemento pulsado en una acción.
fn on_menu_event(app: &AppHandle, event: tauri::menu::MenuEvent) {
    let id = event.id().as_ref();

    if let Some(preset_id) = id.strip_prefix("preset:") {
        actions::dispatch(app, Action::RunPreset(preset_id.to_owned()));
        return;
    }

    if let Some((_, _, kind)) = CAPTURE_ITEMS.iter().find(|(item_id, _, _)| *item_id == id) {
        actions::dispatch(app, Action::Capture(*kind));
        return;
    }

    match id {
        "show_window" => show_main_window(app),
        "quit" => app.exit(0),
        other => tracing::warn!(id = other, "elemento de menú desconocido"),
    }
}

/// Muestra y enfoca la ventana principal, restaurándola si estaba minimizada.
///
/// La usan la bandeja y los atajos que abren el editor (HU-33): pulsar
/// «abrir del portapapeles» tiene que dejar a Snat delante, con el editor a la
/// vista, no abrirlo en una ventana que sigue escondida en la bandeja.
pub(crate) fn show_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        tracing::warn!("no existe la ventana «main»");
        return;
    };

    // Cada paso puede fallar por separado (ventana destruyéndose, foco robado por
    // otra app); ninguno justifica abortar los demás.
    if let Err(err) = window.unminimize() {
        tracing::debug!(?err, "unminimize falló");
    }
    if let Err(err) = window.show() {
        tracing::warn!(?err, "no se pudo mostrar la ventana");
    }
    if let Err(err) = window.set_focus() {
        tracing::debug!(?err, "set_focus falló");
    }
}
