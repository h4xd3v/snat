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
use snat_core::{Rect, WatermarkConfig, WatermarkCorner, WatermarkStyle};

/// Deja el logo sin color, conservando su transparencia.
///
/// Es lo que separa una marca de agua de una pegatina. Un logo de color vivo
/// —una firma roja, por ejemplo— sale sólido sobre el contenido por mucho que
/// se baje la opacidad, porque lo que llama la atención es el color y no la
/// densidad. En gris se lee como lo que es: algo puesto encima.
///
/// Los pesos son los de la luminancia percibida y no un promedio: el ojo ve el
/// verde mucho más claro que el azul, y promediando a partes iguales un logo
/// azul saldría más oscuro de lo que se ve y uno amarillo más claro.
fn desaturate(logo: &RgbaImage) -> RgbaImage {
    let mut gris = logo.clone();
    for pixel in gris.pixels_mut() {
        let Rgba([r, g, b, a]) = *pixel;
        let luz = (0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b))
            .round()
            .clamp(0.0, 255.0) as u8;
        *pixel = Rgba([luz, luz, luz, a]);
    }
    gris
}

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
    // Sin color cuando el estilo lo pide, y **antes** de escalar: convertir una
    // vez el logo original cuesta menos que hacerlo sobre cada repetición del
    // mosaico, que son decenas.
    let tinta = if config.style.desaturates() { desaturate(logo) } else { logo.clone() };

    match config.style {
        WatermarkStyle::Tiled => stamp_tiled(capture, &tinta, config),
        WatermarkStyle::Centered => stamp_centered(capture, &tinta, config),
        WatermarkStyle::Logo | WatermarkStyle::Discreet => stamp_corner(capture, &tinta, config),
    }
}

/// El logo en una esquina, que es la firma de toda la vida.
fn stamp_corner(capture: &mut RgbaImage, logo: &RgbaImage, config: &WatermarkConfig) -> bool {
    let Some(box_) = place(capture.dimensions(), logo.dimensions(), config) else {
        return false;
    };

    draw(capture, logo, box_, config.opacity);
    true
}

/// Una sola marca, grande, sobre el centro de la imagen.
///
/// No reutiliza [`place`] porque esa función coloca en esquinas y aquí el sitio
/// sale de otra cuenta; lo que sí comparte es el criterio de cuándo el logo no
/// cabe, para que los dos caminos se rindan igual.
fn stamp_centered(capture: &mut RgbaImage, logo: &RgbaImage, config: &WatermarkConfig) -> bool {
    let (ancho, alto) = capture.dimensions();
    let (logo_ancho, logo_alto) = logo.dimensions();
    if ancho == 0 || alto == 0 || logo_ancho == 0 || logo_alto == 0 {
        return false;
    }

    let destino_ancho = (u64::from(ancho) * u64::from(config.scale.clamp(1, 90)) / 100) as u32;
    let destino_alto =
        (u64::from(destino_ancho) * u64::from(logo_alto) / u64::from(logo_ancho)) as u32;

    if destino_ancho < MIN_SIDE || destino_alto < MIN_SIDE {
        return false;
    }
    // Que quepa entera: una marca centrada recortada por el borde se ve como un
    // error, no como una marca.
    if destino_ancho > ancho || destino_alto > alto {
        return false;
    }

    let caja = Rect {
        x: ((ancho - destino_ancho) / 2) as i32,
        y: ((alto - destino_alto) / 2) as i32,
        width: destino_ancho,
        height: destino_alto,
    };

    draw(capture, logo, caja, config.opacity);
    true
}

/// La marca repetida en diagonal por toda la imagen.
///
/// # Por qué en diagonal y no en cuadrícula
///
/// Es la disposición de los documentos marcados, y no por gusto: una cuadrícula
/// recta se confunde con el contenido —tablas, ventanas, bordes— mientras que
/// la diagonal no se parece a nada de lo que suele haber en una captura, así
/// que se lee como marca a la primera.
///
/// Cada fila impar va medio paso desplazada, que es lo que evita que las
/// repeticiones formen columnas visibles.
fn stamp_tiled(capture: &mut RgbaImage, logo: &RgbaImage, config: &WatermarkConfig) -> bool {
    let (ancho, alto) = capture.dimensions();
    let (logo_ancho, logo_alto) = logo.dimensions();
    if ancho == 0 || alto == 0 || logo_ancho == 0 || logo_alto == 0 {
        return false;
    }

    let destino_ancho = (u64::from(ancho) * u64::from(config.scale.clamp(1, 50)) / 100) as u32;
    let destino_alto =
        (u64::from(destino_ancho) * u64::from(logo_alto) / u64::from(logo_ancho)) as u32;
    if destino_ancho < MIN_SIDE || destino_alto < MIN_SIDE {
        return false;
    }

    // Separación entre repeticiones: el ancho del logo y otro tanto de aire.
    // Sin aire el mosaico se convierte en una mancha y deja de leerse.
    let paso_x = destino_ancho.saturating_mul(2).max(1);
    let paso_y = destino_alto.saturating_mul(3).max(1);

    let escalado = image::imageops::resize(logo, destino_ancho, destino_alto, FilterType::Lanczos3);

    let mut fila = 0_u32;
    let mut y = 0_i64;
    while y < i64::from(alto) {
        // Media casilla de desfase en las filas impares.
        let desfase = if fila % 2 == 1 { i64::from(paso_x) / 2 } else { 0 };
        let mut x = -i64::from(paso_x) + desfase;

        while x < i64::from(ancho) {
            let caja = Rect {
                x: i32::try_from(x).unwrap_or(i32::MAX),
                y: i32::try_from(y).unwrap_or(i32::MAX),
                width: destino_ancho,
                height: destino_alto,
            };
            draw(capture, &escalado, caja, config.opacity);
            x += i64::from(paso_x);
        }

        y += i64::from(paso_y);
        fila += 1;
    }

    true
}

