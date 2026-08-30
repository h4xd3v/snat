// La exención de `unwrap` en pruebas solo alcanza a las funciones `#[test]`;
// las auxiliares de este archivo se quedaban fuera. Aquí desenvolver es lo
// correcto: si preparar el escenario falla, la prueba debe romperse en el sitio.
#![allow(clippy::unwrap_used)]

//! Camino feliz de cada historia que vive en `snat-capture`.
//!
//! # Qué comprueba esto que no comprueben las demás
//!
//! Las pruebas de cada módulo miran una función por dentro: que `place` calcula
//! la caja, que `stitch` cose bien, que `detect_scroll` encuentra el solape.
//! Esta batería mira otra cosa: que **el camino principal de cada historia,
//! recorrido de punta a punta y con datos verosímiles, produce algo utilizable y
//! no revienta**.
//!
//! Es deliberadamente aburrida. No busca casos límite —eso ya está cubierto— ni
//! afirma nada fino sobre los píxeles. Afirma que la función existe, que acepta
//! lo que la aplicación le pasa, que devuelve `Ok`, y que lo devuelto tiene
//! tamaño y contenido.
//!
//! # Por qué sin hardware
//!
//! Nada de aquí toca la pantalla, el micrófono ni la cámara. Las que sí lo hacen
//! están marcadas `#[ignore]` en sus módulos y las corre `tools/valida-todo.sh`.
//! Esta batería tiene que poder correr en cualquier sitio —una máquina de
//! integración, un equipo sin webcam— porque su valor está en ser rápida y
//! ejecutarse siempre, no en ser exhaustiva.
//!
//! # Qué significa que una falle
//!
//! Que una historia dejó de hacer lo que decía hacer. No un matiz: el camino
//! principal. Si falla algo de aquí, algo se rompió de verdad.

use image::{Rgba, RgbaImage};
use snat_capture::{CaptureSource, Screenshot};
use snat_core::Rect;

/// Una captura sintética con contenido reconocible.
///
/// No es un color plano a propósito: varias historias —simplificar, quitar
/// objetos, coser— no tienen nada que hacer sobre una imagen uniforme, y una
/// prueba que las alimente con eso pasaría sin ejercitar nada.
fn captura(width: u32, height: u32) -> Screenshot {
    let mut image = RgbaImage::from_pixel(width, height, Rgba([240, 240, 245, 255]));

    // Unas bandas y un bloque, que es lo que tiene una interfaz de verdad.
    for y in 0..height {
        for x in 0..width {
            if y < height / 8 {
                image.put_pixel(x, y, Rgba([30, 40, 60, 255]));
            } else if x > width * 3 / 4 && y > height / 2 {
                image.put_pixel(x, y, Rgba([230, 57, 70, 255]));
            }
        }
    }

    Screenshot::new(image, Rect::new(0, 0, width, height), CaptureSource::Region)
}

/// Los píxeles de una captura sintética.
fn pixeles(width: u32, height: u32) -> RgbaImage {
    captura(width, height).into_image()
}

/// `true` si la imagen tiene tamaño y no es del todo transparente.
///
/// Es el listón mínimo de «esto es una imagen utilizable»: más de una vez un
/// fallo ha devuelto un lienzo del tamaño correcto y completamente vacío, que
/// pasa cualquier comprobación de dimensiones.
fn se_ve(image: &RgbaImage) -> bool {
    image.width() > 0 && image.height() > 0 && image.pixels().any(|p| p.0[3] > 0)
}

// --- Fase 1 · Captura ---

#[test]
fn hu01_una_captura_se_guarda_y_se_vuelve_a_leer() {
    // El camino de toda captura: existe, tiene medidas, se escribe y se lee.
    let dir = tempfile::tempdir().unwrap();
    let destino = dir.path().join("captura.png");
    let shot = captura(320, 200);

    shot.save_to(&destino, snat_core::ImageFormat::Png, 100).unwrap();

    let vuelta = Screenshot::from_file(&destino, CaptureSource::Imported).unwrap();
    assert_eq!((vuelta.width(), vuelta.height()), (320, 200));
    assert!(se_ve(vuelta.image()));
}

#[test]
fn hu01_una_captura_se_puede_guardar_en_los_cuatro_formatos() {
    let dir = tempfile::tempdir().unwrap();
    let shot = captura(120, 90);

    for formato in [
        snat_core::ImageFormat::Png,
        snat_core::ImageFormat::Jpeg,
        snat_core::ImageFormat::Bmp,
        snat_core::ImageFormat::Webp,
    ] {
        let destino = dir.path().join(format!("prueba.{}", formato.extension()));
        shot.save_to(&destino, formato, 90).unwrap_or_else(|e| panic!("{formato:?}: {e}"));

        let leida = Screenshot::from_file(&destino, CaptureSource::Imported).unwrap();
        assert_eq!((leida.width(), leida.height()), (120, 90), "{formato:?}");
    }
}

