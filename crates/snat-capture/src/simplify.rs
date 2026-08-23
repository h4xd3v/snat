//! Simplificación de capturas (HU-19).
//!
//! # Qué hace
//!
//! Convierte una captura de una interfaz en su esquema: un fondo liso y unos
//! bloques de color donde había texto, iconos y botones. Sirve para ilustrar un
//! flujo sin enseñar datos reales y sin que la captura envejezca cada vez que
//! cambia un icono.
//!
//! # Cómo lo hace
//!
//! Las interfaces son casi todo superficie lisa con cosas encima, así que basta
//! con separar «lo que no es el fondo» y agrupar lo que queda:
//!
//! 1. El color de fondo es el que más se repite en la imagen.
//! 2. Es contenido todo píxel que se aleje del fondo más de [`SimplifyOptions::contrast`].
//! 3. En cada fila, los tramos de contenido separados por menos de
//!    [`SimplifyOptions::gap`] se cosen: así una palabra no sale letra a letra.
//! 4. Los tramos de filas consecutivas que se solapan forman un bloque.
//! 5. Cada bloque se pinta con el color medio de lo que había dentro.
//!
//! No hay segmentación por bordes ni nada más sofisticado a propósito: sobre
//! capturas de pantalla —sin ruido, sin iluminación, con fondos planos— la
//! diferencia con el fondo ya separa bien, y lo caro no compraría nada.
//!
//! # Lo que devuelve no son píxeles
//!
//! Devuelve la lista de bloques, no una imagen. El editor los añade como
//! rectángulos normales, así que el usuario puede mover, recolorear o borrar
//! cualquiera de ellos, y deshacer la simplificación entera de una vez. Ver
//! ADR 0003.

use image::RgbaImage;
use snat_core::Rect;

/// Un bloque de color que sustituye a lo que había en esa zona.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    /// Dónde va, en píxeles de la imagen analizada.
    pub bounds: Rect,
    /// Con qué se pinta: el color medio de lo que había dentro.
    pub color: [u8; 3],
}

/// El esquema de una captura.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Simplified {
    /// Color liso sobre el que van los bloques.
    pub background: [u8; 3],
    /// Los bloques, de arriba abajo y de izquierda a derecha.
    pub blocks: Vec<Block>,
}

/// Los cuatro números que deciden cómo de agresiva es la simplificación.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimplifyOptions {
    /// Cuánto se tiene que separar del fondo un píxel para contar como
    /// contenido, en la mayor de las tres diferencias de canal.
    ///
    /// Demasiado bajo y los degradados suaves de las interfaces modernas se
    /// convierten en bloques; demasiado alto y el texto gris claro desaparece.
    pub contrast: u8,
    /// Hueco horizontal que se cose dentro de una misma fila, en píxeles.
    ///
    /// Es lo que hace que una palabra salga como un bloque y no como una hilera
    /// de letras. Pasado el espacio entre palabras, se separan.
    pub gap: u32,
    /// Filas seguidas sin contenido que se toleran dentro de un bloque.
    ///
    /// Pequeño a propósito: dos renglones de texto tienen que salir como dos
    /// bloques, que es lo que da el aspecto de esquema.
    pub line_gap: u32,
    /// Área mínima de un bloque, en píxeles.
    ///
    /// Por debajo suele haber solo el borde suavizado de otra cosa.
    pub min_area: u32,
}

impl Default for SimplifyOptions {
    /// Ajustes medidos sobre capturas reales de Windows a 100 % de escalado.
    fn default() -> Self {
        Self::for_detail(Detail::Normal)
    }
}

/// Cuánto detalle conserva la simplificación.
///
/// Es el único mando que se ofrece: los cuatro números de [`SimplifyOptions`]
/// se mueven juntos, y por separado son fáciles de dejar en una combinación que
/// no produce nada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Detail {
    /// Conserva la estructura fina: cada palabra y cada icono por su lado.
    Fine,
    /// El equilibrio de partida: renglones y controles.
    #[default]
    Normal,
    /// Solo los bultos grandes: paneles, barras y párrafos enteros.
    Coarse,
}

