//! Dónde va la cámara sobre el vídeo y cómo se dibuja (HU-09).
//!
//! # Todo esto es pura aritmética
//!
//! Está separado de [`super::device`] a propósito: abrir una cámara necesita una
//! cámara, y colocar un recuadro sobre otro no. Así lo que decide el resultado
//! —dónde cae, qué tamaño tiene, qué píxeles se tocan— se puede comprobar entero
//! sin hardware, alimentándolo con fotogramas inventados.
//!
//! # El formato es BGRA de principio a fin
//!
//! Es lo que entrega la captura de pantalla y lo que espera FFmpeg, así que la
//! cámara se convierte a BGRA al recogerla y aquí ya no hay conversiones.

use image::RgbaImage;
// Los ajustes de la cámara son configuración persistente y viven en el núcleo,
// igual que la calidad o la cadencia; aquí solo se usan.
pub use snat_core::{Corner, Overlay, SCALE_RANGE, Shape};

/// Lado mínimo del recuadro, en píxeles.
///
/// Por debajo no se distingue una cara, y componer algo que no se ve cuesta
/// tiempo por fotograma a cambio de nada. Pasa con un vídeo muy pequeño: una
/// región recortada a mano puede medir doscientos píxeles de ancho, y el veinte
/// por ciento de eso no es una cámara.
const MIN_SIDE: u32 = 32;

/// Grosor del contorno, como fracción del lado del recuadro.
///
/// Separa la cámara del fondo cuando los dos son oscuros. Es fijo: es un
/// acabado, no un ajuste.
const BORDER: f32 = 0.012;

/// Color del contorno: el hueso de la marca, que se lee sobre casi todo.
const BORDER_COLOR: [u8; 3] = [241, 250, 238];

/// Un recuadro dentro del vídeo, en píxeles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Box {
    /// Borde izquierdo.
    pub x: u32,
    /// Borde superior.
    pub y: u32,
    /// Anchura.
    pub width: u32,
    /// Altura.
    pub height: u32,
}

/// Un fotograma de la cámara, ya en BGRA.
#[derive(Debug, Clone)]
pub struct Frame {
    /// Anchura en píxeles.
    pub width: u32,
    /// Altura en píxeles.
    pub height: u32,
    /// Píxeles, cuatro bytes por píxel y sin relleno entre filas.
    pub pixels: Vec<u8>,
}

impl Frame {
    /// `true` si las dimensiones cuadran con los bytes que hay.
    #[must_use]
    pub fn is_sound(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.pixels.len() == self.width as usize * self.height as usize * 4
    }
}

/// Dónde cae el recuadro de la cámara sobre un vídeo del tamaño dado.
///
/// Devuelve `None` si no cabe nada razonable: un vídeo diminuto, o una cámara
/// sin dimensiones.
#[must_use]
pub fn place(video: (u32, u32), camera: (u32, u32), overlay: &Overlay) -> Option<Box> {
    let (video_width, video_height) = video;
    let (camera_width, camera_height) = camera;
    if video_width == 0 || video_height == 0 || camera_width == 0 || camera_height == 0 {
        return None;
    }

    let scale = f32::from(overlay.scale.clamp(SCALE_RANGE.0, SCALE_RANGE.1)) / 100.0;
    let width = (video_width as f32 * scale).round().max(1.0) as u32;

    let height = match overlay.shape {
        // El círculo sale de un cuadrado; ver [`Shape::Circle`].
        Shape::Circle => width,
        Shape::Rectangle => {
            let ratio = f64::from(camera_height) / f64::from(camera_width);
            ((f64::from(width) * ratio).round() as u32).max(1)
        }
    };

    // Ni tapando el vídeo entero ni tan pequeña que no se vea: ninguna de las
    // dos es poner una cámara en una esquina.
    if width >= video_width || height >= video_height {
        return None;
    }
    if width < MIN_SIDE || height < MIN_SIDE {
        return None;
    }

    let margin = (video_width as f32 * f32::from(overlay.margin) / 100.0).round() as u32;
    // El margen se recorta antes de usarlo: con un vídeo estrecho podría empujar
    // el recuadro fuera, y ahí vale más pegarlo al borde que perderlo.
    let margin_x = margin.min((video_width - width) / 2);
    let margin_y = margin.min((video_height - height) / 2);

    let (x, y) = match overlay.corner {
        Corner::TopLeft => (margin_x, margin_y),
        Corner::TopRight => (video_width - width - margin_x, margin_y),
        Corner::BottomLeft => (margin_x, video_height - height - margin_y),
        Corner::BottomRight => (video_width - width - margin_x, video_height - height - margin_y),
    };

    Some(Box { x, y, width, height })
}

