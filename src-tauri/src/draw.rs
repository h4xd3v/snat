//! Dibujar en vivo sobre la pantalla mientras se graba (HU-13).
//!
//! # Por qué son dos ventanas y no una
//!
//! El criterio de la historia es que dibujar **no bloquee el uso del resto del
//! escritorio**. Una ventana transparente a pantalla completa que recibe el
//! ratón lo bloquea entero: mientras esté ahí no se puede pulsar nada de lo que
//! hay debajo, que es justo lo que se está enseñando en el vídeo.
//!
//! La solución es dejarla pasar los clics —`set_ignore_cursor_events`— y
//! encenderla solo mientras se dibuja. Pero entonces sus propios botones también
//! dejarían de responder, así que los mandos viven en una **segunda ventana
//! pequeña**, que nunca pasa los clics y desde la que se enciende y se apaga el
//! lápiz.
//!
//! # Por qué sale en el vídeo
//!
//! No hay que hacer nada especial: la grabación captura el monitor con Windows
//! Graphics Capture, y estas ventanas están en el monitor. Lo que se ve es lo
//! que se graba.

use serde::Serialize;
use snat_core::Rect;
use tauri::{
    AppHandle, Manager as _, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder,
};

use crate::error::{AppError, Result};

/// Etiqueta de la ventana donde se dibuja.
pub const CANVAS: &str = "draw-canvas";

/// Etiqueta de la ventana de mandos.
pub const TOOLS: &str = "draw-tools";

/// Alto de la barra de mandos, en píxeles lógicos.
const TOOLS_HEIGHT: u32 = 56;

/// Ancho de la barra de mandos, en píxeles lógicos.
const TOOLS_WIDTH: u32 = 460;

/// Lo que cada ventana necesita saber al abrirse.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DrawContext {
    /// `canvas` o `tools`; una misma página sirve a las dos.
    role: &'static str,
    /// Geometría del escritorio virtual, origen de las coordenadas.
    desktop: Rect,
}

/// Abre el lápiz de pantalla (HU-13).
///
/// Es idempotente: pedirlo dos veces no abre dos lápices.
///
/// # Errors
///
/// Falla si no se puede leer la geometría del escritorio o crear las ventanas.
pub fn open(app: &AppHandle) -> Result<()> {
    if app.get_webview_window(CANVAS).is_some() {
        tracing::debug!("el lápiz de pantalla ya estaba abierto");
        return Ok(());
    }

    let monitors = snat_capture::list_monitors()?;
    let desktop = snat_capture::virtual_desktop_bounds(&monitors)
        .ok_or(AppError::WrongState { action: "dibujar sin ningún monitor" })?;

    build(app, CANVAS, "canvas", desktop, canvas_bounds(desktop))?;
    build(app, TOOLS, "tools", desktop, tools_bounds(desktop))?;

    // De partida pasa los clics: el lápiz se enciende desde los mandos. Abrirlo
    // capturando el ratón dejaría el escritorio muerto sin que nadie lo pidiera.
    set_drawing(app, false)?;

    tracing::info!(?desktop, "lápiz de pantalla abierto");
    Ok(())
}

/// Cierra el lápiz de pantalla. Es idempotente.
pub fn close(app: &AppHandle) {
    for label in [CANVAS, TOOLS] {
        if let Some(window) = app.get_webview_window(label)
            && let Err(err) = window.close()
        {
            tracing::warn!(?err, label, "no se pudo cerrar la ventana del lápiz");
        }
    }
}

/// Enciende o apaga el lápiz.
///
/// Apagado, la ventana del trazo deja pasar los clics y el escritorio se puede
/// usar con normalidad; lo dibujado sigue viéndose hasta que se desvanezca.
///
/// # Errors
///
/// Falla si el sistema rechaza cambiar el modo de la ventana.
pub fn set_drawing(app: &AppHandle, drawing: bool) -> Result<()> {
    let Some(window) = app.get_webview_window(CANVAS) else {
        return Err(AppError::WrongState { action: "encender el lápiz sin abrirlo" });
    };

    window.set_ignore_cursor_events(!drawing)?;
    tracing::debug!(drawing, "lápiz de pantalla conmutado");
    Ok(())
}

/// La ventana del trazo cubre el escritorio virtual entero.
const fn canvas_bounds(desktop: Rect) -> Rect {
    desktop
}

/// Los mandos van centrados abajo, que es donde menos tapan.
fn tools_bounds(desktop: Rect) -> Rect {
    let x = desktop.x + (desktop.width.saturating_sub(TOOLS_WIDTH) / 2) as i32;
    // Un poco por encima del borde: pegados abajo del todo se solapan con la
    // barra de tareas.
    let y = desktop.y + desktop.height.saturating_sub(TOOLS_HEIGHT + 72) as i32;

    Rect::new(x, y, TOOLS_WIDTH, TOOLS_HEIGHT)
}

/// Crea una de las dos ventanas.
fn build(
    app: &AppHandle,
    label: &str,
    role: &'static str,
    desktop: Rect,
    bounds: Rect,
) -> Result<()> {
    let payload = serde_json::to_string(&DrawContext { role, desktop })
        .map_err(|err| AppError::Task { reason: err.to_string() })?;

    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App("draw.html".into()))
        .title("Lápiz de pantalla de Snat")
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        // Sin esto la ventana pinta un fondo opaco y taparía la pantalla en vez
        // de dejarla ver.
        .transparent(true)
        .shadow(false)
        .position(f64::from(bounds.x), f64::from(bounds.y))
        .inner_size(f64::from(bounds.width), f64::from(bounds.height))
        .visible(false)
        .initialization_script(format!("globalThis.__SNAT_DRAW__ = {payload};"))
        .build()?;

    // Otra vez en píxeles físicos: el constructor los toma como lógicos y con
    // escalado de Windows la ventana quedaría corta.
    window.set_position(PhysicalPosition::new(bounds.x, bounds.y))?;
    window.set_size(PhysicalSize::new(bounds.width, bounds.height))?;
    window.show()?;

    // El foco va a los mandos: la ventana del trazo no tiene nada que enfocar y
    // robarlo dejaría al usuario escribiendo en el vacío.
    if role == "tools" {
        window.set_focus()?;
    }

    tracing::debug!(label, ?bounds, "ventana del lápiz creada");
    Ok(())
}