impl SimplifyOptions {
    /// Los ajustes que corresponden a un nivel de detalle.
    ///
    /// El contraste no cambia entre niveles: decide **qué es contenido**, y eso
    /// no depende de lo fino que se quiera el resultado. Lo que se mueve es
    /// cuánto se agrupa y qué se considera demasiado pequeño para salir.
    #[must_use]
    pub const fn for_detail(detail: Detail) -> Self {
        match detail {
            Detail::Fine => Self { contrast: 28, gap: 3, line_gap: 1, min_area: 12 },
            Detail::Normal => Self { contrast: 28, gap: 8, line_gap: 2, min_area: 40 },
            Detail::Coarse => Self { contrast: 28, gap: 10, line_gap: 2, min_area: 900 },
        }
    }
}

/// Proporción de la imagen a partir de la cual un bloque se descarta.
///
/// Un bloque que cubre casi todo no simplifica nada: es el fondo otra vez, y
/// taparía a los demás.
const TOO_BIG: f64 = 0.95;

/// Bits que se conservan de cada canal al buscar el color de fondo.
///
/// Contar colores exactos no sirve: el fondo de una ventana lleva degradados de
/// un punto de diferencia y ninguno gana por mayoría. Agrupando de 16 en 16 sí
/// se ve cuál es la superficie dominante.
const BUCKET_BITS: u8 = 4;

/// Reduce una captura a su esquema.
///
/// Devuelve los bloques en orden de lectura, para que dos ejecuciones sobre la
/// misma imagen den exactamente lo mismo.
#[must_use]
pub fn simplify(image: &RgbaImage, options: SimplifyOptions) -> Simplified {
    Simplified { background: dominant_color(image), blocks: blocks_in(image, options, 0) }
}

/// Área a partir de la cual un bloque se trata como una superficie propia.
///
/// Una captura no tiene un fondo, sino varios anidados: el escritorio, la
/// ventana que hay encima, el panel que hay dentro. Sin esto, una ventana clara
/// sobre un escritorio oscuro sale como un único bloque de color que se traga
/// todo lo que tenía dentro. Al llegar a este tamaño se vuelve a empezar dentro
/// del bloque, con el color de fondo que mande allí.
const SURFACE_AREA: u32 = 100 * 100;

/// Cuántas veces se puede anidar el análisis.
///
/// Escritorio → ventana → panel cubre lo que se ve en la práctica; más niveles
/// solo devuelven el ruido que la simplificación venía a quitar.
const MAX_DEPTH: u8 = 2;

/// Los bloques de una imagen, ya en orden de pintado.
///
/// Una superficie va siempre antes que lo que tiene dentro, porque el editor
/// los añade en este orden y el último dibuja encima.
fn blocks_in(image: &RgbaImage, options: SimplifyOptions, depth: u8) -> Vec<Block> {
    let background = dominant_color(image);
    let mask = content_mask(image, background, options.contrast);

    let width = image.width();
    let rows: Vec<Vec<(u32, u32)>> = (0..image.height())
        .map(|y| {
            let start = (y * width) as usize;
            runs_in_row(&mask[start..start + width as usize], options.gap)
        })
        .collect();

    let limit = f64::from(width) * f64::from(image.height()) * TOO_BIG;
    let found = grow_boxes(&rows, options.line_gap).into_iter().filter(|bounds| {
        let area = bounds.width * bounds.height;
        area >= options.min_area && f64::from(area) < limit
    });

    let mut blocks = Vec::new();
    for bounds in found {
        match look_inside(image, options, depth, bounds) {
            Some((surface, inside)) => {
                blocks.push(Block { bounds, color: surface });
                blocks.extend(inside.into_iter().map(|block| Block {
                    bounds: Rect::new(
                        block.bounds.x + bounds.x,
                        block.bounds.y + bounds.y,
                        block.bounds.width,
                        block.bounds.height,
                    ),
                    color: block.color,
                }));
            }
            None => blocks.push(Block { bounds, color: average_color(image, &mask, bounds) }),
        }
    }

    blocks
}