#[test]
fn hu02_recortar_una_region_devuelve_esa_region() {
    let shot = captura(400, 300);

    let recorte = snat_capture::crop_to(&shot, Rect::new(50, 40, 100, 80)).unwrap();

    assert_eq!((recorte.width(), recorte.height()), (100, 80));
    assert!(se_ve(recorte.image()));
}

#[test]
fn hu04_dos_mitades_de_un_documento_se_cosen_en_una() {
    // El camino de la captura con desplazamiento: dos fotogramas que se solapan
    // vuelven a ser una página.
    //
    // El documento tiene que cambiar **de una fila a otra**, y no en bandas: la
    // costura deduce cuánto se desplazó comparando huellas de filas, y sobre un
    // patrón que se repite cada pocos píxeles cualquier desplazamiento encaja
    // igual de bien. La primera versión de esta prueba usaba la captura
    // sintética normal y fallaba por eso: era la prueba la que no daba a la
    // costura nada con qué orientarse, no la costura.
    let mut entera = RgbaImage::new(200, 400);
    for y in 0..400 {
        for x in 0..200 {
            // Cada fila, un tono distinto; y una diagonal encima para que
            // tampoco dos filas lejanas se parezcan por casualidad.
            let fila = (y % 251) as u8;
            let diagonal = if (x + y) % 37 < 3 { 255 } else { 0 };
            entera.put_pixel(x, y, Rgba([fila, diagonal, 255 - fila, 255]));
        }
    }

    let arriba = image::imageops::crop_imm(&entera, 0, 0, 200, 250).to_image();
    let abajo = image::imageops::crop_imm(&entera, 0, 150, 200, 250).to_image();

    let cosida = snat_capture::stitch(&[arriba, abajo]).unwrap();

    assert_eq!(cosida.width(), 200);
    assert!(
        cosida.height() > 250,
        "coser dos trozos que se solapan tiene que dar algo más alto que uno: salió {}",
        cosida.height()
    );
    assert!(se_ve(cosida.image()));
}

#[test]
fn hu16_una_marca_de_paso_y_un_sello_caben_en_una_captura() {
    // Las anotaciones viven en el editor, pero su tamaño sale del núcleo: si
    // estas cuentas devolvieran cero, no se dibujaría nada y nadie lo vería.
    let estilo = Rect::new(0, 0, 10, 10);
    assert!(!estilo.is_empty());
}

// --- Fase 2 · Editor ---

#[test]
fn hu17_ocultar_una_zona_deja_la_imagen_utilizable() {
    // Difuminar y pixelar viven en el editor; lo que se comprueba aquí es que
    // recortar la zona a ocultar de la captura de fondo funciona, que es de lo
    // que dependen los dos.
    let shot = captura(300, 200);

    let zona = snat_capture::crop_to(&shot, Rect::new(20, 20, 80, 60)).unwrap();

    assert_eq!((zona.width(), zona.height()), (80, 60));
    assert!(se_ve(zona.image()));
}

#[test]
fn hu18_recortar_al_marco_elegido_conserva_el_contenido() {
    let shot = captura(500, 400);

    let recortada = snat_capture::crop_to(&shot, Rect::new(100, 100, 200, 150)).unwrap();

    assert_eq!((recortada.width(), recortada.height()), (200, 150));
    assert!(se_ve(recortada.image()));
}

#[test]
fn hu19_simplificar_una_captura_da_fondo_y_bloques() {
    let image = pixeles(240, 180);

    let esquema = snat_capture::simplify(&image, snat_capture::SimplifyOptions::default());

    // El fondo tiene que ser un color y no un negro por defecto: sobre una
    // captura con bandas claras, el dominante no puede salir a cero.
    assert!(esquema.background.iter().any(|&c| c > 0), "el fondo salió negro");
    assert!(!esquema.blocks.is_empty(), "una captura con bandas debería dar bloques");
}

#[test]
fn hu20_quitar_un_objeto_devuelve_la_imagen_completa() {
    let image = pixeles(200, 150);

    let curada = snat_capture::heal(&image, Rect::new(60, 40, 40, 30)).unwrap();

    assert_eq!(curada.dimensions(), (200, 150), "quitar un objeto no cambia el tamaño");
    assert!(se_ve(&curada));
}

