//! Operaciones de captura sobre monitores, escritorio virtual y regiones.

use image::{RgbaImage, imageops};
use snat_core::Rect;
use xcap::Monitor;

use crate::error::{CaptureError, Result};
use crate::monitor::{self, MonitorInfo};
use crate::screenshot::{CaptureSource, Screenshot};

/// Captura el monitor primario (HU-01).
///
/// # Errors
///
/// Devuelve [`CaptureError::NoMonitors`] si no hay pantallas activas o
/// [`CaptureError::Backend`] si Windows Graphics Capture falla.
pub fn capture_primary() -> Result<Screenshot> {
    let monitors = monitor::enumerate()?;
    let index = monitors.iter().position(|(_, info)| info.is_primary).unwrap_or(0);
    let (handle, info) = &monitors[index];
    capture_one(handle, info)
}

/// Captura un monitor concreto por su identificador (HU-01, multi-monitor).
///
/// # Errors
///
/// Devuelve [`CaptureError::MonitorNotFound`] si el monitor ya no está conectado.
pub fn capture_monitor(id: u32) -> Result<Screenshot> {
    let monitors = monitor::enumerate()?;
    let (handle, info) = monitors
        .iter()
        .find(|(_, info)| info.id == id)
        .ok_or(CaptureError::MonitorNotFound { id })?;
    capture_one(handle, info)
}

/// Captura un único monitor ya localizado.
fn capture_one(handle: &Monitor, info: &MonitorInfo) -> Result<Screenshot> {
    let image = handle.capture_image()?;
    tracing::debug!(
        monitor = %info.name,
        width = image.width(),
        height = image.height(),
        "monitor capturado"
    );

    Ok(Screenshot::new(
        image,
        info.bounds,
        CaptureSource::Monitor { id: info.id, name: info.name.clone() },
    ))
}

/// Captura todos los monitores compuestos en una sola imagen del escritorio virtual.
///
/// Cada monitor se coloca en el lienzo según su posición real, de modo que la
/// imagen resultante conserva la disposición física de las pantallas. Las zonas
/// del lienzo que ningún monitor cubre (disposiciones en L o en escalera) quedan
/// transparentes.
///
/// # Errors
///
/// Igual que [`capture_primary`].
pub fn capture_all_monitors() -> Result<Screenshot> {
    let monitors = monitor::enumerate()?;

    // Con una sola pantalla no hay nada que componer y el lienzo sobra.
    if let [(handle, info)] = monitors.as_slice() {
        return capture_one(handle, info);
    }

    let infos: Vec<MonitorInfo> = monitors.iter().map(|(_, info)| info.clone()).collect();
    let desktop = monitor::virtual_desktop_bounds(&infos).ok_or(CaptureError::NoMonitors)?;

    let mut canvas = RgbaImage::new(desktop.width, desktop.height);
    for (handle, info) in &monitors {
        match handle.capture_image() {
            Ok(image) => {
                let dx = i64::from(info.bounds.x - desktop.x);
                let dy = i64::from(info.bounds.y - desktop.y);
                imageops::replace(&mut canvas, &image, dx, dy);
            }
            // Perder un monitor no debe invalidar la captura de los demás; su
            // zona queda transparente y el usuario ve qué faltó.
            Err(err) => {
                tracing::warn!(monitor = %info.name, ?err, "no se pudo capturar el monitor")
            }
        }
    }

    Ok(Screenshot::new(canvas, desktop, CaptureSource::VirtualDesktop))
}

/// Captura una región arbitraria del escritorio virtual (HU-02).
///
/// Si la región cabe entera en un monitor se captura solo ese monitor; si cruza
/// varias pantallas se compone el escritorio y se recorta.
///
/// # Errors
///
/// Devuelve [`CaptureError::EmptyRegion`] si la región no tiene superficie y
/// [`CaptureError::RegionOutsideDesktop`] si no toca ninguna pantalla.
pub fn capture_region(region: Rect) -> Result<Screenshot> {
    if region.is_empty() {
        return Err(CaptureError::EmptyRegion);
    }

    let monitors = monitor::enumerate()?;
    let infos: Vec<MonitorInfo> = monitors.iter().map(|(_, info)| info.clone()).collect();

    if let Some(info) = monitor::monitor_containing(&infos, &region) {
        let handle = monitors
            .iter()
            .find(|(_, candidate)| candidate.id == info.id)
            .map(|(handle, _)| handle)
            .ok_or(CaptureError::MonitorNotFound { id: info.id })?;

        let local = region.relative_to(&info.bounds);
        // `relative_to` sobre una región contenida siempre da coordenadas no negativas.
        let image = handle.capture_region(
            local.x.unsigned_abs(),
            local.y.unsigned_abs(),
            local.width,
            local.height,
        )?;
        return Ok(Screenshot::new(image, region, CaptureSource::Region));
    }

    let desktop = capture_all_monitors()?;
    crop_to(&desktop, region)
}