/// Vuelve a analizar dentro de un bloque, si vale la pena.
///
/// Devuelve el color de fondo de esa zona y lo que hay encima, o `None` cuando
/// el bloque es sencillo y se queda como está: sin esa condición, un botón liso
/// se convertiría en un botón liso con un botón liso dentro.
fn look_inside(
    image: &RgbaImage,
    options: SimplifyOptions,
    depth: u8,
    bounds: Rect,
) -> Option<([u8; 3], Vec<Block>)> {
    if depth >= MAX_DEPTH || bounds.width * bounds.height < SURFACE_AREA {
        return None;
    }

    let inner = image::imageops::crop_imm(
        image,
        bounds.x.unsigned_abs(),
        bounds.y.unsigned_abs(),
        bounds.width,
        bounds.height,
    )
    .to_image();

    let blocks = blocks_in(&inner, options, depth + 1);

    // Con un solo hijo no se ha separado nada: lo que hubiera dentro sigue
    // siendo un bloque, y solo habríamos añadido un marco alrededor.
    (blocks.len() >= 2).then(|| (dominant_color(&inner), blocks))
}

/// El color que más se repite, redondeando para que los degradados no dispersen
/// el recuento.
#[must_use]
pub fn dominant_color(image: &RgbaImage) -> [u8; 3] {
    let shift = 8 - BUCKET_BITS;
    let side = 1_usize << BUCKET_BITS;

    let mut counts = vec![0_u32; side * side * side];
    let mut sums = vec![[0_u64; 3]; side * side * side];

    for pixel in image.pixels() {
        let [r, g, b, a] = pixel.0;
        if a < 128 {
            continue;
        }

        let bucket = (usize::from(r >> shift) * side + usize::from(g >> shift)) * side
            + usize::from(b >> shift);
        counts[bucket] += 1;
        sums[bucket][0] += u64::from(r);
        sums[bucket][1] += u64::from(g);
        sums[bucket][2] += u64::from(b);
    }

    let Some((bucket, total)) = counts.iter().enumerate().max_by_key(|(_, count)| **count) else {
        return [255, 255, 255];
    };
    if *total == 0 {
        return [255, 255, 255];
    }

    // Dentro del grupo ganador se devuelve la media real, no el centro del
    // grupo: si el fondo es blanco puro, el resultado tiene que ser blanco puro.
    let total = u64::from(*total);
    let mean = sums[bucket];
    [(mean[0] / total) as u8, (mean[1] / total) as u8, (mean[2] / total) as u8]
}

/// `true` en los píxeles que se apartan del fondo.
#[must_use]
pub fn content_mask(image: &RgbaImage, background: [u8; 3], contrast: u8) -> Vec<bool> {
    image
        .pixels()
        .map(|pixel| {
            let [r, g, b, a] = pixel.0;
            // Lo transparente es hueco, no contenido: taparlo con un bloque
            // inventaría algo que no se ve.
            a >= 128 && distance([r, g, b], background) > contrast
        })
        .collect()
}

/// La mayor de las tres diferencias de canal.
///
/// Se prefiere a la distancia euclídea porque un cambio fuerte en un solo canal
/// —texto azul sobre blanco— tiene que contar entero, no repartido entre tres.
fn distance(a: [u8; 3], b: [u8; 3]) -> u8 {
    a[0].abs_diff(b[0]).max(a[1].abs_diff(b[1])).max(a[2].abs_diff(b[2]))
}

