//! Combinar varias capturas en una sola imagen (HU-21).
//!
//! # Para qué
//!
//! Un antes y un después, tres estados de un formulario, la misma pantalla en
//! dos tamaños. Son cosas que se explican poniendo las capturas **juntas**, y
//! hacerlo a mano en otro programa es la clase de tarea por la que se abandona
//! una herramienta de capturas.
//!
//! # Cómo se coloca
//!
//! La cuenta va aparte del dibujo: [`place`] recibe los tamaños y devuelve dónde
//! va cada imagen y cuánto mide el lienzo, sin tocar un píxel. Eso permite
//! comprobar la parte que puede salir mal —la geometría— sin cargar imágenes.
//!
//! Las capturas casi nunca miden lo mismo, así que hay que decidir qué hacer con
//! el hueco que sobra: eso es [`Align`], y es la diferencia entre una fila que
//! parece una comparación y otra que parece un accidente.

use image::RgbaImage;
use snat_core::Rect;

use crate::error::{CaptureError, Result};

/// Cómo se reparten las imágenes por el lienzo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Layout {
    /// Una al lado de otra. Es lo que pide un antes y un después.
    #[default]
    Row,
    /// Una debajo de otra. Es lo que pide una secuencia de pasos.
    Column,
    /// En cuadrícula.
    Grid {
        /// Cuántas caben por fila antes de bajar a la siguiente.
        columns: u32,
    },
}

/// Qué hacer con el hueco cuando una imagen es más pequeña que su sitio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Align {
    /// Pegada al principio: arriba en una fila, a la izquierda en una columna.
    Start,
    /// Centrada. Es lo que hace que una comparación se lea como tal.
    #[default]
    Center,
    /// Pegada al final.
    End,
}

impl Align {
    /// Dónde empieza algo de tamaño `size` dentro de un hueco de `space`.
    #[must_use]
    pub const fn offset(self, size: u32, space: u32) -> u32 {
        let slack = space.saturating_sub(size);

        match self {
            Self::Start => 0,
            Self::Center => slack / 2,
            Self::End => slack,
        }
    }
}

/// Cómo se combina.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CollageOptions {
    /// Cómo se reparten por el lienzo.
    pub layout: Layout,
    /// Qué se hace con el hueco que sobra alrededor de las más pequeñas.
    pub align: Align,
    /// Separación entre imágenes, en píxeles.
    pub gap: u32,
    /// Margen alrededor de todo, en píxeles.
    pub padding: u32,
    /// Color del hueco, en RGBA.
    pub background: [u8; 4],
}

impl Default for CollageOptions {
    fn default() -> Self {
        Self {
            layout: Layout::Row,
            align: Align::Center,
            // Suficiente para que se vea dónde acaba una captura y empieza la
            // siguiente sin que parezcan dos cosas sin relación.
            gap: 16,
            padding: 16,
            // Blanco: la mayoría de estas imágenes acaban en un documento.
            background: [255, 255, 255, 255],
        }
    }
}

/// Tamaño de una imagen, en píxeles.
pub type Size = (u32, u32);

/// Dónde va cada imagen y cuánto mide el lienzo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    /// Tamaño del lienzo resultante.
    pub canvas: Size,
    /// Sitio de cada imagen, en el mismo orden en que llegaron.
    pub slots: Vec<Rect>,
}