/// Pinta el logo sobre la captura dentro del recuadro dado.
///
/// Recorta por su cuenta lo que se salga de la imagen, que es lo que permite al
/// mosaico empezar fuera del borde sin llevar la cuenta de los casos límite.
fn draw(capture: &mut RgbaImage, logo: &RgbaImage, box_: Rect, opacity: u8) {
    let (ancho, alto) = capture.dimensions();

    // `Lanczos3` y no `Nearest`: un logo reducido con vecino más cercano sale
    // con los bordes dentados, y es lo primero que se ve en una firma.
    let scaled = if logo.dimensions() == (box_.width, box_.height) {
        logo.clone()
    } else {
        image::imageops::resize(logo, box_.width, box_.height, FilterType::Lanczos3)
    };
    let alpha = f32::from(opacity.clamp(1, 100)) / 100.0;

    for (dx, dy, pixel) in scaled.enumerate_pixels() {
        let Some(x) = box_.x.checked_add_unsigned(dx).and_then(|v| u32::try_from(v).ok()) else {
            continue;
        };
        let Some(y) = box_.y.checked_add_unsigned(dy).and_then(|v| u32::try_from(v).ok()) else {
            continue;
        };
        if x >= ancho || y >= alto {
            continue;
        }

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
}

/// Mezcla un canal del logo sobre el de la captura.
fn blend(below: u8, above: u8, mix: f32) -> u8 {
    (f32::from(below) * (1.0 - mix) + f32::from(above) * mix).round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ajustes con el logo **a color**, que es lo que estas pruebas miden.
    ///
    /// El estilo se fija a mano en vez de heredar el de la configuración por
    /// defecto: el defecto es `Discreet`, que quita el color a propósito, y una
    /// prueba que comprueba «el rojo llegó a la esquina» no puede depender de
    /// cuál sea el estilo preferido de hoy.
    fn config() -> WatermarkConfig {
        WatermarkConfig {
            enabled: true,
            style: WatermarkStyle::Logo,
            // Y su opacidad, no la del defecto: el estilo discreto es más
            // translúcido a propósito, y heredar ese número aquí haría que estas
            // pruebas midieran una mezcla de los dos estilos.
            opacity: WatermarkStyle::Logo.suggested_opacity(),
            ..WatermarkConfig::default()
        }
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

    // --- Estilos (HU-32) ---

    #[test]
    fn el_estilo_discreto_deja_el_logo_sin_color() {
        // Es lo que separa una marca de agua de una pegatina, y lo que se pidió
        // al reportar que el logo salía «como una imagen superpuesta».
        let mut captura = RgbaImage::from_pixel(1000, 500, Rgba([0, 0, 0, 255]));
        let ajustes = WatermarkConfig { style: WatermarkStyle::Discreet, opacity: 100, ..config() };

        stamp(&mut captura, &logo(100, 50), &ajustes);

        let dentro = captura.get_pixel(1000 - 120 - 20 + 60, 500 - 60 - 20 + 30).0;
        assert!(dentro[0] > 0, "algo tenía que pintarse: {dentro:?}");
        assert_eq!(
            (dentro[0], dentro[1]),
            (dentro[1], dentro[2]),
            "los tres canales deberían ser iguales: {dentro:?}"
        );
    }

    #[test]
    fn el_estilo_con_color_conserva_el_color() {
        // La otra mitad de lo anterior: quien quiere su logo corporativo con su
        // color tiene que poder tenerlo.
        let mut captura = RgbaImage::from_pixel(1000, 500, Rgba([0, 0, 0, 255]));
        let ajustes = WatermarkConfig { style: WatermarkStyle::Logo, opacity: 100, ..config() };

        stamp(&mut captura, &logo(100, 50), &ajustes);

        let dentro = captura.get_pixel(1000 - 120 - 20 + 60, 500 - 60 - 20 + 30).0;
        assert!(dentro[0] > 200 && dentro[1] < 40, "esperaba rojo y salió {dentro:?}");
    }

    #[test]
    fn el_mosaico_marca_toda_la_imagen_y_no_solo_una_esquina() {
        // Su razón de ser: recortar una esquina no quita la marca. Si solo
        // pintara en un sitio sería el estilo de esquina con otro nombre.
        let mut captura = RgbaImage::from_pixel(800, 600, Rgba([0, 0, 0, 255]));
        let ajustes =
            WatermarkConfig { style: WatermarkStyle::Tiled, opacity: 100, scale: 14, ..config() };

        assert!(stamp(&mut captura, &logo(100, 50), &ajustes));

        // Se cuentan los cuadrantes tocados en vez de mirar un píxel concreto:
        // dónde cae cada repetición depende del paso, y fijar coordenadas ataría
        // la prueba a la disposición exacta.
        let tocado = |x0: u32, y0: u32, x1: u32, y1: u32| {
            (y0..y1).any(|y| (x0..x1).any(|x| captura.get_pixel(x, y).0[0] > 0))
        };

        assert!(tocado(0, 0, 400, 300), "el cuadrante superior izquierdo salió limpio");
        assert!(tocado(400, 0, 800, 300), "el cuadrante superior derecho salió limpio");
        assert!(tocado(0, 300, 400, 600), "el cuadrante inferior izquierdo salió limpio");
        assert!(tocado(400, 300, 800, 600), "el cuadrante inferior derecho salió limpio");
    }

    #[test]
    fn la_marca_centrada_va_en_el_centro() {
        let mut captura = RgbaImage::from_pixel(800, 600, Rgba([0, 0, 0, 255]));
        let ajustes = WatermarkConfig {
            style: WatermarkStyle::Centered,
            opacity: 100,
            scale: 40,
            ..config()
        };

        assert!(stamp(&mut captura, &logo(100, 50), &ajustes));

        assert!(captura.get_pixel(400, 300).0[0] > 0, "el centro tenía que llevar la marca");
        assert_eq!(captura.get_pixel(5, 5).0, [0, 0, 0, 255], "las esquinas no");
    }

    #[test]
    fn una_marca_centrada_que_no_cabe_no_se_pone() {
        // Recortada por el borde se vería como un error, no como una marca.
        let mut captura = RgbaImage::from_pixel(100, 40, Rgba([0, 0, 0, 255]));
        let ajustes = WatermarkConfig { style: WatermarkStyle::Centered, scale: 90, ..config() };

        // Un logo muy alto: al escalarlo al 90 % del ancho se sale por arriba.
        assert!(!stamp(&mut captura, &logo(100, 400), &ajustes));
    }

    #[test]
    fn ningun_estilo_revienta_con_una_captura_de_un_pixel() {
        // El anticrasheo de siempre, ahora por cada estilo: un `false` es una
        // respuesta y un pánico no.
        for estilo in WatermarkStyle::ALL {
            let mut captura = RgbaImage::from_pixel(1, 1, Rgba([0, 0, 0, 255]));
            let ajustes = WatermarkConfig { style: *estilo, ..config() };

            let _ = stamp(&mut captura, &logo(100, 50), &ajustes);
        }
    }

    #[test]
    fn cada_estilo_propone_una_opacidad_de_marca_de_agua() {
        // Si un estilo propusiera una opacidad alta volvería el defecto que se
        // reportó: una marca que tapa en vez de firmar.
        for estilo in WatermarkStyle::ALL {
            let sugerida = estilo.suggested_opacity();
            assert!(
                (1..=70).contains(&sugerida),
                "{estilo:?} propone {sugerida} %, que no es una marca de agua"
            );
        }
    }

    #[test]
    fn los_estilos_que_cubren_la_imagen_son_los_mas_translucidos() {
        // Una marca repetida por toda la captura con la opacidad de una firma de
        // esquina la dejaría ilegible.
        assert!(
            WatermarkStyle::Tiled.suggested_opacity() < WatermarkStyle::Logo.suggested_opacity()
        );
        assert!(
            WatermarkStyle::Centered.suggested_opacity() < WatermarkStyle::Logo.suggested_opacity()
        );
    }

    #[test]
    fn cada_estilo_se_puede_nombrar_y_explicar() {
        // La lista de la interfaz sale de aquí; un estilo sin texto saldría como
        // una opción en blanco.
        for estilo in WatermarkStyle::ALL {
            assert!(!estilo.label().trim().is_empty(), "{estilo:?} sin nombre");
            assert!(!estilo.description().trim().is_empty(), "{estilo:?} sin explicación");
        }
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
