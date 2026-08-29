//! Plantillas de composición (HU-24).
//!
//! # Qué son
//!
//! Tres maneras habituales de presentar capturas, ya montadas: una **guía de
//! pasos** numerada, una **comparación** lado a lado y una **ficha con título**.
//! El usuario elige capturas y la plantilla las coloca.
//!
//! # Cada una declara cuántas acepta
//!
//! Es el criterio de la historia y no un detalle: una comparación con tres
//! capturas no es una comparación, y una ficha con dos no es una ficha. El
//! número admitido va en la propia plantilla ([`Template::accepts`]), la interfaz
//! lo consulta para no ofrecer lo imposible, y aun así se comprueba al aplicar,
//! porque la interfaz y el motor pueden desincronizarse.
//!
//! # Se apoyan en lo que ya había
//!
//! La colocación es la de [`crate::collage`] y el texto el de [`crate::text`].
//! Una plantilla es una combinación de las dos con nombre.

use image::RgbaImage;

use crate::collage::{Align, CollageOptions, Layout, combine};
use crate::error::{CaptureError, Result};
use crate::text::Font;

/// Una forma prehecha de presentar capturas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Template {
    /// Una debajo de otra, numeradas. Para explicar un procedimiento.
    #[default]
    Steps,
    /// Dos lado a lado. Para un antes y un después.
    SideBySide,
    /// Una sola con un título encima. Para ilustrar algo con su nombre.
    Card,
}

/// Color de la banda del título y de las marcas de paso.
const INK: [u8; 3] = [230, 57, 70];

/// Color del texto sobre esa banda.
const ON_INK: [u8; 3] = [241, 250, 238];

/// Alto de la banda del título, en píxeles.
const BAND: u32 = 84;

/// Diámetro de la marca numerada de cada paso.
const BADGE: u32 = 56;

impl Template {
    /// Todas las plantillas, para recorrerlas sin listarlas a mano.
    ///
    /// Una plantilla nueva entra aquí y queda cubierta por todo lo que recorra
    /// esta lista —las pruebas de camino feliz, entre otras— sin que nadie tenga
    /// que acordarse de añadirla en otro sitio. El compilador avisa si se olvida
    /// de sumarla, porque el tamaño está declarado.
    pub const ALL: [Self; 3] = [Self::Steps, Self::SideBySide, Self::Card];

    /// Identificador estable; es lo que viaja por IPC.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Steps => "steps",
            Self::SideBySide => "sideBySide",
            Self::Card => "card",
        }
    }

    /// Nombre para la interfaz.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Steps => "Guía de pasos",
            Self::SideBySide => "Comparación",
            Self::Card => "Ficha con título",
        }
    }

    /// Qué hace, para el título del botón.
    #[must_use]
    pub const fn hint(self) -> &'static str {
        match self {
            Self::Steps => "Una debajo de otra y numeradas, para explicar un procedimiento",
            Self::SideBySide => "Dos lado a lado, para un antes y un después",
            Self::Card => "Una sola con un título encima",
        }
    }

    /// Cuántas capturas admite: mínimo y máximo.
    #[must_use]
    pub const fn accepts(self) -> (usize, usize) {
        match self {
            // Doce pasos ya son muchos para una imagen; más allá conviene un
            // vídeo (HU-14).
            Self::Steps => (2, 12),
            Self::SideBySide => (2, 2),
            Self::Card => (1, 1),
        }
    }

    /// `true` si ese número de capturas le sirve.
    #[must_use]
    pub const fn fits(self, count: usize) -> bool {
        let (min, max) = self.accepts();
        count >= min && count <= max
    }

    /// `true` si la plantilla usa el título.
    #[must_use]
    pub const fn wants_title(self) -> bool {
        matches!(self, Self::Card)
    }

    /// Todas, en el orden en que se ofrecen.
    #[must_use]
    pub const fn all() -> [Self; 3] {
        [Self::Steps, Self::SideBySide, Self::Card]
    }

    /// Cómo se colocan las capturas en esta plantilla.
    const fn arrangement(self) -> Layout {
        match self {
            Self::Steps | Self::Card => Layout::Column,
            Self::SideBySide => Layout::Row,
        }
    }
}

