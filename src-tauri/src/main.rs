//! Punto de entrada de Snat.
//!
//! En release se compila como aplicación de ventanas para que no aparezca una
//! consola detrás de la interfaz; en debug la consola se conserva porque ahí van
//! las trazas.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod commands;
mod diagnostico;
mod draw;
mod error;
mod events;
mod export;
mod flow;
mod hotkeys;
mod import;
mod library;
mod logos;
mod overlay;
mod preview;
mod share;
mod sonda;
mod state;
mod tray;
mod upload;

use tauri::Manager as _;
use tracing_subscriber::EnvFilter;

use crate::state::AppState;

/// El identificador de ventana que este proceso viene a probar, si es que viene
/// a eso (incidencia 0001).
///
/// Se lee de los argumentos a mano en vez de con un analizador: es una única
/// bandera interna, que Snat se pasa a sí mismo y nadie más escribe.
fn ventana_a_probar() -> Option<u32> {
    let mut args = std::env::args().skip(1);
    let bandera = args.next()?;
    if bandera != sonda::FLAG {
        return None;
    }
    args.next()?.parse().ok()
}

fn main() {
    // Antes que nada: ¿me estoy llamando a mí mismo para probar una ventana?
    //
    // Va lo primero y sin inicializar nada —ni trazas, ni ventana, ni bandeja—
    // porque este proceso existe para una sola cosa y puede morir haciéndola.
    // Arrancar la aplicación entera para eso costaría segundos y dejaría un
    // icono de bandeja parpadeando en cada comprobación. Ver `sonda`.
    if let Some(id) = ventana_a_probar() {
        std::process::exit(sonda::probar_y_salir(id));
    }

    init_tracing();

    if let Err(err) = preview::purge_stale() {
        tracing::warn!(?err, "no se pudieron limpiar las vistas previas anteriores");
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    hotkeys::on_shortcut(app, shortcut, event.state());
                })
                .build(),
        )
        .setup(|app| {
            let handle = app.handle();

            app.manage(AppState::load());
            app.manage(hotkeys::Registry::default());

            // El WebView solo puede leer lo que este ámbito permita, y la
            // carpeta se declara **aquí** y no en `tauri.conf.json` a propósito.
            //
            // Estaba puesta allí como `$APPDATA/snat/miniaturas/**`, y en Tauri
            // v2 `$APPDATA` ya es la carpeta **de la aplicación**
            // (`%APPDATA%\app.snat.desktop`), no `%APPDATA%`. Las miniaturas se
            // escriben en `%APPDATA%\snat\miniaturas`, así que el ámbito
            // apuntaba a una carpeta que no existe y la galería salía sin
            // imágenes.
            //
            // Pidiéndola desde `snat_core::paths`, que es quien decide dónde se
            // escriben, las dos no pueden volver a separarse.
            if let Err(err) = allow_asset_folders(handle) {
                tracing::warn!(?err, "la interfaz no podrá mostrar miniaturas ni logos");
            }

            library::install(handle);
            tray::install(handle)?;

            // Un atajo ocupado por otra aplicación no debe impedir el arranque:
            // `reload` ya los omite uno a uno y deja constancia en el log.
            if let Err(err) = hotkeys::reload(handle) {
                tracing::warn!(?err, "no se pudieron registrar los atajos globales");
            }

            if app.state::<AppState>().config().start_minimized
                && let Some(window) = app.get_webview_window("main")
                && let Err(err) = window.hide()
            {
                tracing::warn!(?err, "no se pudo arrancar minimizado en la bandeja");
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_monitors,
            commands::list_windows,
            commands::capture_screen,
            commands::capture_desktop,
            commands::start_region_capture,
            commands::start_window_capture,
            commands::finish_region_capture,
            commands::finish_window_capture,
            commands::capture_scrolling,
            commands::start_panorama,
            commands::panorama_step,
            commands::panorama_undo,
            commands::finish_panorama,
            commands::cancel_panorama,
            commands::simplify_capture,
            commands::heal_capture,
            commands::export_webm,
            commands::trim_recording,
            commands::open_screen_draw,
            commands::close_screen_draw,
            commands::set_screen_drawing,
            commands::share_destinations,
            commands::send_to,
            commands::combine_captures,
            commands::build_slideshow,
            commands::edit_capture,
            commands::cameras,
            commands::upload_target,
            commands::upload_capture,
            commands::stage_video,
            commands::start_narration,
            commands::stop_narration,
            commands::cancel_narration,
            commands::composition_templates,
            commands::apply_template,
            commands::cancel_overlay,
            commands::cancel_countdown,
            commands::run_capture,
            commands::run_preset,
            commands::get_config,
            commands::save_config,
            commands::export_edited,
            commands::search_library,
            commands::count_library,
            commands::list_tags,
            commands::set_favorite,
            commands::add_tag,
            commands::remove_tag,
            commands::save_edits,
            commands::discard_edits,
            commands::forget_capture,
            commands::forget_captures,
            commands::list_albums,
            commands::create_album,
            commands::rename_album,
            commands::delete_album,
            commands::add_to_album,
            commands::remove_from_album,
            commands::import_images,
            commands::scan_capture_folder,
            commands::list_logos,
            commands::add_logo,
            commands::remove_logo,
            commands::export_pdf,
            commands::recognize_text,
            commands::ocr_available,
            commands::start_recording,
            commands::pause_recording,
            commands::resume_recording,
            commands::stop_recording,
            commands::recording_status,
            commands::export_gif,
            commands::encoder_ready,
            commands::open_path,
            commands::reveal_in_explorer,
        ])
        .on_window_event(|window, event| {
            // Cerrar la ventana principal esconde Snat en la bandeja en vez de
            // salir: es una herramienta residente, no un documento.
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && window.label() == "main"
            {
                api.prevent_close();
                if let Err(err) = window.hide() {
                    tracing::warn!(?err, "no se pudo ocultar la ventana al cerrarla");
                }
            }
        })
        .run(tauri::generate_context!())
        .unwrap_or_else(|err| {
            // Si Tauri no arranca no hay interfaz donde mostrar el fallo, así que
            // la traza en consola y el código de salida son todo lo que queda.
            tracing::error!(?err, "Snat no pudo arrancar");
            std::process::exit(1);
        });
}