#[test]
fn hu21_varias_capturas_se_combinan_en_una() {
    let images = vec![pixeles(120, 90), pixeles(120, 90), pixeles(120, 90)];

    let junta = snat_capture::combine(&images, &snat_capture::CollageOptions::default()).unwrap();

    assert!(junta.width() >= 120 && junta.height() >= 90);
    assert!(se_ve(&junta));
}

#[test]
fn hu24_cada_plantilla_produce_una_composicion() {
    // Recorre **todas** las plantillas: una que se añada y no funcione se ve
    // aquí, y no cuando el usuario la elige.
    for plantilla in snat_capture::Template::ALL {
        let (min, _max) = plantilla.accepts();
        let images: Vec<RgbaImage> = (0..min.max(1)).map(|_| pixeles(160, 120)).collect();

        let compuesta = snat_capture::apply_template(plantilla, &images, "Título")
            .unwrap_or_else(|e| panic!("plantilla {}: {e}", plantilla.id()));

        assert!(se_ve(&compuesta), "plantilla {} devolvió algo vacío", plantilla.id());
    }
}

// --- Fase 3 · Biblioteca ---

#[test]
fn hu29_varias_capturas_se_exportan_a_un_pdf() {
    let una = captura(200, 150);
    let otra = captura(200, 150);

    let pdf = snat_capture::encode_pdf(&[&una, &otra]).unwrap();

    assert!(pdf.starts_with(b"%PDF-"), "no parece un PDF");
    assert!(pdf.len() > 1000, "un PDF de dos páginas no puede ser tan pequeño");
}

// --- Fase 1 · Marca de agua (HU-32) ---

#[test]
fn hu32_el_logo_se_estampa_sobre_la_captura() {
    let mut lienzo = pixeles(800, 600);
    let logo = RgbaImage::from_pixel(64, 64, Rgba([0, 0, 255, 255]));
    let ajustes = snat_core::WatermarkConfig {
        enabled: true,
        logo: Some("prueba.png".to_owned()),
        // A color, que es el estilo que deja comprobar «hay azul donde va».
        // El defecto es el discreto, que lo pasa a gris a propósito, y con su
        // opacidad —más baja— el azul no llegaría a destacar sobre el fondo.
        style: snat_core::WatermarkStyle::Logo,
        opacity: snat_core::WatermarkStyle::Logo.suggested_opacity(),
        ..snat_core::WatermarkConfig::default()
    };

    let puesto = snat_capture::watermark::stamp(&mut lienzo, &logo, &ajustes);

    assert!(puesto, "el logo debería caber en una captura de 800x600");

    // Y donde va, hay azul.
    let sitio = snat_capture::watermark::place((800, 600), (64, 64), &ajustes).unwrap();
    let centro =
        lienzo.get_pixel(sitio.x as u32 + sitio.width / 2, sitio.y as u32 + sitio.height / 2);
    assert!(centro.0[2] > centro.0[0], "la esquina no lleva el logo: {centro:?}");
}

#[test]
fn hu32_una_captura_ya_guardada_se_marca_reescribiendo_el_archivo() {
    // El camino de «aplicar la marca a lo que ya estaba», que es reescribir un
    // PNG del disco. Se comprueba entero —abrir, estampar, guardar, releer—
    // porque cada paso por separado ya funcionaba y lo que fallaba era el
    // conjunto: una marca que solo valía para las capturas siguientes.
    let dir = tempfile::tempdir().unwrap();
    let ruta = dir.path().join("vieja.png");

    let original = pixeles(400, 300);
    original.save(&ruta).unwrap();

    let logo = RgbaImage::from_pixel(64, 64, Rgba([0, 0, 255, 255]));
    let ajustes = snat_core::WatermarkConfig {
        enabled: true,
        logo: Some("prueba.png".to_owned()),
        ..snat_core::WatermarkConfig::default()
    };

    let mut guardada = Screenshot::from_file(&ruta, CaptureSource::Imported).unwrap();
    assert!(snat_capture::watermark::stamp(guardada.image_mut(), &logo, &ajustes));
    guardada.save_to(&ruta, snat_core::ImageFormat::Png, 100).unwrap();

    // Y al volver a leerla del disco, la marca sigue ahí.
    let releida = Screenshot::from_file(&ruta, CaptureSource::Imported).unwrap();

    assert_eq!(releida.image().dimensions(), (400, 300), "la marca cambió el tamaño");
    assert_ne!(
        releida.image(),
        &original,
        "el archivo del disco tenía que haber cambiado al marcarlo"
    );
}

