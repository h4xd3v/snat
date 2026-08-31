#![allow(clippy::unwrap_used)]

//! Que nada de lo nuevo reviente ni se cuelgue.
//!
//! # Qué comprueba y qué no
//!
//! No comprueba que el resultado sea bonito: eso ya lo miran las pruebas de
//! cada módulo. Comprueba que **ninguna entrada razonable ni disparatada
//! produce un pánico**, y que las operaciones que recorren la imagen entera
//! terminan en un tiempo que no parezca un cuelgue.
//!
//! La regla de siempre: un `false` o un `Err` son respuestas; un pánico no,
//! porque se lleva la aplicación por delante y el usuario pierde su captura.
//!
//! # Por qué el tiempo también cuenta
//!
//! Una marca repetida recorre la captura entera colocando decenas de copias.
//! Con una captura 4K eso puede ser mucho trabajo, y una interfaz congelada
//! diez segundos es indistinguible de una que se ha caído.

use std::time::{Duration, Instant};

use image::{Rgba, RgbaImage};
use snat_core::{WatermarkConfig, WatermarkStyle};

/// Una captura de trabajo con contenido, no un color plano.
fn captura(ancho: u32, alto: u32) -> RgbaImage {
    let mut image = RgbaImage::from_pixel(ancho, alto, Rgba([240, 240, 245, 255]));
    for y in 0..alto {
        for x in 0..ancho {
            if (x + y) % 17 < 3 {
                image.put_pixel(x, y, Rgba([30, 40, 60, 255]));
            }
        }
    }
    image
}

fn logo(ancho: u32, alto: u32) -> RgbaImage {
    RgbaImage::from_pixel(ancho, alto, Rgba([230, 57, 70, 200]))
}

fn ajustes(estilo: WatermarkStyle) -> WatermarkConfig {
    WatermarkConfig {
        enabled: true,
        logo: Some("prueba.png".to_owned()),
        style: estilo,
        scale: estilo.suggested_scale(),
        opacity: estilo.suggested_opacity(),
        ..WatermarkConfig::default()
    }
}

#[test]
fn ningun_estilo_revienta_con_medidas_absurdas() {
    // La matriz de lo raro: capturas de un píxel, tiras de uno de ancho, logos
    // más grandes que la captura, y logos de un píxel. Cada combinación pasa
    // por los cuatro estilos.
    let medidas: &[(u32, u32)] = &[(1, 1), (1, 400), (400, 1), (3, 3), (64, 64)];
    let logos: &[(u32, u32)] = &[(1, 1), (2000, 2000), (1, 500), (500, 1), (16, 16)];

    for estilo in WatermarkStyle::ALL {
        for (ancho, alto) in medidas {
            for (lw, lh) in logos {
                let mut lienzo = captura(*ancho, *alto);
                // El valor de retorno da igual: lo que se comprueba es que
                // devuelve en vez de reventar.
                let _ =
                    snat_capture::watermark::stamp(&mut lienzo, &logo(*lw, *lh), &ajustes(*estilo));
            }
        }
    }
}

#[test]
fn ningun_estilo_revienta_con_ajustes_en_los_extremos() {
    // Los controles de la interfaz tienen tope, pero la configuración es un
    // archivo que se puede editar a mano, y ahí cabe cualquier número.
    let extremos: &[(u8, u8, u8)] =
        &[(0, 0, 0), (1, 1, 1), (100, 100, 100), (255, 255, 255), (50, 0, 25), (0, 100, 0)];

    for estilo in WatermarkStyle::ALL {
        for (scale, opacity, margin) in extremos {
            let mut lienzo = captura(200, 150);
            let config = WatermarkConfig {
                scale: *scale,
                opacity: *opacity,
                margin: *margin,
                ..ajustes(*estilo)
            };

            let _ = snat_capture::watermark::stamp(&mut lienzo, &logo(32, 16), &config);
        }
    }
}

#[test]
fn la_marca_repetida_termina_en_un_tiempo_razonable() {
    // El mosaico coloca decenas de copias recorriendo la captura entera. Sobre
    // una pantalla grande eso es trabajo de verdad, y si se va de las manos la
    // interfaz se queda congelada: para el usuario, indistinguible de un
    // cuelgue.
    //
    // El tope es generoso a propósito —no se está midiendo rendimiento fino,
    // sino que no haya un problema de orden de magnitud— y la máquina donde
    // esto corre puede estar cargada.
    const TOPE: Duration = Duration::from_secs(3);

    // Con el logo lo más pequeño que admite el ajuste, que es el peor caso: a
    // menor tamaño, más repeticiones caben y más veces se recorre la imagen.
    let mut lienzo = captura(2560, 1440);
    let config = WatermarkConfig { scale: 1, ..ajustes(WatermarkStyle::Tiled) };

    let empezado = Instant::now();
    let puesta = snat_capture::watermark::stamp(&mut lienzo, &logo(146, 72), &config);
    let tardado = empezado.elapsed();

    assert!(puesta, "el mosaico debería caber en una captura de 2560x1440");
    assert!(
        tardado < TOPE,
        "la marca repetida tardó {tardado:?} sobre una captura 4K; el tope es {TOPE:?}"
    );
}

#[test]
fn estampar_dos_veces_seguidas_no_revienta() {
    // Pasa de verdad: la vista previa y el portapapeles componen cada uno lo
    // suyo a partir de la misma captura.
    for estilo in WatermarkStyle::ALL {
        let mut lienzo = captura(300, 200);
        let config = ajustes(*estilo);

        let _ = snat_capture::watermark::stamp(&mut lienzo, &logo(40, 20), &config);
        let _ = snat_capture::watermark::stamp(&mut lienzo, &logo(40, 20), &config);
    }
}

#[test]
fn una_captura_altisima_o_anchisima_no_revienta() {
    // Una panorámica cosida puede ser muy larga en una dirección; ahí es donde
    // las cuentas de colocación se salen si están mal.
    let formatos: &[(u32, u32)] = &[(20000, 40), (40, 20000)];

    for estilo in WatermarkStyle::ALL {
        for (ancho, alto) in formatos {
            let mut lienzo = RgbaImage::from_pixel(*ancho, *alto, Rgba([200, 200, 200, 255]));
            let _ = snat_capture::watermark::stamp(&mut lienzo, &logo(64, 32), &ajustes(*estilo));
        }
    }
}
