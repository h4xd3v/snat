#![allow(clippy::unwrap_used)]

//! Genera una muestra de cada estilo de marca de agua sobre una imagen real.
//!
//! No es una prueba: no afirma nada. Es para poder **mirar** el resultado, que
//! es la única forma de juzgar si algo parece una marca de agua o una pegatina
//! encima de la captura. Los estilos se añadieron precisamente porque el
//! resultado no se veía como se esperaba, y eso ninguna aserción lo detecta.
//!
//! Se ejecuta a mano:
//!
//! ```text
//! SNAT_MUESTRA_FONDO=captura.png SNAT_MUESTRA_LOGO=logo.png \
//!   cargo test -p snat-capture --test muestras_marca -- --include-ignored --nocapture
//! ```
//!
//! Deja los PNG en `%TEMP%\snat-muestras`.

use snat_core::{WatermarkConfig, WatermarkStyle};

#[test]
#[ignore = "genera imágenes para mirarlas; necesita un fondo y un logo"]
fn una_muestra_por_estilo() {
    let Ok(fondo) = std::env::var("SNAT_MUESTRA_FONDO") else {
        eprintln!("falta SNAT_MUESTRA_FONDO");
        return;
    };
    let Ok(logo) = std::env::var("SNAT_MUESTRA_LOGO") else {
        eprintln!("falta SNAT_MUESTRA_LOGO");
        return;
    };

    let fondo = image::open(&fondo).unwrap().to_rgba8();
    let logo = image::open(&logo).unwrap().to_rgba8();

    let destino = std::env::temp_dir().join("snat-muestras");
    std::fs::create_dir_all(&destino).unwrap();

    for estilo in WatermarkStyle::ALL {
        let ajustes = WatermarkConfig {
            enabled: true,
            logo: Some("muestra.png".to_owned()),
            style: *estilo,
            scale: estilo.suggested_scale(),
            opacity: estilo.suggested_opacity(),
            ..WatermarkConfig::default()
        };

        let mut copia = fondo.clone();
        let puesta = snat_capture::watermark::stamp(&mut copia, &logo, &ajustes);

        let nombre = format!("{estilo:?}").to_lowercase();
        let ruta = destino.join(format!("marca-{nombre}.png"));
        copia.save(&ruta).unwrap();

        println!(
            "{:<10} opacidad {:>3} %  escala {:>2} %  {}  -> {}",
            nombre,
            ajustes.opacity,
            ajustes.scale,
            if puesta { "puesta" } else { "NO CABE" },
            ruta.display()
        );
    }
}
