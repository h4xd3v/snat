#![allow(clippy::unwrap_used)]

//! Camino feliz de la biblioteca (HU-25, HU-26).
//!
//! # Qué comprueba
//!
//! El ciclo entero de una captura vista desde la galería: entra, se busca, se
//! etiqueta, se marca como favorita, se le guarda el texto reconocido, y sale.
//! Cada paso ya tiene sus pruebas; lo que falta es recorrerlos **en el orden en
//! que los recorre una persona** y comprobar que el resultado sigue siendo
//! coherente al final.
//!
//! Es donde aparecen los fallos de estado: una etiqueta que sobrevive a la
//! captura que la llevaba, un favorito que se pierde al reindexar, un contador
//! que no baja al borrar.

use chrono::{Local, TimeZone as _};
use snat_library::{Library, NewCapture, Query};
use std::path::PathBuf;

fn ficha(nombre: &str, hora: u32) -> NewCapture {
    NewCapture {
        path: PathBuf::from(format!(r"C:\Capturas\{nombre}.png")),
        thumbnail: Some(PathBuf::from(format!(r"C:\Capturas\.mini\{nombre}.png"))),
        captured_at: Local.with_ymd_and_hms(2026, 8, 29, hora, 0, 0).unwrap(),
        source: "Pantalla principal".to_owned(),
        width: 1920,
        height: 1080,
        bytes: 512_000,
    }
}

#[test]
fn hu25_el_ciclo_de_una_captura_de_principio_a_fin() {
    let library = Library::open_in_memory().unwrap();

    // 1. Entra.
    let id = library.record(&ficha("reunion", 9)).unwrap();
    assert_eq!(library.count().unwrap(), 1);

    // 2. Se encuentra buscándola.
    let encontradas =
        library.list(&Query { text: Some("reunion".into()), ..Query::all() }).unwrap();
    assert_eq!(encontradas.len(), 1);
    assert_eq!(encontradas[0].id, id);

    // 3. Se lee entera.
    let capture = library.get(id).unwrap();
    assert_eq!((capture.width, capture.height), (1920, 1080));
    assert_eq!(capture.source, "Pantalla principal");

    // 4. Se sale.
    library.forget(id).unwrap();
    assert_eq!(library.count().unwrap(), 0);
    assert!(library.get(id).is_err(), "una captura borrada no debería leerse");
}

#[test]
fn hu26_etiquetar_y_marcar_favorita_y_volver_a_encontrarla() {
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&ficha("informe", 10)).unwrap();

    library.add_tag(id, "trabajo").unwrap();
    library.add_tag(id, "Q3").unwrap();
    library.set_favorite(id, true).unwrap();

    // Por etiqueta.
    let por_etiqueta =
        library.list(&Query { tag: Some("trabajo".into()), ..Query::all() }).unwrap();
    assert_eq!(por_etiqueta.len(), 1);
    assert_eq!(por_etiqueta[0].tags, vec!["Q3".to_owned(), "trabajo".to_owned()]);

    // Por favorita.
    let favoritas = library.list(&Query { favorites_only: true, ..Query::all() }).unwrap();
    assert_eq!(favoritas.len(), 1);
    assert!(favoritas[0].favorite);

    // Y las dos cosas a la vez, que es como se filtra de verdad.
    let ambas = library
        .list(&Query { tag: Some("Q3".into()), favorites_only: true, ..Query::all() })
        .unwrap();
    assert_eq!(ambas.len(), 1);
}

#[test]
fn hu26_quitar_una_etiqueta_no_se_lleva_las_demas() {
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&ficha("captura", 11)).unwrap();
    library.add_tag(id, "uno").unwrap();
    library.add_tag(id, "dos").unwrap();

    library.remove_tag(id, "uno").unwrap();

    assert_eq!(library.tags_of(id).unwrap(), vec!["dos".to_owned()]);
}

#[test]
fn hu23_el_texto_reconocido_se_guarda_y_se_puede_buscar() {
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&ficha("factura", 12)).unwrap();

    library.set_text(id, "Total a pagar 1.240,00 EUR").unwrap();

    let encontradas = library.list(&Query { text: Some("pagar".into()), ..Query::all() }).unwrap();
    assert_eq!(encontradas.len(), 1, "el texto reconocido debería ser buscable");
    assert_eq!(encontradas[0].id, id);
}

#[test]
fn hu25_la_galeria_devuelve_lo_mas_reciente_primero() {
    // Es el orden que espera cualquiera al abrir una galería.
    let library = Library::open_in_memory().unwrap();
    let temprana = library.record(&ficha("temprana", 8)).unwrap();
    let tardia = library.record(&ficha("tardia", 20)).unwrap();

    let todas = library.list(&Query::all()).unwrap();

    assert_eq!(todas.first().unwrap().id, tardia);
    assert_eq!(todas.last().unwrap().id, temprana);
}

#[test]
fn hu25_volver_a_guardar_sobre_el_mismo_archivo_no_duplica_ni_pierde_etiquetas() {
    // Pasa al editar una captura y guardarla encima: es la misma, no otra.
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&ficha("misma", 13)).unwrap();
    library.add_tag(id, "importante").unwrap();
    library.set_favorite(id, true).unwrap();

    let mut actualizada = ficha("misma", 13);
    actualizada.bytes = 999_000;
    let otra_vez = library.record(&actualizada).unwrap();

    assert_eq!(otra_vez, id, "debería ser la misma ficha");
    assert_eq!(library.count().unwrap(), 1, "no puede haberse duplicado");

    let capture = library.get(id).unwrap();
    assert_eq!(capture.bytes, 999_000, "los datos deberían haberse actualizado");
    assert!(capture.favorite, "el favorito se perdió al reemplazar");
    assert_eq!(capture.tags, vec!["importante".to_owned()], "las etiquetas se perdieron");
}

#[test]
fn hu25_la_biblioteca_vacia_no_es_un_error() {
    // El primer arranque: no hay nada, y eso es una respuesta válida.
    let library = Library::open_in_memory().unwrap();

    assert_eq!(library.count().unwrap(), 0);
    assert!(library.list(&Query::all()).unwrap().is_empty());
    assert!(library.tags().unwrap().is_empty());
}

#[test]
fn hu25_una_biblioteca_en_disco_sobrevive_a_cerrarla_y_abrirla() {
    // Lo que de verdad importa de una biblioteca: que siga ahí mañana.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("biblioteca.sqlite");

    let id = {
        let library = Library::open(&path).unwrap();
        let id = library.record(&ficha("persistente", 14)).unwrap();
        library.add_tag(id, "guardada").unwrap();
        id
    };

    let library = Library::open(&path).unwrap();

    assert_eq!(library.count().unwrap(), 1);
    let capture = library.get(id).unwrap();
    assert_eq!(capture.tags, vec!["guardada".to_owned()]);
}

#[test]
fn hu32_los_logos_retirados_se_recuerdan_entre_sesiones() {
    // Quitar una imagen de la galería sin borrar el archivo tiene que aguantar
    // un reinicio; si no, el escaneo la devolvería al abrir Snat.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("biblioteca.sqlite");
    let retirada = PathBuf::from(r"C:\Capturas\retirada.png");

    {
        let library = Library::open(&path).unwrap();
        library.dismiss(&retirada).unwrap();
    }

    let library = Library::open(&path).unwrap();
    assert!(library.is_dismissed(&retirada).unwrap());
}
