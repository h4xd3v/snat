//! Marca de agua con el logo del usuario (HU-32).
//!
//! # Qué hace y qué no
//!
//! Compone un logo sobre una captura, en una esquina y con una transparencia.
//! No decide **si** hay que hacerlo ni de dónde sale el logo: eso vive en la
//! configuración y en el almacén de logos. Aquí solo está la parte que se puede
//! comprobar sin disco ni pantalla.
//!
//! # Por qué la colocación va aparte del pintado
//!
//! [`place`] es aritmética pura: dadas dos medidas y unos ajustes, dónde cae el
//! recuadro. [`stamp`] mueve píxeles. Separarlas permite comprobar todos los
//! casos raros —el logo más ancho que la captura, un margen que lo empuja
//! fuera, una captura de un píxel— sin construir imágenes de verdad para cada
//! uno.

use image::imageops::FilterType;
use image::{Rgba, RgbaImage};
use snat_core::{Rect, WatermarkConfig, WatermarkCorner};

/// Lado mínimo del logo estampado, en píxeles.
///
/// Por debajo de esto no se reconoce nada, y una marca que no se reconoce es
/// solo suciedad sobre la captura.
const MIN_SIDE: u32 = 8;

/// Dónde y de qué tamaño va el logo sobre una captura.
///
/// Devuelve `None` cuando no cabe: la captura o el logo son de tamaño cero, o
/// el logo escalado ocuparía tanto que taparía la captura en vez de firmarla.
///
/// El alto sale de la proporción del logo, nunca de un segundo porcentaje: un
/// logo estirado deja de ser el logo de nadie.
#[must_use]
pub fn place(capture: (u32, u32), logo: (u32, u32), config: &WatermarkConfig) -> Option<Rect> {
    let (capture_width, capture_height) = capture;
    let (logo_width, logo_height) = logo;
    if capture_width == 0 || capture_height == 0 || logo_width == 0 || logo_height == 0 {
        return None;
    }

    let scale = f64::from(config.scale.clamp(1, 50)) / 100.0;
    let width = ((f64::from(capture_width) * scale).round() as u32).max(1);
    let ratio = f64::from(logo_height) / f64::from(logo_width);
    let height = ((f64::from(width) * ratio).round() as u32).max(1);

    if width < MIN_SIDE || height < MIN_SIDE {
        return None;
    }
    // Una marca que ocupa la captura entera no es una marca.
    if width >= capture_width || height >= capture_height {
        return None;
    }

    let margin =
        (f64::from(capture_width) * f64::from(config.margin.min(25)) / 100.0).round() as u32;
    // El margen se recorta antes de usarlo: en una captura estrecha podría
    // empujar el logo fuera del borde, y ahí vale más pegarlo que perderlo.
    let margin_x = margin.min((capture_width - width) / 2);
    let margin_y = margin.min((capture_height - height) / 2);

    let (x, y) = match config.corner {
        WatermarkCorner::TopLeft => (margin_x, margin_y),
        WatermarkCorner::TopRight => (capture_width - width - margin_x, margin_y),
        WatermarkCorner::BottomLeft => (margin_x, capture_height - height - margin_y),
        WatermarkCorner::BottomRight => {
            (capture_width - width - margin_x, capture_height - height - margin_y)
        }
    };

    Some(Rect::new(x as i32, y as i32, width, height))
}

/// Estampa el logo sobre la captura, en su sitio.
///
/// Devuelve `false` —y no toca nada— si el logo no cabe. Que no quepa no es un
/// error que deba perder la captura: se anota y se entrega la imagen tal cual.
///
/// # Por qué modifica en vez de devolver
///
/// La captura de un escritorio 4K son once megas. Copiarla para devolver otra
/// copia sería tirar memoria y tiempo a cambio de nada.
pub fn stamp(capture: &mut RgbaImage, logo: &RgbaImage, config: &WatermarkConfig) -> bool {
    let Some(box_) = place(capture.dimensions(), logo.dimensions(), config) else {
        return false;
    };

    // `Lanczos3` y no `Nearest`: un logo reducido con vecino más cercano sale
    // con los bordes dentados, y es lo primero que se ve en una firma.
    let scaled = image::imageops::resize(logo, box_.width, box_.height, FilterType::Lanczos3);
    let alpha = f32::from(config.opacity.clamp(1, 100)) / 100.0;

    for (dx, dy, pixel) in scaled.enumerate_pixels() {
        let x = box_.x as u32 + dx;
        let y = box_.y as u32 + dy;

        let Rgba([r, g, b, a]) = *pixel;
        // La opacidad del ajuste se multiplica por la del propio logo: un PNG
        // con fondo transparente tiene que seguir teniéndolo.
        let mix = f32::from(a) / 255.0 * alpha;
        if mix <= 0.0 {
            continue;
        }

        let below = capture.get_pixel(x, y).0;
        let blended = [
            blend(below[0], r, mix),
            blend(below[1], g, mix),
            blend(below[2], b, mix),
            // La captura es opaca y tiene que seguir siéndolo: una marca de agua
            // no abre agujeros en lo que hay debajo.
            below[3].max((mix * 255.0).round() as u8),
        ];
        capture.put_pixel(x, y, Rgba(blended));
    }

    true
}