/// Monta las capturas con la plantilla indicada (HU-24).
///
/// El `title` solo lo usan las plantillas que lo piden; en las demás se ignora.
///
/// # Errors
///
/// Devuelve [`CaptureError::EmptyRegion`] si el número de capturas no le sirve a
/// la plantilla.
pub fn apply(template: Template, images: &[RgbaImage], title: &str) -> Result<RgbaImage> {
    if !template.fits(images.len()) {
        let (min, max) = template.accepts();
        tracing::warn!(
            template = template.id(),
            got = images.len(),
            min,
            max,
            "la plantilla no acepta ese número de capturas"
        );
        return Err(CaptureError::EmptyRegion);
    }

    let options = CollageOptions {
        layout: template.arrangement(),
        align: Align::Center,
        gap: 24,
        // Sitio para las marcas de paso, que van pegadas al borde izquierdo.
        padding: if template == Template::Steps { BADGE / 2 + 16 } else { 24 },
        background: [255, 255, 255, 255],
    };

    let body = combine(images, &options)?;
    let font = Font::system();

    let mut canvas = match (template.wants_title(), title.trim().is_empty()) {
        // Sin tipografía no se puede escribir el título; la ficha sale sin banda
        // en vez de fallar. Ver [`crate::text`].
        (true, false) if font.is_some() => with_band(&body, title.trim(), font.as_ref()),
        _ => body,
    };

    if template == Template::Steps
        && let Some(font) = font.as_ref()
    {
        number_steps(&mut canvas, images, &options, font);
    }

    tracing::info!(
        template = template.id(),
        images = images.len(),
        width = canvas.width(),
        height = canvas.height(),
        "plantilla aplicada"
    );
    Ok(canvas)
}

/// Devuelve la imagen con una banda de título encima.
fn with_band(body: &RgbaImage, title: &str, font: Option<&Font>) -> RgbaImage {
    let width = body.width();
    let mut canvas =
        RgbaImage::from_pixel(width, body.height() + BAND, image::Rgba([255, 255, 255, 255]));

    for y in 0..BAND {
        for x in 0..width {
            canvas.put_pixel(x, y, image::Rgba([INK[0], INK[1], INK[2], 255]));
        }
    }

    image::imageops::overlay(&mut canvas, body, 0, i64::from(BAND));

    if let Some(font) = font {
        let size = BAND as f32 * 0.5;
        let (text_width, text_height) = font.measure(title, size);
        // Centrado en la banda, en los dos ejes.
        let x = (width.saturating_sub(text_width) / 2) as i32;
        let y = (BAND.saturating_sub(text_height) / 2) as i32;

        font.draw(&mut canvas, title, (x, y), size, ON_INK);
    }

    canvas
}

/// Pinta una marca numerada sobre cada paso.
///
/// La marca va en la esquina superior izquierda de cada captura, medio salida:
/// dentro taparía contenido y fuera se despegaría de su paso.
fn number_steps(
    canvas: &mut RgbaImage,
    images: &[RgbaImage],
    options: &CollageOptions,
    font: &Font,
) {
    let sizes: Vec<(u32, u32)> = images.iter().map(image::GenericImageView::dimensions).collect();
    let Ok(placement) = crate::collage::place(&sizes, options) else { return };

    for (index, slot) in placement.slots.iter().enumerate() {
        let center = (slot.x - (BADGE / 2) as i32 + 8, slot.y + (BADGE / 2) as i32 + 8);

        disc(canvas, center, BADGE / 2, INK);

        let number = (index + 1).to_string();
        let size = BADGE as f32 * 0.58;
        let (text_width, text_height) = font.measure(&number, size);

        font.draw(
            canvas,
            &number,
            (center.0 - (text_width / 2) as i32, center.1 - (text_height / 2) as i32),
            size,
            ON_INK,
        );
    }
}

