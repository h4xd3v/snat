//! Dibujar texto sobre una imagen (HU-24).
//!
//! # Por qué la tipografía no se empaqueta
//!
//! Snat es una aplicación de Windows y Windows trae tipografías. Leer la del
//! sistema evita meter medio megabyte en el instalador y evita también la
//! pregunta de qué licencia lleva la que se hubiera metido.
//!
//! Si no hubiera ninguna —que en Windows no pasa, pero el código no puede
//! darlo por hecho— quien llama se entera y decide: aquí eso significa componer
//! la plantilla sin los números, que es peor que con ellos y mucho mejor que
//! fallar.
//!
//! # Lo que hace y lo que no
//!
//! Una línea de texto en horizontal, sin ajuste de línea ni bidireccional. Es lo
//! que piden las plantillas —un número dentro de un círculo, un título en una
//! banda— y de momento no hace falta más.

use ab_glyph::{Font as _, FontVec, PxScale, ScaleFont as _};
use image::{Rgba, RgbaImage};

/// Tipografías del sistema que se prueban, en orden.
///
/// Segoe UI es la de Windows desde Vista; Arial es el paracaídas.
const CANDIDATES: [&str; 2] = [r"C:\Windows\Fonts\segoeui.ttf", r"C:\Windows\Fonts\arial.ttf"];

/// Una tipografía cargada, lista para dibujar.
pub struct Font(FontVec);

impl Font {
    /// Carga la primera tipografía del sistema que se pueda leer.
    ///
    /// Devuelve `None` si no hay ninguna; ver el porqué en el módulo.
    #[must_use]
    pub fn system() -> Option<Self> {
        for candidate in CANDIDATES {
            if let Ok(bytes) = std::fs::read(candidate)
                && let Ok(font) = FontVec::try_from_vec(bytes)
            {
                tracing::debug!(candidate, "tipografía del sistema cargada");
                return Some(Self(font));
            }
        }

        tracing::warn!("no se encontró ninguna tipografía del sistema");
        None
    }

    /// Cuánto ocupa un texto a ese tamaño, en píxeles.
    ///
    /// La altura es la de la línea completa —ascenso más descenso— y no la de
    /// las letras que haya: si no, un «1» y un «pg» se centrarían distinto.
    #[must_use]
    pub fn measure(&self, text: &str, size: f32) -> (u32, u32) {
        let scaled = self.0.as_scaled(PxScale::from(size));

        let width: f32 = text.chars().map(|glyph| scaled.h_advance(self.0.glyph_id(glyph))).sum();
        let height = scaled.height();

        (width.ceil().max(0.0) as u32, height.ceil().max(0.0) as u32)
    }

    /// Dibuja una línea de texto con su esquina superior izquierda en `at`.
    ///
    /// Se compone sobre lo que hubiera, respetando la cobertura de cada píxel:
    /// sin eso los bordes salen dentados.
    pub fn draw(
        &self,
        target: &mut RgbaImage,
        text: &str,
        at: (i32, i32),
        size: f32,
        color: [u8; 3],
    ) {
        let scaled = self.0.as_scaled(PxScale::from(size));
        let mut cursor = at.0 as f32;
        // `at` es la esquina de la caja de línea; las letras se apoyan en la
        // línea base, que está un ascenso más abajo.
        let baseline = at.1 as f32 + scaled.ascent();

        for character in text.chars() {
            let id = self.0.glyph_id(character);
            let glyph =
                id.with_scale_and_position(PxScale::from(size), ab_glyph::point(cursor, baseline));
            cursor += scaled.h_advance(id);

            let Some(outline) = self.0.outline_glyph(glyph) else { continue };
            let bounds = outline.px_bounds();

            outline.draw(|x, y, coverage| {
                let px = bounds.min.x as i32 + x as i32;
                let py = bounds.min.y as i32 + y as i32;
                if px < 0 || py < 0 {
                    return;
                }

                let (px, py) = (px as u32, py as u32);
                if px >= target.width() || py >= target.height() {
                    return;
                }

                let under = target.get_pixel(px, py).0;
                target.put_pixel(px, py, Rgba(blend(under, color, coverage)));
            });
        }
    }
}