/// Compone la cámara sobre un fotograma del vídeo, en su sitio.
///
/// `frame` son los píxeles del vídeo en BGRA. No hace nada —y lo dice— si el
/// fotograma de la cámara no cuadra con lo que declara, o si no hay hueco donde
/// ponerlo.
///
/// # Por qué modifica en vez de devolver
///
/// Se llama una vez por fotograma sobre un escritorio que puede ser 4K, o sea
/// once megas por vuelta. Copiar para devolver otra copia sería tirar memoria y
/// tiempo a cambio de nada.
pub fn draw(frame: &mut [u8], video: (u32, u32), camera: &Frame, overlay: &Overlay) -> bool {
    if !camera.is_sound() || frame.len() != video.0 as usize * video.1 as usize * 4 {
        return false;
    }

    let Some(spot) = place(video, (camera.width, camera.height), overlay) else {
        return false;
    };

    let scaled = fit(camera, spot, overlay.shape);
    blit(frame, video, &spot, &scaled, overlay.shape);
    true
}

/// Lleva el fotograma de la cámara al tamaño del hueco.
///
/// # El orden de los canales da igual aquí
///
/// El redimensionado trata los cuatro canales por separado, así que dar BGRA por
/// RGBA devuelve BGRA. Se hace a propósito para no recorrer la imagen dos veces
/// solo para reordenar bytes y volverlos a dejar como estaban.
fn fit(camera: &Frame, spot: Box, shape: Shape) -> RgbaImage {
    let source = RgbaImage::from_raw(camera.width, camera.height, camera.pixels.clone())
        .unwrap_or_else(|| RgbaImage::new(1, 1));

    let cropped = match shape {
        Shape::Rectangle => source,
        Shape::Circle => {
            // Al cuadrado central: es la parte donde está la cara.
            let side = camera.width.min(camera.height);
            let left = (camera.width - side) / 2;
            let top = (camera.height - side) / 2;
            image::imageops::crop_imm(&source, left, top, side, side).to_image()
        }
    };

    // `Triangle` es interpolación lineal: sobre una cara reducida a un quinto,
    // el vecino más cercano deja los bordes dentados y se nota mucho en vídeo.
    image::imageops::resize(
        &cropped,
        spot.width,
        spot.height,
        image::imageops::FilterType::Triangle,
    )
}

/// Vuelca el recuadro ya escalado sobre el fotograma del vídeo.
fn blit(frame: &mut [u8], video: (u32, u32), spot: &Box, scaled: &RgbaImage, shape: Shape) {
    let border = (spot.width.min(spot.height) as f32 * BORDER).round().max(1.0);
    // Centro y radio del círculo, en coordenadas del recuadro.
    let centre = (spot.width as f32 / 2.0, spot.height as f32 / 2.0);
    let radius = centre.0.min(centre.1);

    for row in 0..spot.height {
        for column in 0..spot.width {
            let coverage = match shape {
                Shape::Rectangle => 1.0,
                Shape::Circle => {
                    let dx = column as f32 + 0.5 - centre.0;
                    let dy = row as f32 + 0.5 - centre.1;
                    // Un píxel de transición en el borde: sin él, el círculo
                    // queda con los dientes de sierra a la vista.
                    (radius - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0)
                }
            };
            if coverage <= 0.0 {
                continue;
            }

            let source = scaled.get_pixel(column, row).0;
            // El contorno se pinta encima de la propia imagen: así no hace falta
            // reservar sitio para él ni encoger la cámara.
            let on_border = match shape {
                Shape::Rectangle => {
                    let from_edge =
                        column.min(row).min(spot.width - 1 - column).min(spot.height - 1 - row);
                    (from_edge as f32) < border
                }
                Shape::Circle => {
                    let dx = column as f32 + 0.5 - centre.0;
                    let dy = row as f32 + 0.5 - centre.1;
                    (dx * dx + dy * dy).sqrt() > radius - border
                }
            };

            let ink = if on_border {
                [BORDER_COLOR[2], BORDER_COLOR[1], BORDER_COLOR[0]]
            } else {
                [source[0], source[1], source[2]]
            };

            let at = ((spot.y + row) as usize * video.0 as usize + (spot.x + column) as usize) * 4;
            let Some(target) = frame.get_mut(at..at + 4) else { continue };

            for channel in 0..3 {
                target[channel] = mix(target[channel], ink[channel], coverage);
            }
            // El vídeo va sin transparencia; dejarla a tope evita que un códec
            // que sí la mire se encuentre un agujero.
            target[3] = 255;
        }
    }
}

