//! Quitar un elemento de una captura (HU-20).
//!
//! # Qué hace
//!
//! Sustituye una zona rectangular por lo que «debería» haber detrás, deducido
//! de lo que la rodea. Sirve para que una captura buena no se tire por un aviso
//! del sistema, un nombre de usuario o un icono que sobra.
//!
//! # Cómo lo hace
//!
//! Cada píxel de la zona se calcula mezclando los **cuatro píxeles del borde**
//! que le tocan —el de su misma fila a la izquierda y a la derecha, y el de su
//! misma columna arriba y abajo—, pesados por lo cerca que están.
//!
//! Es un rellenado por difusión, y tiene dos propiedades que importan aquí:
//!
//! - Sobre un fondo liso los cuatro bordes son del mismo color, así que el
//!   resultado es **ese color exacto** y no queda costura. Es el criterio de
//!   aceptación de la historia.
//! - Sobre un degradado —las superficies de Windows llevan muchos— interpola en
//!   vez de estampar un color plano, que es justo donde un relleno por «color
//!   dominante» se delata.
//!
//! Lo que no hace es inventar textura: sobre una fotografía o un patrón repetido
//! se ve un manchón suave. Para eso haría falta clonar de otra parte o un modelo,
//! y ninguna de las dos cosas cabe en «no deja bordes evidentes en fondos
//! planos», que es lo que se pedía.

use image::RgbaImage;
use snat_core::Rect;

use crate::error::{CaptureError, Result};

/// Devuelve una copia de la captura con la zona indicada rellenada.
///
/// La zona va en píxeles de la imagen. Se recorta a lo que existe: pedir más de
/// lo que hay rellena lo que hay.
///
/// # Errors
///
/// Devuelve [`CaptureError::EmptyRegion`] si la zona no tiene superficie y
/// [`CaptureError::RegionOutsideDesktop`] si no se solapa con la imagen.
pub fn heal(image: &RgbaImage, region: Rect) -> Result<RgbaImage> {
    if region.is_empty() {
        return Err(CaptureError::EmptyRegion);
    }

    let full = Rect::new(0, 0, image.width(), image.height());
    let inside = full.intersection(&region).ok_or(CaptureError::RegionOutsideDesktop { region })?;
    if inside.is_empty() {
        return Err(CaptureError::EmptyRegion);
    }

    let mut healed = image.clone();
    fill(&mut healed, inside, image);

    tracing::debug!(?inside, "zona rellenada");
    Ok(healed)
}

/// Píxeles a cada lado que se miran para decidir el color de un punto del borde.
///
/// Tomar el píxel de al lado tal cual parece lo natural y no lo es: si el
/// rectángulo que el usuario arrastra corta un renglón de texto, los píxeles de
/// letra que quedan justo en el borde se estiran por toda la columna y el
/// relleno sale a rayas. Se vio en la aplicación, sobre una consola.
///
/// La mediana de una ventana ancha resuelve eso sin aplanar nada: un trazo de
/// letra ocupa uno o dos píxeles de trece y pierde la votación, mientras que un
/// degradado —que cambia poco a poco— la gana en cada punto.
const BORDER_WINDOW: u32 = 6;

/// Rellena la zona leyendo siempre del original.
///
/// Lee de `source` y no de lo que va escribiendo: si se realimentara, las
/// primeras filas rellenadas servirían de borde para las siguientes y el color
/// se arrastraría hacia abajo.
fn fill(target: &mut RgbaImage, region: Rect, source: &RgbaImage) {
    let left = region.x.unsigned_abs();
    let top = region.y.unsigned_abs();
    let right = left + region.width;
    let bottom = top + region.height;

    // Los cuatro bordes se resuelven una vez, no una vez por píxel.
    let above: Vec<Option<[u8; 4]>> =
        (left..right).map(|x| along_row(source, top.checked_sub(1), x)).collect();
    let below: Vec<Option<[u8; 4]>> =
        (left..right).map(|x| along_row(source, Some(bottom), x)).collect();
    let before: Vec<Option<[u8; 4]>> =
        (top..bottom).map(|y| along_column(source, left.checked_sub(1), y)).collect();
    let after: Vec<Option<[u8; 4]>> =
        (top..bottom).map(|y| along_column(source, Some(right), y)).collect();

    for y in top..bottom {
        let row = (y - top) as usize;
        for x in left..right {
            let column = (x - left) as usize;

            // Distancias al borde: la más corta pesa más.
            let samples = [
                before[row].map(|c| (c, x - left + 1)),
                after[row].map(|c| (c, right - x)),
                above[column].map(|c| (c, y - top + 1)),
                below[column].map(|c| (c, bottom - y)),
            ];

            if let Some(color) = blend(&samples) {
                target.put_pixel(x, y, image::Rgba(color));
            }
        }
    }
}

