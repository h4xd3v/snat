//! Enumeración de monitores y geometría del escritorio virtual.

use serde::Serialize;
use snat_core::Rect;
use xcap::Monitor;

use crate::error::{CaptureError, Result};

/// Datos de un monitor conectado.
///
/// Las coordenadas son píxeles físicos del escritorio virtual, con el origen en
/// la esquina superior izquierda del monitor primario. Los monitores situados a
/// la izquierda o por encima tienen coordenadas negativas.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    /// Identificador del monitor según el sistema.
    pub id: u32,
    /// Nombre legible del dispositivo.
    pub name: String,
    /// Posición y tamaño en el escritorio virtual.
    pub bounds: Rect,
    /// Factor de escalado de Windows (1.0 = 100 %, 1.5 = 150 %).
    pub scale_factor: f32,
    /// `true` si es el monitor primario.
    pub is_primary: bool,
}

impl MonitorInfo {
    /// Lee los datos de un monitor de `xcap`.
    ///
    /// Cada descriptor se consulta por separado y puede fallar de forma
    /// independiente, por eso hay tantos `?`.
    fn from_xcap(monitor: &Monitor) -> Result<Self> {
        Ok(Self {
            id: monitor.id()?,
            name: monitor.friendly_name().or_else(|_| monitor.name())?,
            bounds: Rect::new(monitor.x()?, monitor.y()?, monitor.width()?, monitor.height()?),
            scale_factor: monitor.scale_factor()?,
            is_primary: monitor.is_primary()?,
        })
    }
}

/// Enumera los monitores junto con el manejador de `xcap` que permite capturarlos.
///
/// Es la primitiva interna: el resto del crate la usa para no tener que volver a
/// consultar el sistema entre enumerar y capturar.
///
/// # Errors
///
/// Devuelve [`CaptureError::NoMonitors`] si no hay ninguno activo, o
/// [`CaptureError::Backend`] si la consulta al sistema falla.
pub(crate) fn enumerate() -> Result<Vec<(Monitor, MonitorInfo)>> {
    let monitors = Monitor::all()?;

    let mut pairs = Vec::with_capacity(monitors.len());
    for monitor in monitors {
        match MonitorInfo::from_xcap(&monitor) {
            Ok(info) => pairs.push((monitor, info)),
            // Un monitor puede desaparecer a mitad de la enumeración (desconexión,
            // suspensión). Se omite en lugar de tumbar toda la captura.
            Err(err) => tracing::warn!(?err, "monitor descartado durante la enumeración"),
        }
    }

    if pairs.is_empty() {
        return Err(CaptureError::NoMonitors);
    }
    Ok(pairs)
}

/// Enumera todos los monitores conectados.
///
/// # Errors
///
/// Igual que [`enumerate`].
pub fn list_monitors() -> Result<Vec<MonitorInfo>> {
    Ok(enumerate()?.into_iter().map(|(_, info)| info).collect())
}

/// Devuelve el monitor primario.
///
/// # Errors
///
/// Igual que [`list_monitors`]. Si ningún monitor se declara primario se
/// devuelve el primero enumerado, porque una captura sin destino claro es peor
/// que una captura del monitor equivocado.
pub fn primary_monitor() -> Result<MonitorInfo> {
    let monitors = list_monitors()?;
    Ok(pick_primary(monitors))
}

/// Elige el monitor primario de una lista ya enumerada, que debe ser no vacía.
///
/// Consume el vector para devolver el monitor por valor sin clonarlo.
fn pick_primary(mut monitors: Vec<MonitorInfo>) -> MonitorInfo {
    let index = monitors.iter().position(|m| m.is_primary).unwrap_or(0);
    monitors.swap_remove(index)
}

/// Rectángulo que engloba a todos los monitores: el escritorio virtual.
///
/// Devuelve `None` si la lista está vacía.
#[must_use]
pub fn virtual_desktop_bounds(monitors: &[MonitorInfo]) -> Option<Rect> {
    let first = monitors.first()?;
    let mut left = first.bounds.x;
    let mut top = first.bounds.y;
    let mut right = first.bounds.right();
    let mut bottom = first.bounds.bottom();

    for monitor in &monitors[1..] {
        left = left.min(monitor.bounds.x);
        top = top.min(monitor.bounds.y);
        right = right.max(monitor.bounds.right());
        bottom = bottom.max(monitor.bounds.bottom());
    }

    Some(Rect::from_corners(left, top, right, bottom))
}

/// Primer monitor que contiene por completo la región indicada.
///
/// Se usa para la ruta rápida de captura de región: si la selección cabe en una
/// sola pantalla no hace falta componer el escritorio entero.
#[must_use]
pub fn monitor_containing<'a>(
    monitors: &'a [MonitorInfo],
    region: &Rect,
) -> Option<&'a MonitorInfo> {
    monitors
        .iter()
        .find(|m| m.bounds.intersection(region).is_some_and(|overlap| overlap == *region))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(id: u32, bounds: Rect, is_primary: bool) -> MonitorInfo {
        MonitorInfo { id, name: format!("Monitor {id}"), bounds, scale_factor: 1.0, is_primary }
    }

    /// Configuración habitual: un portátil 1080p con un monitor externo a su izquierda.
    fn dual_setup() -> Vec<MonitorInfo> {
        vec![
            monitor(1, Rect::new(0, 0, 1920, 1080), true),
            monitor(2, Rect::new(-2560, -200, 2560, 1440), false),
        ]
    }

    #[test]
    fn virtual_desktop_of_no_monitors_is_none() {
        assert_eq!(virtual_desktop_bounds(&[]), None);
    }

    #[test]
    fn virtual_desktop_of_one_monitor_is_that_monitor() {
        let single = vec![monitor(1, Rect::new(0, 0, 1920, 1080), true)];
        assert_eq!(virtual_desktop_bounds(&single), Some(Rect::new(0, 0, 1920, 1080)));
    }

    #[test]
    fn virtual_desktop_spans_monitors_with_negative_origin() {
        assert_eq!(virtual_desktop_bounds(&dual_setup()), Some(Rect::new(-2560, -200, 4480, 1440)));
    }

    #[test]
    fn pick_primary_returns_the_flagged_monitor() {
        assert_eq!(pick_primary(dual_setup()).id, 1);
    }

    #[test]
    fn pick_primary_falls_back_to_the_first_monitor() {
        let none_primary = vec![
            monitor(7, Rect::new(0, 0, 800, 600), false),
            monitor(8, Rect::new(800, 0, 800, 600), false),
        ];
        assert_eq!(pick_primary(none_primary).id, 7);
    }

    #[test]
    fn monitor_containing_finds_a_fully_enclosed_region() {
        let region = Rect::new(100, 100, 400, 300);
        assert_eq!(monitor_containing(&dual_setup(), &region).map(|m| m.id), Some(1));
    }

    #[test]
    fn monitor_containing_ignores_regions_that_straddle_two_screens() {
        let straddling = Rect::new(-100, 100, 400, 300);
        assert!(monitor_containing(&dual_setup(), &straddling).is_none());
    }

    #[test]
    fn monitor_containing_ignores_regions_outside_every_screen() {
        let far_away = Rect::new(10_000, 10_000, 100, 100);
        assert!(monitor_containing(&dual_setup(), &far_away).is_none());
    }
}