/// Decide dónde va cada imagen.
///
/// Es la mitad que puede salir mal, y va aparte del dibujo a propósito: así se
/// comprueba con listas de números en vez de con imágenes.
///
/// # Errors
///
/// Devuelve [`CaptureError::EmptyRegion`] si no hay ninguna imagen.
pub fn place(sizes: &[Size], options: &CollageOptions) -> Result<Placement> {
    if sizes.is_empty() {
        return Err(CaptureError::EmptyRegion);
    }

    let columns = match options.layout {
        Layout::Row => sizes.len() as u32,
        Layout::Column => 1,
        // Una cuadrícula de cero columnas no colocaría nada. Se redondea a una,
        // que es la cuadrícula más pequeña que existe, en vez de fallar por un
        // número que la interfaz no deja escribir.
        Layout::Grid { columns } => columns.max(1),
    };

    let rows: Vec<&[Size]> = sizes.chunks(columns as usize).collect();

    // Ancho de cada columna y alto de cada fila: el de la imagen más grande que
    // caiga ahí. Así las capturas quedan en rejilla aunque no midan lo mismo.
    let mut widths = vec![0_u32; columns as usize];
    for row in &rows {
        for (index, (width, _)) in row.iter().enumerate() {
            widths[index] = widths[index].max(*width);
        }
    }
    let heights: Vec<u32> =
        rows.iter().map(|row| row.iter().map(|(_, height)| *height).max().unwrap_or(0)).collect();

    let used_columns = widths.iter().filter(|width| **width > 0).count() as u32;
    let canvas = (
        options.padding * 2 + widths.iter().sum::<u32>() + gaps(used_columns, options.gap),
        options.padding * 2 + heights.iter().sum::<u32>() + gaps(rows.len() as u32, options.gap),
    );

    let mut slots = Vec::with_capacity(sizes.len());
    let mut y = options.padding;

    for (row_index, row) in rows.iter().enumerate() {
        let mut x = options.padding;
        let row_height = heights[row_index];

        for (column, (width, height)) in row.iter().enumerate() {
            let column_width = widths[column];

            slots.push(Rect::new(
                (x + options.align.offset(*width, column_width)) as i32,
                (y + options.align.offset(*height, row_height)) as i32,
                *width,
                *height,
            ));

            x += column_width + options.gap;
        }

        y += row_height + options.gap;
    }

    Ok(Placement { canvas, slots })
}

/// Separación total entre `count` elementos seguidos.
const fn gaps(count: u32, gap: u32) -> u32 {
    gap * count.saturating_sub(1)
}