/// Color representativo de una fila del borde, alrededor de la columna `x`.
fn along_row(image: &RgbaImage, y: Option<u32>, x: u32) -> Option<[u8; 4]> {
    let y = y?;
    if y >= image.height() {
        return None;
    }

    let from = x.saturating_sub(BORDER_WINDOW);
    let to = (x + BORDER_WINDOW).min(image.width().saturating_sub(1));
    median((from..=to).map(|x| image.get_pixel(x, y).0))
}

/// Color representativo de una columna del borde, alrededor de la fila `y`.
fn along_column(image: &RgbaImage, x: Option<u32>, y: u32) -> Option<[u8; 4]> {
    let x = x?;
    if x >= image.width() {
        return None;
    }

    let from = y.saturating_sub(BORDER_WINDOW);
    let to = (y + BORDER_WINDOW).min(image.height().saturating_sub(1));
    median((from..=to).map(|y| image.get_pixel(x, y).0))
}

/// Mediana canal a canal.
///
/// Canal a canal y no por color entero: no hace falta que el resultado sea uno
/// de los píxeles de la muestra, hace falta que no le afecten los extremos.
fn median(samples: impl Iterator<Item = [u8; 4]>) -> Option<[u8; 4]> {
    let mut channels: [Vec<u8>; 4] = Default::default();
    for sample in samples {
        for (channel, value) in channels.iter_mut().zip(sample) {
            channel.push(value);
        }
    }

    if channels[0].is_empty() {
        return None;
    }

    let mut result = [0_u8; 4];
    for (slot, values) in result.iter_mut().zip(channels.iter_mut()) {
        values.sort_unstable();
        *slot = values[values.len() / 2];
    }

    Some(result)
}