/// Mezcla un canal del logo sobre el de la captura.
fn blend(below: u8, above: u8, mix: f32) -> u8 {
    (f32::from(below) * (1.0 - mix) + f32::from(above) * mix).round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> WatermarkConfig {
        WatermarkConfig { enabled: true, ..WatermarkConfig::default() }
    }

    /// Logo de un color plano y opaco.
    fn logo(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_pixel(width, height, Rgba([255, 0, 0, 255]))
    }

    // --- Colocación ---

    #[test]
    fn el_logo_va_abajo_a_la_derecha_por_defecto() {
        let sitio = place((1000, 500), (100, 50), &config()).unwrap();

        // 12 % de 1000 = 120 de ancho, y 60 de alto por la proporción 1:2.
        assert_eq!(sitio.width, 120);
        assert_eq!(sitio.height, 60);
        // Margen del 2 % = 20 px desde cada borde.
        assert_eq!(sitio.x, 1000 - 120 - 20);
        assert_eq!(sitio.y, 500 - 60 - 20);
    }

    #[test]
    fn cada_esquina_deja_el_logo_donde_dice() {
        let mut ajustes = config();
        let esquinas = [
            (WatermarkCorner::TopLeft, 20, 20),
            (WatermarkCorner::TopRight, 1000 - 120 - 20, 20),
            (WatermarkCorner::BottomLeft, 20, 500 - 60 - 20),
            (WatermarkCorner::BottomRight, 1000 - 120 - 20, 500 - 60 - 20),
        ];

        for (esquina, x, y) in esquinas {
            ajustes.corner = esquina;
            let sitio = place((1000, 500), (100, 50), &ajustes).unwrap();

            assert_eq!((sitio.x, sitio.y), (x, y), "esquina {esquina:?}");
        }
    }

    #[test]
    fn el_alto_sale_de_la_proporcion_del_logo() {
        // Un logo alto y estrecho no puede salir estirado a lo ancho.
        let sitio = place((1000, 800), (50, 200), &config()).unwrap();

        assert_eq!(sitio.width, 120);
        assert_eq!(sitio.height, 480, "120 × (200/50) = 480");
    }

    #[test]
    fn un_logo_que_taparia_la_captura_no_se_coloca() {
        let mut ajustes = config();
        ajustes.scale = 50;
        // Un logo muy alto: al 50 % del ancho, su alto se saldría de la captura.
        assert_eq!(place((1000, 200), (10, 100), &ajustes), None);
    }

    #[test]
    fn un_logo_diminuto_no_se_coloca() {
        // 1 % de 200 px son 2 px: no se reconoce nada.
        let mut ajustes = config();
        ajustes.scale = 1;

        assert_eq!(place((200, 200), (100, 100), &ajustes), None);
    }

    #[test]
    fn una_captura_o_un_logo_de_tamano_cero_no_revientan() {
        assert_eq!(place((0, 100), (10, 10), &config()), None);
        assert_eq!(place((100, 0), (10, 10), &config()), None);
        assert_eq!(place((100, 100), (0, 10), &config()), None);
        assert_eq!(place((100, 100), (10, 0), &config()), None);
    }

    #[test]
    fn un_margen_enorme_pega_el_logo_al_borde_en_vez_de_perderlo() {
        let mut ajustes = config();
        ajustes.margin = 25;
        ajustes.corner = WatermarkCorner::TopLeft;

        let sitio = place((100, 100), (10, 10), &ajustes).unwrap();

        // El logo mide 12 px; el hueco a cada lado es (100-12)/2 = 44, y el
        // margen pedido son 25 px, así que cabe entero.
        assert!(sitio.x >= 0 && sitio.x + sitio.width as i32 <= 100);
        assert!(sitio.y >= 0 && sitio.y + sitio.height as i32 <= 100);
    }

    #[test]
    fn el_logo_siempre_cae_dentro_de_la_captura() {
        // Recorriendo tamaños y esquinas: lo que se coloca tiene que caber.
        let mut ajustes = config();
        for esquina in [
            WatermarkCorner::TopLeft,
            WatermarkCorner::TopRight,
            WatermarkCorner::BottomLeft,
            WatermarkCorner::BottomRight,
        ] {
            ajustes.corner = esquina;
            for escala in [5, 12, 25, 40] {
                ajustes.scale = escala;
                for (ancho, alto) in [(800u32, 600u32), (1920, 1080), (300, 900), (2558, 1280)] {
                    let Some(sitio) = place((ancho, alto), (200, 80), &ajustes) else { continue };

                    assert!(sitio.x >= 0, "{esquina:?} {escala} {ancho}x{alto}");
                    assert!(sitio.y >= 0, "{esquina:?} {escala} {ancho}x{alto}");
                    assert!(
                        sitio.x + sitio.width as i32 <= ancho as i32,
                        "se sale por la derecha: {esquina:?} {escala} {ancho}x{alto}"
                    );
                    assert!(
                        sitio.y + sitio.height as i32 <= alto as i32,
                        "se sale por abajo: {esquina:?} {escala} {ancho}x{alto}"
                    );
                }
            }
        }
    }

    // --- Estampado ---

    #[test]
    fn estampar_cambia_los_pixeles_de_la_esquina() {
        let mut captura = RgbaImage::from_pixel(1000, 500, Rgba([0, 0, 0, 255]));

        assert!(stamp(&mut captura, &logo(100, 50), &config()));

        // Dentro del recuadro hay rojo mezclado; el centro de la captura, no.
        let dentro = captura.get_pixel(1000 - 120 - 20 + 60, 500 - 60 - 20 + 30);
        assert!(dentro.0[0] > 100, "la esquina debería llevar el logo: {dentro:?}");
        assert_eq!(captura.get_pixel(10, 10).0, [0, 0, 0, 255], "el resto no se toca");
    }

    #[test]
    fn la_opacidad_se_respeta() {
        // Al 50 %, un logo rojo puro sobre negro da un rojo a media asta.
        let mut ajustes = config();
        ajustes.opacity = 50;
        let mut captura = RgbaImage::from_pixel(1000, 500, Rgba([0, 0, 0, 255]));

        stamp(&mut captura, &logo(100, 50), &ajustes);

        let dentro = captura.get_pixel(1000 - 120 - 20 + 60, 500 - 60 - 20 + 30);
        assert!((120..=136).contains(&dentro.0[0]), "esperaba ~128 y salió {}", dentro.0[0]);
    }

    #[test]
    fn un_logo_transparente_no_pinta_nada() {
        // Un PNG con fondo transparente tiene que seguir teniéndolo.
        let mut captura = RgbaImage::from_pixel(1000, 500, Rgba([0, 0, 0, 255]));
        let invisible = RgbaImage::from_pixel(100, 50, Rgba([255, 0, 0, 0]));

        stamp(&mut captura, &invisible, &config());

        let dentro = captura.get_pixel(1000 - 120 - 20 + 60, 500 - 60 - 20 + 30);
        assert_eq!(dentro.0, [0, 0, 0, 255], "un logo transparente no debe pintar");
    }

    #[test]
    fn la_captura_sigue_siendo_opaca() {
        // Una marca de agua no abre agujeros en lo que hay debajo.
        let mut captura = RgbaImage::from_pixel(1000, 500, Rgba([0, 0, 0, 255]));
        let mut ajustes = config();
        ajustes.opacity = 30;

        stamp(&mut captura, &logo(100, 50), &ajustes);

        for pixel in captura.pixels() {
            assert_eq!(pixel.0[3], 255, "la captura dejó de ser opaca");
        }
    }

    #[test]
    fn estampar_lo_que_no_cabe_no_toca_la_captura() {
        let mut captura = RgbaImage::from_pixel(1000, 200, Rgba([0, 0, 0, 255]));
        let antes = captura.clone();
        let mut ajustes = config();
        ajustes.scale = 50;

        assert!(!stamp(&mut captura, &logo(10, 100), &ajustes), "no debería caber");
        assert_eq!(captura, antes, "la captura tiene que quedar intacta");
    }
}