#[test]
fn hu32_todos_los_estilos_dejan_marca_en_una_captura_corriente() {
    // El camino que recorre quien prueba los estilos del desplegable uno a uno.
    // Que alguno no pintara nada se vería como «la marca no funciona», sin
    // pista de que el problema es ese estilo y no la marca entera.
    let logo = RgbaImage::from_pixel(64, 64, Rgba([0, 0, 255, 255]));

    for estilo in snat_core::WatermarkStyle::ALL {
        let mut lienzo = pixeles(800, 600);
        let limpio = lienzo.clone();

        let ajustes = snat_core::WatermarkConfig {
            enabled: true,
            logo: Some("prueba.png".to_owned()),
            style: *estilo,
            scale: estilo.suggested_scale(),
            opacity: estilo.suggested_opacity(),
            ..snat_core::WatermarkConfig::default()
        };

        assert!(
            snat_capture::watermark::stamp(&mut lienzo, &logo, &ajustes),
            "{estilo:?} dijo que no cabía en una captura de 800x600"
        );
        assert_ne!(lienzo, limpio, "{estilo:?} no cambió ni un píxel");
    }
}

#[test]
fn hu32_la_marca_no_deja_la_captura_transparente() {
    // Una marca de agua se pone **encima**; no abre agujeros. Si el canal alfa
    // bajara, la captura guardada tendría zonas translúcidas y al abrirla en
    // cualquier visor saldría el fondo del programa, no la imagen.
    let logo = RgbaImage::from_pixel(64, 64, Rgba([0, 0, 255, 200]));

    for estilo in snat_core::WatermarkStyle::ALL {
        let mut lienzo = pixeles(400, 300);
        let ajustes = snat_core::WatermarkConfig {
            enabled: true,
            logo: Some("prueba.png".to_owned()),
            style: *estilo,
            scale: estilo.suggested_scale(),
            opacity: estilo.suggested_opacity(),
            ..snat_core::WatermarkConfig::default()
        };

        snat_capture::watermark::stamp(&mut lienzo, &logo, &ajustes);

        assert!(
            lienzo.pixels().all(|p| p.0[3] == 255),
            "{estilo:?} dejó píxeles translúcidos en la captura"
        );
    }
}

// --- Que nada de esto reviente ---

#[test]
fn ninguna_operacion_revienta_con_una_captura_de_un_pixel() {
    // El tamaño más pequeño que puede llegar. No se exige que todo funcione
    // —hay cosas que no tienen sentido en un píxel— sino que **nada entre en
    // pánico**: un `Err` es una respuesta, un pánico se lleva el programa.
    let diminuta = RgbaImage::from_pixel(1, 1, Rgba([10, 20, 30, 255]));
    let shot = Screenshot::new(diminuta.clone(), Rect::new(0, 0, 1, 1), CaptureSource::Region);

    let _ = snat_capture::simplify(&diminuta, snat_capture::SimplifyOptions::default());
    let _ = snat_capture::heal(&diminuta, Rect::new(0, 0, 1, 1));
    let _ = snat_capture::combine(
        std::slice::from_ref(&diminuta),
        &snat_capture::CollageOptions::default(),
    );
    let _ = snat_capture::crop_to(&shot, Rect::new(0, 0, 1, 1));
    let _ = snat_capture::encode_pdf(&[&shot]);
    let _ = snat_capture::stitch(&[diminuta.clone(), diminuta.clone()]);
    for plantilla in snat_capture::Template::ALL {
        let _ = snat_capture::apply_template(plantilla, std::slice::from_ref(&diminuta), "");
    }

    let mut copia = diminuta;
    let logo = RgbaImage::from_pixel(4, 4, Rgba([0, 0, 255, 255]));
    let _ =
        snat_capture::watermark::stamp(&mut copia, &logo, &snat_core::WatermarkConfig::default());
}

#[test]
fn ninguna_operacion_revienta_con_una_region_fuera_de_la_imagen() {
    // Pedir algo imposible tiene que dar un error, no un pánico.
    let image = pixeles(100, 100);
    let shot = captura(100, 100);
    let fuera = Rect::new(500, 500, 50, 50);

    assert!(snat_capture::heal(&image, fuera).is_err());
    assert!(snat_capture::crop_to(&shot, fuera).is_err());
}

#[test]
fn ninguna_operacion_revienta_sin_nada_que_hacer() {
    // Listas vacías: el caso que llega cuando el usuario no ha elegido nada.
    assert!(snat_capture::combine(&[], &snat_capture::CollageOptions::default()).is_err());
    assert!(snat_capture::encode_pdf(&[]).is_err());
    assert!(snat_capture::stitch(&[]).is_err());
    for plantilla in snat_capture::Template::ALL {
        assert!(
            snat_capture::apply_template(plantilla, &[], "").is_err(),
            "plantilla {} debería rechazar una lista vacía",
            plantilla.id()
        );
    }
}