/// Mezcla dos valores de canal según cuánto cubre el de arriba.
fn mix(below: u8, above: u8, coverage: f32) -> u8 {
    let value = f32::from(below) * (1.0 - coverage) + f32::from(above) * coverage;
    value.round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIDEO: (u32, u32) = (1920, 1080);
    const CAMERA: (u32, u32) = (1280, 720);

    /// Un fotograma de cámara de un color plano.
    fn camera(colour: [u8; 3]) -> Frame {
        let pixels =
            (0..CAMERA.0 * CAMERA.1).flat_map(|_| [colour[0], colour[1], colour[2], 255]).collect();
        Frame { width: CAMERA.0, height: CAMERA.1, pixels }
    }

    /// Un fotograma de vídeo negro.
    fn video() -> Vec<u8> {
        vec![0_u8; VIDEO.0 as usize * VIDEO.1 as usize * 4]
    }

    /// El píxel del fotograma en esa posición, en BGRA.
    fn pixel(frame: &[u8], x: u32, y: u32) -> [u8; 4] {
        let at = (y as usize * VIDEO.0 as usize + x as usize) * 4;
        [frame[at], frame[at + 1], frame[at + 2], frame[at + 3]]
    }

    #[test]
    fn la_camara_ocupa_la_fraccion_pedida() {
        let spot =
            place(VIDEO, CAMERA, &Overlay { scale: 25, ..Default::default() }).expect("cabe");

        assert_eq!(spot.width, 480, "un cuarto de 1920");
    }

    #[test]
    fn un_rectangulo_conserva_la_proporcion_de_la_camara() {
        // Estirar una cara para que quepa en un hueco es peor que hacerla más
        // pequeña.
        let spot = place(VIDEO, CAMERA, &Overlay::default()).expect("cabe");
        let proporcion = f64::from(spot.width) / f64::from(spot.height);

        assert!((proporcion - 16.0 / 9.0).abs() < 0.02, "salió {proporcion}");
    }

    #[test]
    fn un_circulo_es_tan_alto_como_ancho() {
        let spot = place(VIDEO, CAMERA, &Overlay { shape: Shape::Circle, ..Default::default() })
            .expect("cabe");

        assert_eq!(spot.width, spot.height);
    }

    #[test]
    fn cada_esquina_es_una_esquina_distinta() {
        let esquinas = [Corner::TopLeft, Corner::TopRight, Corner::BottomLeft, Corner::BottomRight];
        let sitios: Vec<_> = esquinas
            .iter()
            .map(|corner| {
                let spot = place(VIDEO, CAMERA, &Overlay { corner: *corner, ..Default::default() })
                    .expect("cabe");
                (spot.x, spot.y)
            })
            .collect();

        let unicos: std::collections::HashSet<_> = sitios.iter().collect();
        assert_eq!(unicos.len(), 4, "hay esquinas que coinciden: {sitios:?}");
    }

    #[test]
    fn la_esquina_de_arriba_a_la_izquierda_esta_arriba_a_la_izquierda() {
        let spot = place(VIDEO, CAMERA, &Overlay { corner: Corner::TopLeft, ..Default::default() })
            .expect("cabe");

        assert!(spot.x < VIDEO.0 / 2 && spot.y < VIDEO.1 / 2, "salió en {spot:?}");
    }

    #[test]
    fn el_recuadro_no_se_sale_del_video() {
        // Es lo que separa una cámara compuesta de un vídeo corrupto: escribir
        // fuera del fotograma desplazaría todo lo que viene detrás.
        for corner in [Corner::TopLeft, Corner::TopRight, Corner::BottomLeft, Corner::BottomRight] {
            for scale in [8_u8, 20, 50] {
                let overlay = Overlay { corner, scale, margin: 30, ..Default::default() };
                let spot = place(VIDEO, CAMERA, &overlay).expect("cabe");

                assert!(spot.x + spot.width <= VIDEO.0, "{spot:?} se sale por la derecha");
                assert!(spot.y + spot.height <= VIDEO.1, "{spot:?} se sale por abajo");
            }
        }
    }

    #[test]
    fn un_tamano_absurdo_se_recorta_al_rango() {
        let enorme = place(VIDEO, CAMERA, &Overlay { scale: 200, ..Default::default() });
        let diminuto = place(VIDEO, CAMERA, &Overlay { scale: 0, ..Default::default() });

        let ancho = |percent: u8| (VIDEO.0 as f32 * f32::from(percent) / 100.0).round() as u32;
        assert_eq!(enorme.expect("cabe").width, ancho(SCALE_RANGE.1));
        assert_eq!(diminuto.expect("cabe").width, ancho(SCALE_RANGE.0));
    }

    #[test]
    fn en_un_video_diminuto_no_se_pone_camara() {
        // Un quinto de diez píxeles son dos: no se vería nada, y componerlo
        // costaría tiempo por fotograma a cambio de nada.
        assert!(place((10, 10), CAMERA, &Overlay::default()).is_none());
    }

    #[test]
    fn en_un_video_pequeno_la_camara_tiene_que_seguir_viendose() {
        // El límite es el tamaño del recuadro, no el del vídeo: en una región
        // recortada a mano de 400 px, un quinto son 80 y eso sí se ve.
        let spot = place((400, 300), CAMERA, &Overlay::default()).expect("cabe");

        assert!(spot.width >= MIN_SIDE && spot.height >= MIN_SIDE, "salió {spot:?}");
    }

    #[test]
    fn una_camara_sin_dimensiones_no_se_coloca() {
        assert!(place(VIDEO, (0, 0), &Overlay::default()).is_none());
    }

    #[test]
    fn la_camara_se_ve_en_el_video() {
        let mut frame = video();
        let dibujado = draw(&mut frame, VIDEO, &camera([10, 200, 30]), &Overlay::default());
        let spot = place(VIDEO, CAMERA, &Overlay::default()).expect("cabe");

        assert!(dibujado);
        // El centro del recuadro tiene que llevar el color de la cámara.
        let centro = pixel(&frame, spot.x + spot.width / 2, spot.y + spot.height / 2);
        assert_eq!([centro[0], centro[1], centro[2]], [10, 200, 30]);
    }

    #[test]
    fn fuera_del_recuadro_el_video_no_se_toca() {
        let mut frame = video();
        draw(&mut frame, VIDEO, &camera([10, 200, 30]), &Overlay::default());

        // La esquina contraria a la del recuadro.
        assert_eq!(pixel(&frame, 0, 0), [0, 0, 0, 0]);
    }

    #[test]
    fn el_contorno_rodea_la_camara() {
        // Sin él, una cara oscura sobre un fondo oscuro no se distingue.
        let mut frame = video();
        draw(&mut frame, VIDEO, &camera([0, 0, 0]), &Overlay::default());
        let spot = place(VIDEO, CAMERA, &Overlay::default()).expect("cabe");

        let borde = pixel(&frame, spot.x, spot.y + spot.height / 2);
        assert_eq!([borde[2], borde[1], borde[0]], BORDER_COLOR, "el borde izquierdo");
    }

    #[test]
    fn el_circulo_deja_las_esquinas_sin_tocar() {
        let mut frame = video();
        let overlay =
            Overlay { shape: Shape::Circle, corner: Corner::TopLeft, ..Default::default() };
        draw(&mut frame, VIDEO, &camera([10, 200, 30]), &overlay);
        let spot = place(VIDEO, CAMERA, &overlay).expect("cabe");

        // La esquina del recuadro queda fuera del círculo.
        assert_eq!(pixel(&frame, spot.x, spot.y), [0, 0, 0, 0]);
        // Y el centro sí está pintado.
        let centro = pixel(&frame, spot.x + spot.width / 2, spot.y + spot.height / 2);
        assert_eq!([centro[0], centro[1], centro[2]], [10, 200, 30]);
    }

    #[test]
    fn un_fotograma_de_camara_que_miente_no_se_dibuja() {
        // Dibujar leyendo más bytes de los que hay sería leer memoria ajena.
        let mut frame = video();
        let cojo = Frame { width: 640, height: 480, pixels: vec![0; 100] };

        assert!(!draw(&mut frame, VIDEO, &cojo, &Overlay::default()));
    }

    #[test]
    fn un_fotograma_de_video_que_no_cuadra_no_se_toca() {
        let mut frame = vec![0_u8; 100];

        assert!(!draw(&mut frame, VIDEO, &camera([1, 2, 3]), &Overlay::default()));
        assert!(frame.iter().all(|byte| *byte == 0));
    }

    #[test]
    fn el_video_sale_opaco() {
        // La captura entrega alfa a cero en algunas ventanas; si se dejara, un
        // códec que mire la transparencia vería un agujero donde está la cara.
        let mut frame = video();
        draw(&mut frame, VIDEO, &camera([10, 200, 30]), &Overlay::default());
        let spot = place(VIDEO, CAMERA, &Overlay::default()).expect("cabe");

        assert_eq!(pixel(&frame, spot.x + spot.width / 2, spot.y + spot.height / 2)[3], 255);
    }

    #[test]
    fn componer_no_cambia_el_tamano_del_fotograma() {
        // Si cambiara, FFmpeg partiría los siguientes por donde no toca y el
        // vídeo entero saldría torcido.
        let mut frame = video();
        let antes = frame.len();
        draw(&mut frame, VIDEO, &camera([10, 200, 30]), &Overlay::default());

        assert_eq!(frame.len(), antes);
    }
}
