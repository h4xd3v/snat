//! Enumeración y captura de ventanas (HU-03).

use serde::Serialize;
use snat_core::Rect;
use xcap::Window;

use crate::error::{CaptureError, Result};
use crate::screenshot::{CaptureSource, Screenshot};

/// Una ventana visible del escritorio.
///
/// La lista llega ordenada de la más al frente a la más al fondo, que es el
/// orden en que hay que buscar cuál está bajo el cursor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    /// Identificador de la ventana según el sistema.
    pub id: u32,
    /// Nombre de la aplicación propietaria.
    pub app_name: String,
    /// Título de la ventana.
    pub title: String,
    /// Posición y tamaño en el escritorio virtual.
    pub bounds: Rect,
}

impl WindowInfo {
    /// Etiqueta legible: el título, o el nombre de la aplicación si no lo tiene.
    ///
    /// Muchas ventanas de utilidad tienen título vacío; mostrar la cadena vacía
    /// en el resaltado del overlay no le diría nada al usuario.
    #[must_use]
    pub fn label(&self) -> &str {
        if self.title.trim().is_empty() { &self.app_name } else { &self.title }
    }

    /// Lee los datos de una ventana de `xcap`.
    fn from_xcap(window: &Window) -> Result<Self> {
        Ok(Self {
            id: window.id()?,
            app_name: window.app_name()?,
            title: window.title()?,
            bounds: Rect::new(window.x()?, window.y()?, window.width()?, window.height()?),
        })
    }
}

/// Ventanas candidatas a ser capturadas, de la más al frente a la más al fondo.
///
/// Es la primitiva interna: conserva el manejador de `xcap` para poder capturar
/// sin volver a consultar el sistema.
fn enumerate() -> Result<Vec<(Window, WindowInfo)>> {
    // `Window::all()` ordena por coordenada z ascendente (fondo primero).
    let mut windows = Window::all()?;
    windows.reverse();

    let mut visible = Vec::with_capacity(windows.len());
    for window in windows {
        // Una ventana minimizada tiene geometría obsoleta y su captura sale en
        // blanco; no es un candidato válido para el resaltado.
        if window.is_minimized().unwrap_or(false) {
            continue;
        }

        match WindowInfo::from_xcap(&window) {
            Ok(info) if !info.bounds.is_empty() => visible.push((window, info)),
            // Ventanas de 0 px: elementos ocultos que el sistema sigue listando.
            Ok(_) => {}
            // Una ventana puede cerrarse a mitad de la enumeración.
            Err(err) => tracing::debug!(?err, "ventana descartada durante la enumeración"),
        }
    }

    Ok(visible)
}

/// Enumera las ventanas visibles, de la más al frente a la más al fondo.
///
/// # Errors
///
/// Devuelve [`CaptureError::Backend`] si el sistema rechaza la enumeración.
pub fn list_windows() -> Result<Vec<WindowInfo>> {
    Ok(enumerate()?.into_iter().map(|(_, info)| info).collect())
}

/// Captura una ventana concreta por su identificador (HU-03).
///
/// # Errors
///
/// Devuelve [`CaptureError::WindowNotFound`] si la ventana se cerró entre la
/// enumeración y la captura.
pub fn capture_window(id: u32) -> Result<Screenshot> {
    let windows = enumerate()?;
    let (handle, info) = windows
        .iter()
        .find(|(_, info)| info.id == id)
        .ok_or(CaptureError::WindowNotFound { id })?;

    let image = handle.capture_image()?;
    tracing::debug!(
        window = %info.label(),
        width = image.width(),
        height = image.height(),
        "ventana capturada"
    );

    Ok(Screenshot::new(
        image,
        info.bounds,
        CaptureSource::Window { id: info.id, app: info.app_name.clone() },
    ))
}

/// Ventana más al frente que contiene el punto indicado.
///
/// Como la lista viene de delante hacia atrás, la primera coincidencia es la que
/// el usuario ve bajo el cursor.
#[must_use]
pub fn window_at(windows: &[WindowInfo], x: i32, y: i32) -> Option<&WindowInfo> {
    windows.iter().find(|w| w.bounds.contains(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: u32, title: &str, bounds: Rect) -> WindowInfo {
        WindowInfo { id, app_name: "Firefox".to_owned(), title: title.to_owned(), bounds }
    }

    /// Dos ventanas solapadas: la 1 está encima de la 2.
    fn stacked() -> Vec<WindowInfo> {
        vec![
            window(1, "Encima", Rect::new(100, 100, 400, 300)),
            window(2, "Debajo", Rect::new(0, 0, 800, 600)),
        ]
    }

    #[test]
    fn label_uses_the_title_when_present() {
        assert_eq!(window(1, "Documento", Rect::new(0, 0, 10, 10)).label(), "Documento");
    }

    #[test]
    fn label_falls_back_to_the_app_name() {
        assert_eq!(window(1, "   ", Rect::new(0, 0, 10, 10)).label(), "Firefox");
    }

    #[test]
    fn window_at_returns_the_frontmost_window() {
        assert_eq!(window_at(&stacked(), 200, 200).map(|w| w.id), Some(1));
    }

    #[test]
    fn window_at_falls_through_to_the_window_below() {
        // (50, 50) queda fuera de la ventana 1 pero dentro de la 2.
        assert_eq!(window_at(&stacked(), 50, 50).map(|w| w.id), Some(2));
    }

    #[test]
    fn window_at_returns_none_outside_every_window() {
        assert!(window_at(&stacked(), 5_000, 5_000).is_none());
    }

    #[test]
    #[ignore = "necesita una sesión interactiva con ventanas abiertas"]
    fn enumeration_finds_at_least_one_window() {
        assert!(!list_windows().unwrap().is_empty());
    }

    #[test]
    #[ignore = "necesita una sesión interactiva con ventanas abiertas"]
    fn the_frontmost_window_can_be_captured() {
        let windows = list_windows().unwrap();
        let front = windows.first().expect("debe haber al menos una ventana");

        let shot = capture_window(front.id).unwrap();
        assert!(shot.width() > 0 && shot.height() > 0);
    }
}