/// Combina varias capturas en una sola imagen (HU-21).
///
/// # Errors
///
/// Devuelve [`CaptureError::EmptyRegion`] si no llega ninguna imagen.
pub fn combine(images: &[RgbaImage], options: &CollageOptions) -> Result<RgbaImage> {
    let sizes: Vec<Size> = images.iter().map(|image| image.dimensions()).collect();
    let placement = place(&sizes, options)?;

    let (width, height) = placement.canvas;
    let mut canvas = RgbaImage::from_pixel(width, height, image::Rgba(options.background));

    for (image, slot) in images.iter().zip(&placement.slots) {
        image::imageops::overlay(&mut canvas, image, i64::from(slot.x), i64::from(slot.y));
    }

    tracing::info!(images = images.len(), width, height, "capturas combinadas");
    Ok(canvas)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> CollageOptions {
        CollageOptions { gap: 10, padding: 0, ..Default::default() }
    }

    #[test]
    fn two_images_side_by_side_add_up_with_the_gap_in_between() {
        let placement = place(&[(100, 50), (60, 50)], &options()).unwrap();

        assert_eq!(placement.canvas, (170, 50));
        assert_eq!(placement.slots[0], Rect::new(0, 0, 100, 50));
        assert_eq!(placement.slots[1], Rect::new(110, 0, 60, 50));
    }

    #[test]
    fn a_single_image_gets_no_gap() {
        // Un hueco de separación sin nada al lado sería margen, y el margen es
        // otra cosa.
        let placement = place(&[(80, 40)], &options()).unwrap();

        assert_eq!(placement.canvas, (80, 40));
    }

    #[test]
    fn the_padding_surrounds_everything() {
        let con_margen = CollageOptions { padding: 12, ..options() };
        let placement = place(&[(80, 40)], &con_margen).unwrap();

        assert_eq!(placement.canvas, (104, 64));
        assert_eq!(placement.slots[0], Rect::new(12, 12, 80, 40));
    }

    #[test]
    fn a_shorter_image_is_centred_in_its_row() {
        // Es lo que hace que un antes y un después se lea como una comparación
        // en vez de como dos capturas que cayeron ahí.
        let placement = place(&[(100, 80), (100, 40)], &options()).unwrap();

        assert_eq!(placement.canvas.1, 80);
        assert_eq!(placement.slots[1].y, 20);
    }

    #[test]
    fn alignment_moves_the_slack_from_one_side_to_the_other() {
        let arriba = CollageOptions { align: Align::Start, ..options() };
        let abajo = CollageOptions { align: Align::End, ..options() };

        assert_eq!(place(&[(100, 80), (100, 40)], &arriba).unwrap().slots[1].y, 0);
        assert_eq!(place(&[(100, 80), (100, 40)], &abajo).unwrap().slots[1].y, 40);
    }

    #[test]
    fn a_column_stacks_downwards() {
        let vertical = CollageOptions { layout: Layout::Column, ..options() };
        let placement = place(&[(100, 50), (100, 30)], &vertical).unwrap();

        assert_eq!(placement.canvas, (100, 90));
        assert_eq!(placement.slots[1], Rect::new(0, 60, 100, 30));
    }

    #[test]
    fn a_grid_wraps_after_the_last_column() {
        let rejilla = CollageOptions { layout: Layout::Grid { columns: 2 }, ..options() };
        let placement = place(&[(50, 50), (50, 50), (50, 50)], &rejilla).unwrap();

        assert_eq!(placement.canvas, (110, 110));
        assert_eq!(placement.slots[2], Rect::new(0, 60, 50, 50));
    }

    #[test]
    fn a_grid_column_is_as_wide_as_its_widest_image() {
        // Si cada fila midiera lo suyo, las columnas no quedarían alineadas y la
        // rejilla dejaría de parecer una rejilla.
        let rejilla = CollageOptions { layout: Layout::Grid { columns: 2 }, ..options() };
        let placement = place(&[(40, 20), (60, 20), (90, 20), (10, 20)], &rejilla).unwrap();

        assert_eq!(placement.canvas.0, 90 + 10 + 60);
        // La cuarta imagen va en la segunda columna, que la fija la de 60.
        assert_eq!(placement.slots[3].x, 90 + 10 + Align::Center.offset(10, 60) as i32);
    }

    #[test]
    fn a_grid_with_no_columns_falls_back_to_one() {
        // Cero columnas no colocaría nada; fallar por un número que la interfaz
        // no deja escribir sería peor que quedarse en la cuadrícula más pequeña.
        let rota = CollageOptions { layout: Layout::Grid { columns: 0 }, ..options() };

        assert_eq!(place(&[(10, 10), (10, 10)], &rota).unwrap().canvas, (10, 30));
    }

    #[test]
    fn nothing_to_combine_is_an_error() {
        assert!(matches!(place(&[], &options()), Err(CaptureError::EmptyRegion)));
    }

    #[test]
    fn the_centre_alignment_splits_the_slack_evenly() {
        assert_eq!(Align::Center.offset(40, 100), 30);
        assert_eq!(Align::Start.offset(40, 100), 0);
        assert_eq!(Align::End.offset(40, 100), 60);
    }

    #[test]
    fn an_image_bigger_than_its_slot_is_not_pushed_out() {
        // No debería pasar —el hueco lo fija la mayor— pero restar tamaños sin
        // red daría un desbordamiento.
        assert_eq!(Align::Center.offset(200, 100), 0);
        assert_eq!(Align::End.offset(200, 100), 0);
    }

    // --- Dibujo ---

    fn solid(width: u32, height: u32, color: [u8; 4]) -> RgbaImage {
        RgbaImage::from_pixel(width, height, image::Rgba(color))
    }

    #[test]
    fn the_result_carries_each_image_where_the_placement_said() {
        let rojo = solid(20, 20, [255, 0, 0, 255]);
        let azul = solid(20, 20, [0, 0, 255, 255]);

        let combinada = combine(&[rojo, azul], &options()).unwrap();

        assert_eq!(combinada.dimensions(), (50, 20));
        assert_eq!(combinada.get_pixel(5, 5).0, [255, 0, 0, 255]);
        assert_eq!(combinada.get_pixel(35, 5).0, [0, 0, 255, 255]);
    }

    #[test]
    fn the_gap_shows_the_background_colour() {
        let verde = CollageOptions { background: [0, 128, 0, 255], ..options() };
        let combinada =
            combine(&[solid(20, 20, [255, 0, 0, 255]), solid(20, 20, [255, 0, 0, 255])], &verde)
                .unwrap();

        assert_eq!(combinada.get_pixel(25, 10).0, [0, 128, 0, 255]);
    }

    #[test]
    fn combining_nothing_fails_instead_of_returning_an_empty_image() {
        assert!(combine(&[], &options()).is_err());
    }
}