/// Tramos de contenido de una fila, cosiendo los huecos cortos.
///
/// Devuelve pares `(inicio, fin)` con el fin excluido.
#[must_use]
pub fn runs_in_row(row: &[bool], gap: u32) -> Vec<(u32, u32)> {
    let mut runs: Vec<(u32, u32)> = Vec::new();

    for (x, filled) in row.iter().enumerate() {
        if !filled {
            continue;
        }

        let x = x as u32;
        match runs.last_mut() {
            // El hueco se mide desde el final del tramo anterior; `gap` es el
            // mayor hueco que todavía se cose.
            Some(last) if x.saturating_sub(last.1) <= gap => last.1 = x + 1,
            _ => runs.push((x, x + 1)),
        }
    }

    runs
}

/// Une los tramos de filas consecutivas en rectángulos.
///
/// Un tramo continúa un bloque si lo solapa horizontalmente y el bloque se tocó
/// hace menos de `line_gap` filas. Si un tramo alcanza a dos bloques, los une:
/// eran dos ramas de la misma cosa.
#[must_use]
pub fn grow_boxes(rows: &[Vec<(u32, u32)>], line_gap: u32) -> Vec<Rect> {
    let mut open: Vec<Open> = Vec::new();
    let mut done: Vec<Rect> = Vec::new();

    for (y, runs) in rows.iter().enumerate() {
        let y = y as u32;

        // Lo que lleva demasiadas filas sin tocarse ya no va a crecer más. El
        // hueco son las filas *vacías* de por medio, así que la fila siguiente
        // a la última tocada no cuenta como hueco ninguno.
        let mut still = Vec::with_capacity(open.len());
        for block in open {
            if y.saturating_sub(block.last_row).saturating_sub(1) > line_gap {
                done.push(block.finish());
            } else {
                still.push(block);
            }
        }
        open = still;

        for &(left, right) in runs {
            let touching: Vec<usize> = open
                .iter()
                .enumerate()
                .filter(|(_, block)| block.left < right && left < block.right)
                .map(|(index, _)| index)
                .collect();

            let Some(&first) = touching.first() else {
                open.push(Open { left, top: y, right, bottom: y + 1, last_row: y });
                continue;
            };

            // Absorber de atrás hacia delante para no invalidar los índices.
            for &other in touching[1..].iter().rev() {
                let absorbed = open.remove(other);
                let target = &mut open[first];
                target.left = target.left.min(absorbed.left);
                target.top = target.top.min(absorbed.top);
                target.right = target.right.max(absorbed.right);
                target.bottom = target.bottom.max(absorbed.bottom);
            }

            let target = &mut open[first];
            target.left = target.left.min(left);
            target.right = target.right.max(right);
            target.bottom = y + 1;
            target.last_row = y;
        }
    }

    done.extend(open.iter().map(Open::finish));

    // En orden de lectura para que el resultado sea el mismo en cada ejecución.
    done.sort_by_key(|rect| (rect.y, rect.x, rect.width, rect.height));
    done
}

/// Un bloque todavía creciendo, mientras se recorren las filas.
struct Open {
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
    /// Última fila en la que se le añadió algo.
    last_row: u32,
}

impl Open {
    /// Lo cierra y lo devuelve como rectángulo.
    fn finish(&self) -> Rect {
        Rect::new(self.left as i32, self.top as i32, self.right - self.left, self.bottom - self.top)
    }
}