/// Permite al WebView leer las carpetas cuyas imágenes enseña la interfaz.
///
/// # Por qué no basta con `tauri.conf.json`
///
/// El ámbito del protocolo `asset:` admite variables como `$APPDATA`, pero en
/// Tauri v2 esa apunta a la carpeta **de la aplicación**, no a `%APPDATA%`. Las
/// miniaturas las escribe `snat_core::paths::thumbnails_dir`, que usa otra
/// convención, y las dos rutas se separaron sin que nada avisara: la galería
/// dejó de enseñar imágenes y no había error por ninguna parte, porque el
/// WebView se limita a no cargarlas.
///
/// Declarándolas en código, las rutas salen de un único sitio.
///
/// # Toda carpeta que la interfaz enseñe tiene que estar aquí
///
/// Y es fácil olvidarlo, porque **no falla**: no hay excepción, ni error en la
/// consola, ni nada en el registro. La imagen simplemente no aparece.
///
/// Pasó dos veces. Primero con las miniaturas, que es lo que motivó esta
/// función. Y otra vez con los logos de la marca de agua (HU-32): se añadió la
/// carpeta nueva y no se añadió aquí, así que los ajustes enseñaban el icono de
/// imagen rota con el nombre del archivo al lado.
///
/// # Errors
///
/// Devuelve el error del núcleo si no se puede resolver el perfil del usuario.
fn allow_asset_folders(app: &tauri::AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    use tauri::Manager;

    for dir in [snat_core::paths::thumbnails_dir()?, snat_core::paths::logos_dir()?] {
        snat_core::paths::ensure_dir(&dir)?;
        app.asset_protocol_scope().allow_directory(&dir, true)?;
        tracing::debug!(ruta = %dir.display(), "carpeta visible para la interfaz");
    }

    Ok(())
}

/// Configura las trazas y el rastro de los cierres inesperados.
///
/// `RUST_LOG` manda sobre el filtro; si no está, se usa `info` para Snat.
///
/// # Por qué también a un archivo
///
/// Snat se compila como aplicación de ventana, así que no tiene consola: abierto
/// con doble clic, todo lo que se escribía por `stdout` se perdía. Y con
/// `panic = "abort"` un cierre no dejaba ni una pista de qué estaba haciendo.
/// Ver [`diagnostico`].
fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("snat=info,snat_capture=info,snat_core=info"));

    tracing_subscriber::fmt().with_env_filter(filter).with_target(true).init();

    diagnostico::install_panic_hook();
    diagnostico::purge_old();
    diagnostico::note_start();
}
