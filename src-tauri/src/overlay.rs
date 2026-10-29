//! Overlay de selección: región (HU-02) y ventana (HU-03).
//!
//! # Por qué se congela el escritorio
//!
//! El overlay no es un cristal transparente sobre el escritorio vivo: es una
//! ventana opaca que muestra una captura del escritorio tomada un instante
//! antes. Eso resuelve tres problemas de golpe:
//!
//! 1. El propio overlay no puede salir en la imagen final.
//! 2. El recorte es instantáneo, porque sale de píxeles que ya están en memoria.
//! 3. Lo que el usuario encuadra es exactamente lo que obtiene, aunque el
//!    contenido de debajo cambie mientras elige.

use serde::Serialize;
use snat_capture::WindowInfo;
use snat_core::Rect;
use tauri::{
    AppHandle, Manager as _, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder,
};

use crate::error::{AppError, Result};
use crate::state::{AppState, PendingCapture};

/// Etiqueta de la ventana del overlay.
pub const LABEL: &str = "overlay";

/// Qué está eligiendo el usuario en el overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Arrastrar para elegir un rectángulo.
    Region,
    /// Señalar una ventana.
    Window,
}

/// Lo que el overlay necesita para dibujarse.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayContext {
    /// Modo de selección.
    pub mode: Mode,
    /// Ruta del PNG del escritorio congelado.
    pub background_path: String,
    /// Geometría del escritorio virtual, origen de las coordenadas del overlay.
    pub desktop: Rect,
    /// Ventanas resaltables, de la más al frente a la más al fondo.
    pub windows: Vec<WindowInfo>,
}

/// Congela el escritorio y abre el overlay de selección.
///
/// Debe llamarse desde el runtime asíncrono: la captura del escritorio bloquea.
///
/// `open_editor` dice qué pasa al terminar: con `true`, el recorte abre el
/// editor y trae Snat al frente; con `false`, se entrega según los ajustes.
/// Ver [`PendingCapture::open_editor`].
///
/// # Errors
///
/// Falla si el escritorio no se puede capturar, si la vista previa no se puede
/// escribir o si la ventana del overlay no se puede crear.
pub async fn open(app: &AppHandle, mode: Mode, open_editor: bool) -> Result<()> {
    // Reabrir sobre un overlay ya abierto dejaría dos ventanas capturando clics.
    if app.get_webview_window(LABEL).is_some() {
        tracing::debug!("el overlay ya estaba abierto");
        return Ok(());
    }

    // Se anota antes de nada: el overlay es quien la esconde, así que es quien
    // tiene que devolverla. Ver [`close`].
    let was_visible = hide_main_window(app);
    app.state::<AppState>().remember_main_visible(was_visible);

    // No se congela el escritorio hasta que la ventana haya salido de la
    // pantalla de verdad; si no, Snat aparecería dentro del fondo congelado y
    // ahí se queda para siempre. Ver [`crate::flow::wait_until_hidden`].
    if was_visible {
        crate::flow::wait_until_hidden(app).await;
    }

    let include_cursor = app.state::<AppState>().config().capture.include_cursor;

    let frozen = tauri::async_runtime::spawn_blocking(move || {
        // El puntero se lee antes de congelar, por lo mismo que en `flow`: así
        // queda donde estaba al abrir el overlay. No se compone aquí; ver
        // [`PendingCapture::cursor`].
        let cursor = if include_cursor { crate::flow::read_cursor() } else { None };

        let desktop = snat_capture::capture_all_monitors()?;
        // Enumerar aquí y no en el frontend congela también el z-order: la
        // ventana que el usuario ve al frente es la que Snat resaltará.
        let windows = match mode {
            Mode::Window => snat_capture::list_windows().unwrap_or_default(),
            Mode::Region => Vec::new(),
        };
        Ok::<_, snat_capture::CaptureError>(PendingCapture {
            desktop,
            windows,
            cursor,
            open_editor,
        })
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })??;

    let bounds = frozen.desktop.bounds();
    let background = crate::preview::write(&frozen.desktop)?;

    let context = OverlayContext {
        mode,
        background_path: background.display().to_string(),
        desktop: bounds,
        windows: frozen.windows.clone(),
    };

    app.state::<AppState>().set_pending(frozen);

    if let Err(err) = build_window(app, &context, bounds) {
        // Sin ventana no hay selección posible; soltar el escritorio congelado
        // evita que el siguiente recorte use una imagen obsoleta.
        app.state::<AppState>().take_pending();
        return Err(err);
    }

    Ok(())
}

/// Crea la ventana del overlay cubriendo el escritorio virtual completo.
fn build_window(app: &AppHandle, context: &OverlayContext, bounds: Rect) -> Result<()> {
    let payload =
        serde_json::to_string(context).map_err(|err| AppError::Task { reason: err.to_string() })?;

    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("overlay.html".into()))
        .title("Selección de Snat")
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        // Sin sombra (incidencia 0008). En Windows, una ventana sin decoración
        // **con** sombra —que es lo que Tauri pone por defecto— lleva un marco
        // invisible por el que Windows atiende el ratón como si fuera un borde
        // para redimensionar: en esa franja, pegada al lado izquierdo, el
        // puntero «se escapaba» del overlay y no se podía empezar a seleccionar.
        // La ventana del lápiz ya lo quitaba por otro motivo; aquí es por este.
        .shadow(false)
        // El overlay es de pantalla completa por definición; el gestor de
        // ventanas no debe reposicionarlo ni centrarlo.
        .position(f64::from(bounds.x), f64::from(bounds.y))
        .inner_size(f64::from(bounds.width), f64::from(bounds.height))
        .visible(false)
        // El contexto viaja como variable global inyectada antes de que cargue
        // el script: el overlay debe poder pintarse en su primer fotograma, sin
        // esperar un viaje de ida y vuelta por IPC.
        .initialization_script(format!("globalThis.__SNAT_OVERLAY__ = {payload};"))
        .build()?;

    // Posición y tamaño otra vez, ya en píxeles físicos: el constructor los
    // interpreta como lógicos y en pantallas con escalado el overlay quedaría
    // corto por el factor de DPI.
    window.set_position(PhysicalPosition::new(bounds.x, bounds.y))?;
    window.set_size(PhysicalSize::new(bounds.width, bounds.height))?;
    window.show()?;
    window.set_focus()?;

    tracing::info!(?bounds, mode = ?context.mode, "overlay abierto");
    Ok(())
}

/// Cierra el overlay y suelta el escritorio congelado.
///
/// Es idempotente: cerrar un overlay ya cerrado no es un error.
pub fn close(app: &AppHandle) {
    app.state::<AppState>().take_pending();

    if let Some(window) = app.get_webview_window(LABEL)
        && let Err(err) = window.close()
    {
        tracing::warn!(?err, "no se pudo cerrar el overlay");
    }

    // Y se devuelve la ventana principal si estaba a la vista.
    //
    // Sin esto, recortar una región la dejaba escondida para siempre: Snat
    // seguía corriendo en la bandeja, pero desde fuera parecía que el programa
    // se había cerrado solo. Era el defecto que más asustaba de los cinco.
    crate::flow::restore_main_window(app, app.state::<AppState>().take_main_visible());
}

/// Oculta la ventana principal si estaba visible. Devuelve si lo estaba.
fn hide_main_window(app: &AppHandle) -> bool {
    let Some(window) = app.get_webview_window("main") else { return false };

    let visible = window.is_visible().unwrap_or(false);
    if visible && let Err(err) = window.hide() {
        tracing::warn!(?err, "no se pudo ocultar la ventana antes del overlay");
    }
    visible
}