/// Mezcla la tinta sobre lo que había, según cuánto cubra.
fn blend(under: [u8; 4], ink: [u8; 3], coverage: f32) -> [u8; 4] {
    let alpha = coverage.clamp(0.0, 1.0);

    [
        mix(under[0], ink[0], alpha),
        mix(under[1], ink[1], alpha),
        mix(under[2], ink[2], alpha),
        // Sobre una zona transparente el texto tiene que quedar opaco; si no,
        // se vería a medias sobre lo que se ponga detrás.
        under[3].max((alpha * 255.0).round() as u8),
    ]
}

/// Interpola dos canales.
fn mix(under: u8, ink: u8, alpha: f32) -> u8 {
    (f32::from(under) * (1.0 - alpha) + f32::from(ink) * alpha).round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Las pruebas necesitan la tipografía del sistema; sin ella se omiten.
    fn font() -> Option<Font> {
        Font::system()
    }

    #[test]
    fn a_longer_text_is_wider() {
        let Some(font) = font() else { return };

        let corto = font.measure("1", 32.0).0;
        let largo = font.measure("1234567890", 32.0).0;

        assert!(largo > corto, "«1234567890» ({largo}) no es más ancho que «1» ({corto})");
    }

    #[test]
    fn a_bigger_size_measures_bigger() {
        let Some(font) = font() else { return };

        assert!(font.measure("Paso", 48.0).0 > font.measure("Paso", 16.0).0);
        assert!(font.measure("Paso", 48.0).1 > font.measure("Paso", 16.0).1);
    }

    #[test]
    fn the_line_height_does_not_depend_on_the_letters() {
        // Un «1» y un «pg» tienen que medir lo mismo de alto o se centrarían
        // distinto dentro de la misma banda.
        let Some(font) = font() else { return };

        assert_eq!(font.measure("1", 32.0).1, font.measure("pg", 32.0).1);
    }

    #[test]
    fn drawing_changes_the_pixels_where_the_text_goes() {
        let Some(font) = font() else { return };

        let mut image = RgbaImage::from_pixel(200, 60, Rgba([255, 255, 255, 255]));
        font.draw(&mut image, "Paso 1", (10, 10), 32.0, [0, 0, 0]);

        let oscuros = image.pixels().filter(|pixel| pixel.0[0] < 128).count();
        assert!(oscuros > 20, "apenas se dibujó nada: {oscuros} píxeles");
    }

    #[test]
    fn nothing_is_drawn_outside_the_image() {
        // Un texto que no cabe no debe reventar ni escribir fuera.
        let Some(font) = font() else { return };

        let mut image = RgbaImage::from_pixel(20, 20, Rgba([0, 0, 0, 255]));
        font.draw(&mut image, "un texto larguísimo", (-50, -50), 40.0, [255, 255, 255]);
        font.draw(&mut image, "otro más", (200, 200), 40.0, [255, 255, 255]);

        assert_eq!(image.dimensions(), (20, 20));
    }

    #[test]
    fn the_ink_lands_on_top_of_what_was_there() {
        assert_eq!(blend([255, 255, 255, 255], [0, 0, 0], 1.0), [0, 0, 0, 255]);
        assert_eq!(blend([255, 255, 255, 255], [0, 0, 0], 0.0), [255, 255, 255, 255]);
    }

    #[test]
    fn text_over_a_transparent_area_ends_up_opaque() {
        // Si no, se vería a medias sobre lo que se ponga detrás.
        assert_eq!(blend([0, 0, 0, 0], [255, 255, 255], 1.0)[3], 255);
    }
}