/// Mezcla las muestras disponibles pesando por cercanía.
///
/// `None` si no hay ninguna, que solo pasa con una zona tan grande como la
/// imagen entera: entonces no hay de dónde deducir nada y se deja como estaba.
fn blend(samples: &[Option<([u8; 4], u32)>]) -> Option<[u8; 4]> {
    let mut weighted = [0.0_f64; 4];
    let mut total = 0.0_f64;

    for (color, distance) in samples.iter().flatten() {
        let weight = 1.0 / f64::from(*distance);
        for (channel, value) in weighted.iter_mut().zip(color) {
            *channel += weight * f64::from(*value);
        }
        total += weight;
    }

    if total == 0.0 {
        return None;
    }

    let mut result = [0_u8; 4];
    for (slot, sum) in result.iter_mut().zip(weighted) {
        // `round` y no truncado: con cuatro bordes iguales a 200, truncar daría
        // 199 y dejaría justo la costura que esto viene a evitar.
        *slot = (sum / total).round().clamp(0.0, 255.0) as u8;
    }

    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn flat(width: u32, height: u32, color: [u8; 4]) -> RgbaImage {
        RgbaImage::from_pixel(width, height, Rgba(color))
    }

    #[test]
    fn on_a_flat_background_the_patch_is_indistinguishable() {
        // El criterio de aceptación de la historia, palabra por palabra: «el
        // relleno no deja bordes evidentes en fondos planos».
        let mut image = flat(40, 30, [230, 231, 232, 255]);
        for y in 10..20 {
            for x in 10..25 {
                image.put_pixel(x, y, Rgba([12, 200, 40, 255]));
            }
        }

        let healed = heal(&image, Rect::new(10, 10, 15, 10)).unwrap();

        assert_eq!(healed, flat(40, 30, [230, 231, 232, 255]));
    }

    #[test]
    fn nothing_outside_the_region_is_touched() {
        let mut image = flat(20, 20, [10, 10, 10, 255]);
        image.put_pixel(0, 0, Rgba([1, 2, 3, 255]));
        image.put_pixel(19, 19, Rgba([4, 5, 6, 255]));

        let healed = heal(&image, Rect::new(5, 5, 4, 4)).unwrap();

        assert_eq!(healed.get_pixel(0, 0).0, [1, 2, 3, 255]);
        assert_eq!(healed.get_pixel(19, 19).0, [4, 5, 6, 255]);
    }

    #[test]
    fn a_gradient_is_continued_instead_of_flattened() {
        // Aquí es donde un relleno por «color dominante» se delata: estamparía
        // un único tono sobre una zona que a los lados sigue subiendo.
        let image = RgbaImage::from_fn(60, 10, |x, _| Rgba([(x * 4) as u8, 0, 0, 255]));

        let healed = heal(&image, Rect::new(20, 2, 20, 6)).unwrap();

        let fila: Vec<u8> = (20..40).map(|x| healed.get_pixel(x, 4).0[0]).collect();
        assert!(fila.windows(2).all(|par| par[0] <= par[1]), "no es monótona: {fila:?}");
        assert!(fila[0] < fila[fila.len() - 1], "quedó plana: {fila:?}");
    }

    #[test]
    fn a_region_touching_the_edge_uses_the_sides_it_has() {
        // Pegada arriba y a la izquierda no hay borde por esos lados; con los
        // otros dos basta.
        let image = flat(20, 20, [77, 88, 99, 255]);

        let healed = heal(&image, Rect::new(0, 0, 6, 6)).unwrap();

        assert_eq!(healed.get_pixel(0, 0).0, [77, 88, 99, 255]);
        assert_eq!(healed.get_pixel(3, 3).0, [77, 88, 99, 255]);
    }

    #[test]
    fn the_region_is_clipped_to_the_image() {
        // Arrastrar más allá del borde rellena lo que hay, no falla.
        let image = flat(20, 20, [5, 6, 7, 255]);

        let healed = heal(&image, Rect::new(15, 15, 40, 40)).unwrap();

        assert_eq!(healed.dimensions(), (20, 20));
        assert_eq!(healed.get_pixel(17, 17).0, [5, 6, 7, 255]);
    }

    #[test]
    fn a_region_with_no_surface_is_rejected() {
        let image = flat(10, 10, [0, 0, 0, 255]);

        assert!(matches!(heal(&image, Rect::new(2, 2, 0, 5)), Err(CaptureError::EmptyRegion)));
    }

    #[test]
    fn a_region_outside_the_image_is_rejected() {
        let image = flat(10, 10, [0, 0, 0, 255]);

        assert!(matches!(
            heal(&image, Rect::new(50, 50, 5, 5)),
            Err(CaptureError::RegionOutsideDesktop { .. })
        ));
    }

    #[test]
    fn covering_the_whole_image_leaves_it_as_it_was() {
        // Sin ningún borde del que deducir, inventar sería peor que no tocar.
        let image = flat(8, 8, [3, 3, 3, 255]);

        assert_eq!(heal(&image, Rect::new(0, 0, 8, 8)).unwrap(), image);
    }

    #[test]
    fn a_thin_line_crossing_the_border_does_not_streak_the_fill() {
        // El fallo que se vio en la aplicación: al arrastrar sobre una consola,
        // los píxeles de letra que quedaban justo en el borde se estiraban por
        // toda la columna y el relleno salía a rayas.
        let mut image = flat(60, 40, [30, 30, 30, 255]);
        for y in 0..40 {
            // Un trazo vertical de un píxel, como el palo de una letra.
            image.put_pixel(25, y, Rgba([240, 240, 240, 255]));
        }

        let healed = heal(&image, Rect::new(10, 10, 30, 20)).unwrap();

        for y in 10..30 {
            assert_eq!(healed.get_pixel(25, y).0, [30, 30, 30, 255], "veta en la fila {y}");
        }
    }

    #[test]
    fn the_fill_does_not_drag_its_own_result() {
        // Si se leyera de lo ya escrito, las filas de arriba servirían de borde
        // a las de abajo y el color se arrastraría; con dos bordes distintos se
        // nota enseguida.
        let mut image = flat(20, 20, [0, 0, 0, 255]);
        for x in 0..20 {
            image.put_pixel(x, 4, Rgba([200, 200, 200, 255]));
            image.put_pixel(x, 15, Rgba([200, 200, 200, 255]));
        }

        let healed = heal(&image, Rect::new(5, 5, 10, 10)).unwrap();

        // El centro está a la misma distancia de los dos bordes claros, así que
        // tiene que salir simétrico.
        assert_eq!(healed.get_pixel(10, 6).0, healed.get_pixel(10, 13).0);
    }
}