/// Recorta una captura ya tomada a una región del escritorio virtual.
///
/// Es la segunda mitad del flujo del overlay de selección (HU-02): primero se
/// congela el escritorio, luego el usuario elige, y el recorte sale de esa
/// imagen ya capturada. Así el propio overlay nunca aparece en el resultado.
///
/// La región se recorta a la parte visible: pedir más de lo que hay devuelve lo
/// que hay, no un error.
///
/// # Errors
///
/// Devuelve [`CaptureError::EmptyRegion`] si la región no tiene superficie y
/// [`CaptureError::RegionOutsideDesktop`] si no se solapa con la captura.
pub fn crop_to(source: &Screenshot, region: Rect) -> Result<Screenshot> {
    if region.is_empty() {
        return Err(CaptureError::EmptyRegion);
    }

    let visible = source
        .bounds()
        .intersection(&region)
        .ok_or(CaptureError::RegionOutsideDesktop { region })?;

    let local = visible.relative_to(&source.bounds());
    let cropped = imageops::crop_imm(
        source.image(),
        local.x.unsigned_abs(),
        local.y.unsigned_abs(),
        local.width,
        local.height,
    )
    .to_image();

    Ok(Screenshot::new(cropped, visible, CaptureSource::Region))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Escritorio virtual sintético de 400×200 con origen negativo.
    fn fake_desktop() -> Screenshot {
        let mut image = RgbaImage::new(400, 200);
        // Marca el píxel (150, 50) del lienzo para poder localizarlo tras el recorte.
        image.put_pixel(150, 50, image::Rgba([230, 57, 70, 255]));
        Screenshot::new(image, Rect::new(-200, -100, 400, 200), CaptureSource::VirtualDesktop)
    }

    #[test]
    fn crop_returns_the_requested_size() {
        let cropped = crop_to(&fake_desktop(), Rect::new(-100, -50, 120, 80)).unwrap();
        assert_eq!((cropped.width(), cropped.height()), (120, 80));
    }

    #[test]
    fn crop_preserves_desktop_coordinates_in_bounds() {
        let cropped = crop_to(&fake_desktop(), Rect::new(-100, -50, 120, 80)).unwrap();
        assert_eq!(cropped.bounds(), Rect::new(-100, -50, 120, 80));
    }

    #[test]
    fn crop_extracts_the_expected_pixels() {
        // El píxel marcado está en (150, 50) del lienzo, es decir (-50, -50) del escritorio.
        let cropped = crop_to(&fake_desktop(), Rect::new(-50, -50, 10, 10)).unwrap();
        assert_eq!(*cropped.image().get_pixel(0, 0), image::Rgba([230, 57, 70, 255]));
    }

    #[test]
    fn crop_clips_a_region_that_overflows_the_desktop() {
        // Pide 200 px de ancho pero solo quedan 100 hasta el borde derecho.
        let cropped = crop_to(&fake_desktop(), Rect::new(100, 0, 200, 50)).unwrap();
        assert_eq!(cropped.width(), 100);
    }

    #[test]
    fn crop_rejects_a_region_outside_the_desktop() {
        let err = crop_to(&fake_desktop(), Rect::new(5_000, 5_000, 10, 10)).unwrap_err();
        assert!(matches!(err, CaptureError::RegionOutsideDesktop { .. }));
    }

    #[test]
    fn crop_rejects_an_empty_region() {
        let err = crop_to(&fake_desktop(), Rect::new(0, 0, 100, 0)).unwrap_err();
        assert!(matches!(err, CaptureError::EmptyRegion));
    }

    #[test]
    fn crop_marks_the_result_as_a_region() {
        let cropped = crop_to(&fake_desktop(), Rect::new(0, 0, 50, 50)).unwrap();
        assert_eq!(*cropped.source(), CaptureSource::Region);
    }

    #[test]
    fn capture_region_rejects_an_empty_selection() {
        let err = capture_region(Rect::new(0, 0, 0, 100)).unwrap_err();
        assert!(matches!(err, CaptureError::EmptyRegion));
    }

    // --- Pruebas que necesitan una pantalla real ---
    //
    // No se ejecutan por defecto porque dependen del hardware y de una sesión
    // interactiva de Windows. Lánzalas con `cargo test -- --ignored`.

    #[test]
    #[ignore = "necesita un monitor físico y sesión interactiva"]
    fn capture_primary_returns_a_non_empty_image() {
        let shot = capture_primary().unwrap();
        assert!(shot.width() > 0 && shot.height() > 0);
    }

    #[test]
    #[ignore = "necesita un monitor físico y sesión interactiva"]
    fn capture_region_returns_the_requested_size() {
        let shot = capture_region(Rect::new(0, 0, 100, 100)).unwrap();
        assert_eq!((shot.width(), shot.height()), (100, 100));
    }

    #[test]
    #[ignore = "necesita un monitor físico y sesión interactiva"]
    fn capture_all_monitors_covers_the_virtual_desktop() {
        let monitors = monitor::list_monitors().unwrap();
        let desktop = monitor::virtual_desktop_bounds(&monitors).unwrap();
        let shot = capture_all_monitors().unwrap();

        assert_eq!(shot.bounds(), desktop);
    }
}