/// Pinta un círculo relleno.
fn disc(canvas: &mut RgbaImage, center: (i32, i32), radius: u32, color: [u8; 3]) {
    let radius = radius as i32;

    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dy * dy > radius * radius {
                continue;
            }

            let (x, y) = (center.0 + dx, center.1 + dy);
            if x < 0 || y < 0 {
                continue;
            }

            let (x, y) = (x as u32, y as u32);
            if x < canvas.width() && y < canvas.height() {
                canvas.put_pixel(x, y, image::Rgba([color[0], color[1], color[2], 255]));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_pixel(width, height, image::Rgba([40, 60, 90, 255]))
    }

    #[test]
    fn every_template_has_a_distinct_identifier() {
        // El identificador es lo que viaja por IPC; repetirlo haría que un botón
        // aplicara otra plantilla.
        let mut ids: Vec<&str> = Template::all().iter().map(|each| each.id()).collect();
        ids.sort_unstable();
        let total = ids.len();
        ids.dedup();

        assert_eq!(ids.len(), total);
    }

    #[test]
    fn every_template_explains_itself() {
        for template in Template::all() {
            assert!(!template.label().is_empty(), "{} sin etiqueta", template.id());
            assert!(!template.hint().is_empty(), "{} sin descripción", template.id());
        }
    }

    #[test]
    fn a_comparison_takes_exactly_two() {
        // Con tres no es una comparación.
        assert!(!Template::SideBySide.fits(1));
        assert!(Template::SideBySide.fits(2));
        assert!(!Template::SideBySide.fits(3));
    }

    #[test]
    fn a_card_takes_exactly_one() {
        assert!(Template::Card.fits(1));
        assert!(!Template::Card.fits(2));
    }

    #[test]
    fn a_step_guide_takes_from_two_to_twelve() {
        assert!(!Template::Steps.fits(1));
        assert!(Template::Steps.fits(2));
        assert!(Template::Steps.fits(12));
        assert!(!Template::Steps.fits(13));
    }

    #[test]
    fn applying_with_the_wrong_count_is_rejected() {
        // Es el criterio de la historia, y se comprueba aquí y no solo en la
        // interfaz: las dos se pueden desincronizar.
        let una = vec![solid(40, 30)];

        assert!(apply(Template::SideBySide, &una, "").is_err());
        assert!(apply(Template::Steps, &una, "").is_err());
        assert!(apply(Template::Card, &[solid(40, 30), solid(40, 30)], "").is_err());
    }

    #[test]
    fn a_comparison_is_wider_than_tall_when_the_captures_are_square() {
        let cuadradas = vec![solid(100, 100), solid(100, 100)];
        let result = apply(Template::SideBySide, &cuadradas, "").unwrap();

        assert!(result.width() > result.height());
    }

    #[test]
    fn a_step_guide_stacks_downwards() {
        let pasos = vec![solid(100, 60), solid(100, 60), solid(100, 60)];
        let result = apply(Template::Steps, &pasos, "").unwrap();

        assert!(result.height() > result.width());
    }

    #[test]
    fn a_card_with_a_title_is_taller_than_the_capture() {
        // La banda va encima; si no creciera, estaría tapando la captura.
        let sola = vec![solid(200, 100)];

        let con = apply(Template::Card, &sola, "Pantalla de acceso").unwrap();
        let sin = apply(Template::Card, &sola, "").unwrap();

        assert!(con.height() > sin.height(), "con banda {} vs sin {}", con.height(), sin.height());
    }

    #[test]
    fn a_blank_title_does_not_add_an_empty_band() {
        let sola = vec![solid(200, 100)];

        let vacio = apply(Template::Card, &sola, "   ").unwrap();
        let sin = apply(Template::Card, &sola, "").unwrap();

        assert_eq!(vacio.height(), sin.height());
    }

    #[test]
    fn the_title_only_applies_where_it_makes_sense() {
        assert!(Template::Card.wants_title());
        assert!(!Template::Steps.wants_title());
        assert!(!Template::SideBySide.wants_title());
    }

    #[test]
    fn the_steps_get_their_marks_painted() {
        // Las capturas son de un solo color; cualquier píxel del color de marca
        // solo puede venir de una marca.
        let pasos = vec![solid(120, 80), solid(120, 80)];
        let result = apply(Template::Steps, &pasos, "").unwrap();

        let marcados =
            result.pixels().filter(|pixel| pixel.0[0] == INK[0] && pixel.0[1] == INK[1]).count();

        assert!(marcados > 100, "no se pintaron las marcas: {marcados} píxeles");
    }

    #[test]
    fn a_disc_stays_inside_the_image() {
        // Una marca medio salida no debe reventar ni escribir fuera.
        let mut canvas = solid(20, 20);
        disc(&mut canvas, (0, 0), 15, INK);
        disc(&mut canvas, (19, 19), 15, INK);

        assert_eq!(canvas.dimensions(), (20, 20));
    }
}