/// Color medio del contenido que había dentro de un rectángulo.
///
/// Solo promedia los píxeles marcados como contenido: incluir el fondo que
/// rodea a una letra devolvería un gris lavado en vez del color del texto.
#[must_use]
pub fn average_color(image: &RgbaImage, mask: &[bool], bounds: Rect) -> [u8; 3] {
    let width = image.width();
    let mut sum = [0_u64; 3];
    let mut count = 0_u64;

    for y in bounds.y.unsigned_abs()..bounds.y.unsigned_abs() + bounds.height {
        for x in bounds.x.unsigned_abs()..bounds.x.unsigned_abs() + bounds.width {
            let index = (y * width + x) as usize;
            if !mask.get(index).copied().unwrap_or(false) {
                continue;
            }

            let [r, g, b, _] = image.get_pixel(x, y).0;
            sum[0] += u64::from(r);
            sum[1] += u64::from(g);
            sum[2] += u64::from(b);
            count += 1;
        }
    }

    if count == 0 {
        return [0, 0, 0];
    }

    [(sum[0] / count) as u8, (sum[1] / count) as u8, (sum[2] / count) as u8]
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    /// Un lienzo liso con rectángulos de colores encima, que es lo que una
    /// captura de interfaz es en el fondo.
    fn canvas(width: u32, height: u32, fill: [u8; 3], boxes: &[(Rect, [u8; 3])]) -> RgbaImage {
        let mut image =
            RgbaImage::from_pixel(width, height, Rgba([fill[0], fill[1], fill[2], 255]));

        for (bounds, color) in boxes {
            for y in bounds.y.unsigned_abs()..bounds.y.unsigned_abs() + bounds.height {
                for x in bounds.x.unsigned_abs()..bounds.x.unsigned_abs() + bounds.width {
                    image.put_pixel(x, y, Rgba([color[0], color[1], color[2], 255]));
                }
            }
        }

        image
    }

    #[test]
    fn the_background_is_the_colour_that_covers_most_of_the_image() {
        let image = canvas(60, 40, [240, 240, 240], &[(Rect::new(5, 5, 10, 10), [10, 10, 10])]);

        assert_eq!(dominant_color(&image), [240, 240, 240]);
    }

    #[test]
    fn a_background_with_a_gradient_still_resolves_to_one_colour() {
        // Las superficies de Windows llevan degradados de un punto de
        // diferencia; contando colores exactos ninguno ganaría por mayoría.
        let mut image = RgbaImage::from_pixel(40, 40, Rgba([250, 250, 250, 255]));
        for (index, pixel) in image.pixels_mut().enumerate() {
            let tone = 248 + (index % 3) as u8;
            *pixel = Rgba([tone, tone, tone, 255]);
        }

        let [r, g, b] = dominant_color(&image);
        assert!((248..=250).contains(&r), "salió {r}");
        assert_eq!([r, g, b], [r, r, r]);
    }

    #[test]
    fn three_separated_boxes_come_out_as_three_blocks() {
        let image = canvas(
            120,
            90,
            [255, 255, 255],
            &[
                (Rect::new(10, 10, 30, 12), [200, 30, 30]),
                (Rect::new(10, 40, 30, 12), [30, 200, 30]),
                (Rect::new(70, 40, 30, 12), [30, 30, 200]),
            ],
        );

        let result = simplify(&image, SimplifyOptions::default());

        assert_eq!(result.background, [255, 255, 255]);
        assert_eq!(result.blocks.len(), 3, "{:?}", result.blocks);
        assert_eq!(result.blocks[0].bounds, Rect::new(10, 10, 30, 12));
        assert_eq!(result.blocks[0].color, [200, 30, 30]);
    }

    #[test]
    fn the_blocks_come_back_in_reading_order() {
        // El editor los añade en este orden; que dependa del recorrido interno
        // sería una sorpresa cada vez que se tocara el algoritmo.
        let image = canvas(
            120,
            90,
            [255, 255, 255],
            &[
                (Rect::new(70, 40, 20, 12), [30, 30, 200]),
                (Rect::new(10, 40, 20, 12), [30, 200, 30]),
                (Rect::new(10, 10, 20, 12), [200, 30, 30]),
            ],
        );

        let orden: Vec<(i32, i32)> = simplify(&image, SimplifyOptions::default())
            .blocks
            .iter()
            .map(|block| (block.bounds.y, block.bounds.x))
            .collect();

        assert_eq!(orden, vec![(10, 10), (40, 10), (40, 70)]);
    }

    #[test]
    fn letters_close_together_become_one_word() {
        // Cada «letra» va separada de la siguiente por menos que `gap`.
        let letras: Vec<(Rect, [u8; 3])> =
            (0..5).map(|i| (Rect::new(10 + i * 6, 10, 4, 10), [20, 20, 20])).collect();
        let image = canvas(120, 40, [255, 255, 255], &letras);

        let result = simplify(&image, SimplifyOptions::default());

        assert_eq!(result.blocks.len(), 1, "{:?}", result.blocks);
        assert_eq!(result.blocks[0].bounds, Rect::new(10, 10, 28, 10));
    }

    #[test]
    fn two_lines_of_text_stay_apart() {
        // Es lo que da el aspecto de esquema: renglones, no un manchón.
        let image = canvas(
            120,
            60,
            [255, 255, 255],
            &[(Rect::new(10, 10, 60, 8), [20, 20, 20]), (Rect::new(10, 26, 60, 8), [20, 20, 20])],
        );

        assert_eq!(simplify(&image, SimplifyOptions::default()).blocks.len(), 2);
    }

    #[test]
    fn a_speck_is_not_a_block() {
        let image = canvas(60, 40, [255, 255, 255], &[(Rect::new(10, 10, 2, 2), [0, 0, 0])]);

        assert!(simplify(&image, SimplifyOptions::default()).blocks.is_empty());
    }

    #[test]
    fn an_image_that_is_content_edge_to_edge_yields_no_giant_block() {
        // Una fotografía no tiene fondo liso: ningún color gana de largo y todo
        // se aparta de él, así que sin este límite saldría un solo bloque del
        // tamaño de la imagen, que no simplifica nada y taparía el resto.
        let image = RgbaImage::from_fn(60, 40, |x, y| {
            Rgba([(x * 37 % 256) as u8, (y * 53 % 256) as u8, ((x + y) * 29 % 256) as u8, 255])
        });

        let bloques = simplify(&image, SimplifyOptions::default()).blocks;

        assert!(
            !bloques.iter().any(|block| block.bounds.width == 60 && block.bounds.height == 40),
            "{bloques:?}"
        );
    }

    #[test]
    fn the_colour_of_a_block_ignores_the_background_around_it() {
        // Un bloque de 30 × 12 dentro de una caja de 40 × 20: promediando toda
        // la caja, el rojo saldría lavado hacia el blanco.
        let image = canvas(60, 40, [255, 255, 255], &[(Rect::new(10, 10, 30, 12), [200, 0, 0])]);
        let mask = content_mask(&image, [255, 255, 255], 28);

        assert_eq!(average_color(&image, &mask, Rect::new(5, 5, 40, 20)), [200, 0, 0]);
    }

    #[test]
    fn transparent_pixels_are_not_content() {
        // Taparlos con un bloque inventaría algo que no se ve.
        let mut image = RgbaImage::from_pixel(20, 20, Rgba([255, 255, 255, 255]));
        image.put_pixel(5, 5, Rgba([0, 0, 0, 0]));

        assert!(!content_mask(&image, [255, 255, 255], 28)[5 * 20 + 5]);
    }

    #[test]
    fn a_gap_wider_than_allowed_splits_the_run() {
        let fila = [true, true, false, false, false, false, false, false, false, false, true];

        assert_eq!(runs_in_row(&fila, 2), vec![(0, 2), (10, 11)]);
        assert_eq!(runs_in_row(&fila, 9), vec![(0, 11)]);
    }

    #[test]
    fn a_run_that_reaches_two_blocks_joins_them() {
        // Dos columnas que se juntan más abajo, como el pie de una «U».
        let filas = vec![vec![(0, 2), (8, 10)], vec![(0, 2), (8, 10)], vec![(0, 10)]];

        assert_eq!(grow_boxes(&filas, 0), vec![Rect::new(0, 0, 10, 3)]);
    }

    /// Pinta el esquema como lo hará el editor: fondo liso y bloques encima.
    ///
    /// Es solo para poder mirarlo; en la aplicación esto lo dibuja el lienzo.
    fn render(result: &Simplified, width: u32, height: u32) -> RgbaImage {
        let [r, g, b] = result.background;
        let mut lienzo = RgbaImage::from_pixel(width, height, Rgba([r, g, b, 255]));

        for block in &result.blocks {
            let [r, g, b] = block.color;
            for y in block.bounds.y.unsigned_abs()
                ..(block.bounds.y.unsigned_abs() + block.bounds.height).min(height)
            {
                for x in block.bounds.x.unsigned_abs()
                    ..(block.bounds.x.unsigned_abs() + block.bounds.width).min(width)
                {
                    lienzo.put_pixel(x, y, Rgba([r, g, b, 255]));
                }
            }
        }

        lienzo
    }

    /// Simplifica una captura de verdad y deja el resultado para mirarlo.
    ///
    /// Los assert de arriba prueban la mecánica; que el resultado se **parezca**
    /// a un esquema solo se comprueba con los ojos. La imagen de entrada se
    /// indica en `SNAT_SIMPLIFY_INPUT` y la salida queda en
    /// `%TEMP%\snat-simplify.png`.
    #[test]
    #[ignore = "necesita una captura real en SNAT_SIMPLIFY_INPUT"]
    fn a_real_capture_becomes_a_sketch() {
        let Ok(entrada) = std::env::var("SNAT_SIMPLIFY_INPUT") else {
            eprintln!("sin SNAT_SIMPLIFY_INPUT; se omite");
            return;
        };

        let image = image::open(&entrada).unwrap().to_rgba8();
        eprintln!("{} × {}", image.width(), image.height());

        for (detail, nombre) in
            [(Detail::Fine, "fino"), (Detail::Normal, "medio"), (Detail::Coarse, "grueso")]
        {
            let result = simplify(&image, SimplifyOptions::for_detail(detail));
            let salida = std::env::temp_dir().join(format!("snat-simplify-{nombre}.png"));
            render(&result, image.width(), image.height()).save(&salida).unwrap();

            eprintln!("  {nombre}: {} bloques → {}", result.blocks.len(), salida.display());
            assert!(!result.blocks.is_empty(), "una captura de interfaz tiene contenido");
        }
    }

    #[test]
    fn more_detail_means_smaller_pieces() {
        // Es lo que el mando promete: bajar el nivel separa más y sube el
        // recuento de bloques.
        let letras: Vec<(Rect, [u8; 3])> =
            (0..6).map(|i| (Rect::new(10 + i * 12, 10, 6, 10), [20, 20, 20])).collect();
        let image = canvas(200, 40, [255, 255, 255], &letras);

        let fino = simplify(&image, SimplifyOptions::for_detail(Detail::Fine)).blocks.len();
        let normal = simplify(&image, SimplifyOptions::for_detail(Detail::Normal)).blocks.len();
        let grueso = simplify(&image, SimplifyOptions::for_detail(Detail::Coarse)).blocks.len();

        assert!(fino > grueso, "fino={fino} grueso={grueso}");
        assert!(fino >= normal && normal >= grueso, "normal={normal} fuera de orden");
    }

    #[test]
    fn the_default_is_the_middle_setting() {
        assert_eq!(SimplifyOptions::default(), SimplifyOptions::for_detail(Detail::Normal));
    }

    #[test]
    fn what_counts_as_content_does_not_depend_on_the_level() {
        // El contraste decide qué es contenido; el nivel solo decide cuánto se
        // agrupa. Mezclarlos haría que subir el detalle hiciera *desaparecer*
        // texto claro, que es justo lo contrario de lo que se pide.
        let contrastes = [Detail::Fine, Detail::Normal, Detail::Coarse]
            .map(|detail| SimplifyOptions::for_detail(detail).contrast);

        assert_eq!(contrastes[0], contrastes[1]);
        assert_eq!(contrastes[1], contrastes[2]);
    }

    #[test]
    fn an_empty_image_has_nothing_to_simplify() {
        let image = RgbaImage::from_pixel(30, 30, Rgba([12, 34, 56, 255]));
        let result = simplify(&image, SimplifyOptions::default());

        assert_eq!(result.background, [12, 34, 56]);
        assert!(result.blocks.is_empty());
    }
}
