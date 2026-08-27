// La exención de `clippy.toml` para `unwrap` en pruebas solo alcanza a las
// funciones marcadas `#[test]`; las auxiliares de este archivo se quedaban
// fuera. Aquí desenvolver es lo correcto: si preparar el escenario falla, la
// prueba debe romperse en el sitio y no arrastrar el fallo hasta la aserción.
#![allow(clippy::unwrap_used)]

//! Pruebas de la biblioteca contra una base de datos real en memoria.
//!
//! Van en un test de integración y no dentro del crate a propósito: así se
//! ejercita exactamente la API pública que consume la aplicación, sin acceso a
//! nada privado que pudiera enmascarar un hueco.

use chrono::{Local, TimeZone as _};
use snat_library::{Capture, Library, LibraryError, NewCapture, Query};
use std::path::PathBuf;

/// Captura sintética con una fecha fija y una ruta distinta por nombre.
fn capture(name: &str, hour: u32) -> NewCapture {
    NewCapture {
        path: PathBuf::from(format!(r"C:\Capturas\{name}.png")),
        thumbnail: Some(PathBuf::from(format!(r"C:\Capturas\.miniaturas\{name}.png"))),
        captured_at: Local.with_ymd_and_hms(2026, 8, 21, hour, 0, 0).unwrap(),
        source: "Región".to_owned(),
        width: 800,
        height: 600,
        bytes: 12_345,
    }
}

/// Biblioteca con tres capturas: `una` a las 9, `dos` a las 12, `tres` a las 18.
fn stocked() -> (Library, [i64; 3]) {
    let library = Library::open_in_memory().unwrap();
    let ids = [
        library.record(&capture("una", 9)).unwrap(),
        library.record(&capture("dos", 12)).unwrap(),
        library.record(&capture("tres", 18)).unwrap(),
    ];
    (library, ids)
}

fn ids_of(captures: &[Capture]) -> Vec<i64> {
    captures.iter().map(|capture| capture.id).collect()
}

// --- Indexado ---

#[test]
fn a_new_library_is_empty() {
    let library = Library::open_in_memory().unwrap();
    assert_eq!(library.count().unwrap(), 0);
}

#[test]
fn recording_a_capture_indexes_it() {
    let (library, _) = stocked();
    assert_eq!(library.count().unwrap(), 3);
}

#[test]
fn a_recorded_capture_keeps_its_data() {
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&capture("una", 9)).unwrap();

    let found = library.get(id).unwrap();

    assert_eq!(found.path, PathBuf::from(r"C:\Capturas\una.png"));
    assert_eq!((found.width, found.height), (800, 600));
    assert_eq!(found.bytes, 12_345);
    assert_eq!(found.source, "Región");
    assert!(found.thumbnail.is_some());
    assert!(!found.favorite);
    assert!(found.text.is_none());
    assert!(found.tags.is_empty());
}

#[test]
fn a_recorded_date_comes_back_in_local_time() {
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&capture("una", 9)).unwrap();

    let found = library.get(id).unwrap();
    let parsed = chrono::DateTime::parse_from_rfc3339(&found.captured_at).unwrap();

    assert_eq!(parsed.with_timezone(&Local), Local.with_ymd_and_hms(2026, 8, 21, 9, 0, 0).unwrap());
}

#[test]
fn recording_the_same_path_twice_updates_instead_of_duplicating() {
    let library = Library::open_in_memory().unwrap();
    let first = library.record(&capture("una", 9)).unwrap();

    let mut again = capture("una", 9);
    again.width = 1920;
    let second = library.record(&again).unwrap();

    assert_eq!(first, second, "debe ser la misma fila");
    assert_eq!(library.count().unwrap(), 1);
    assert_eq!(library.get(first).unwrap().width, 1920);
}

#[test]
fn re_recording_keeps_the_tags_and_the_favourite() {
    // Volver a guardar sobre el mismo archivo reemplaza la imagen, no borra lo
    // que el usuario había anotado sobre ella.
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&capture("una", 9)).unwrap();
    library.add_tag(id, "trabajo").unwrap();
    library.set_favorite(id, true).unwrap();

    library.record(&capture("una", 9)).unwrap();

    let found = library.get(id).unwrap();
    assert_eq!(found.tags, vec!["trabajo".to_owned()]);
    assert!(found.favorite);
}

#[test]
fn asking_for_a_capture_that_is_gone_says_so() {
    let library = Library::open_in_memory().unwrap();
    assert!(matches!(library.get(404), Err(LibraryError::NotFound { id: 404 })));
}

// --- Galería y orden ---

#[test]
fn the_gallery_lists_the_newest_first() {
    let (library, [una, dos, tres]) = stocked();
    assert_eq!(ids_of(&library.list(&Query::all()).unwrap()), vec![tres, dos, una]);
}

#[test]
fn a_limit_returns_only_that_many() {
    let (library, _) = stocked();
    let page = library.list(&Query { limit: 2, ..Query::all() }).unwrap();

    assert_eq!(page.len(), 2);
}

#[test]
fn paging_walks_the_whole_library_without_repeats() {
    let (library, _) = stocked();

    let first = library.list(&Query { limit: 2, offset: 0, ..Query::all() }).unwrap();
    let second = library.list(&Query { limit: 2, offset: 2, ..Query::all() }).unwrap();

    let mut seen = ids_of(&first);
    seen.extend(ids_of(&second));
    seen.sort_unstable();
    seen.dedup();

    assert_eq!(seen.len(), 3, "las dos páginas deben cubrir las tres capturas sin repetir");
}

// --- Búsqueda ---

#[test]
fn searching_matches_the_file_name() {
    let (library, [_, dos, _]) = stocked();
    assert_eq!(ids_of(&library.list(&Query::matching("dos")).unwrap()), vec![dos]);
}

#[test]
fn searching_matches_the_source() {
    let (library, _) = stocked();
    assert_eq!(library.list(&Query::matching("Región")).unwrap().len(), 3);
}

#[test]
fn searching_matches_the_recognised_text() {
    // Es el diferenciador de HU-23: encontrar una captura por lo que ponía dentro.
    let (library, [una, _, _]) = stocked();
    library.set_text(una, "Factura 2026 pendiente de pago").unwrap();

    assert_eq!(ids_of(&library.list(&Query::matching("factura")).unwrap()), vec![una]);
}

#[test]
fn searching_ignores_case() {
    let (library, [una, _, _]) = stocked();
    library.set_text(una, "FACTURA").unwrap();

    assert_eq!(library.list(&Query::matching("factura")).unwrap().len(), 1);
}

#[test]
fn a_blank_search_returns_everything() {
    let (library, _) = stocked();
    assert_eq!(library.list(&Query::matching("   ")).unwrap().len(), 3);
}

#[test]
fn a_search_that_matches_nothing_returns_nothing() {
    let (library, _) = stocked();
    assert!(library.list(&Query::matching("berenjena")).unwrap().is_empty());
}

#[test]
fn a_wildcard_typed_by_the_user_is_not_a_wildcard() {
    // Sin escapar, «%» encontraría las tres capturas.
    let (library, _) = stocked();
    assert!(library.list(&Query::matching("%")).unwrap().is_empty());
}

#[test]
fn a_quote_in_the_search_is_data_and_not_sql() {
    let (library, _) = stocked();
    let hostile = Query::matching("'; DROP TABLE captures; --");

    assert!(library.list(&hostile).unwrap().is_empty());
    assert_eq!(library.count().unwrap(), 3, "la tabla debe seguir en pie");
}

// --- Favoritos ---

#[test]
fn a_capture_can_be_made_favourite() {
    let (library, [una, _, _]) = stocked();
    library.set_favorite(una, true).unwrap();

    assert!(library.get(una).unwrap().favorite);
}

#[test]
fn the_favourites_filter_shows_only_those() {
    let (library, [una, _, tres]) = stocked();
    library.set_favorite(una, true).unwrap();
    library.set_favorite(tres, true).unwrap();

    assert_eq!(ids_of(&library.list(&Query::favorites()).unwrap()), vec![tres, una]);
}

#[test]
fn a_favourite_can_be_undone() {
    let (library, [una, _, _]) = stocked();
    library.set_favorite(una, true).unwrap();
    library.set_favorite(una, false).unwrap();

    assert!(library.list(&Query::favorites()).unwrap().is_empty());
}

#[test]
fn favouriting_something_that_is_gone_says_so() {
    let library = Library::open_in_memory().unwrap();
    assert!(matches!(library.set_favorite(7, true), Err(LibraryError::NotFound { id: 7 })));
}

// --- Etiquetas ---

#[test]
fn a_tag_can_be_attached_and_read_back() {
    let (library, [una, _, _]) = stocked();
    library.add_tag(una, "trabajo").unwrap();

    assert_eq!(library.get(una).unwrap().tags, vec!["trabajo".to_owned()]);
}

#[test]
fn tags_come_back_in_alphabetical_order() {
    let (library, [una, _, _]) = stocked();
    library.add_tag(una, "zeta").unwrap();
    library.add_tag(una, "alfa").unwrap();

    assert_eq!(library.get(una).unwrap().tags, vec!["alfa".to_owned(), "zeta".to_owned()]);
}

#[test]
fn the_same_tag_twice_is_attached_once() {
    let (library, [una, _, _]) = stocked();
    library.add_tag(una, "trabajo").unwrap();
    library.add_tag(una, "trabajo").unwrap();

    assert_eq!(library.get(una).unwrap().tags.len(), 1);
}

#[test]
fn a_tag_written_differently_is_the_same_tag() {
    // El usuario no lleva la cuenta de cómo la escribió la primera vez.
    let (library, [una, dos, _]) = stocked();
    library.add_tag(una, "Trabajo").unwrap();
    library.add_tag(dos, "trabajo").unwrap();

    assert_eq!(library.tags().unwrap().len(), 1);
}

#[test]
fn a_tag_is_trimmed_before_being_stored() {
    let (library, [una, _, _]) = stocked();
    library.add_tag(una, "  trabajo  ").unwrap();

    assert_eq!(library.get(una).unwrap().tags, vec!["trabajo".to_owned()]);
}

#[test]
fn a_blank_tag_is_refused() {
    let (library, [una, _, _]) = stocked();
    assert!(matches!(library.add_tag(una, "   "), Err(LibraryError::BlankTag)));
}

#[test]
fn tagging_something_that_is_gone_says_so() {
    let library = Library::open_in_memory().unwrap();
    assert!(matches!(library.add_tag(9, "trabajo"), Err(LibraryError::NotFound { id: 9 })));
}

#[test]
fn filtering_by_tag_shows_only_the_tagged() {
    let (library, [una, dos, _]) = stocked();
    library.add_tag(una, "trabajo").unwrap();
    library.add_tag(dos, "personal").unwrap();

    assert_eq!(ids_of(&library.list(&Query::tagged("trabajo")).unwrap()), vec![una]);
}

#[test]
fn filtering_by_tag_ignores_case() {
    let (library, [una, _, _]) = stocked();
    library.add_tag(una, "Trabajo").unwrap();

    assert_eq!(library.list(&Query::tagged("TRABAJO")).unwrap().len(), 1);
}

#[test]
fn a_tag_can_be_removed() {
    let (library, [una, _, _]) = stocked();
    library.add_tag(una, "trabajo").unwrap();
    library.remove_tag(una, "trabajo").unwrap();

    assert!(library.get(una).unwrap().tags.is_empty());
}

#[test]
fn removing_a_tag_leaves_it_on_the_other_captures() {
    let (library, [una, dos, _]) = stocked();
    library.add_tag(una, "trabajo").unwrap();
    library.add_tag(dos, "trabajo").unwrap();

    library.remove_tag(una, "trabajo").unwrap();

    assert_eq!(library.get(dos).unwrap().tags, vec!["trabajo".to_owned()]);
}

#[test]
fn the_tag_list_counts_how_many_captures_use_each() {
    let (library, [una, dos, _]) = stocked();
    library.add_tag(una, "trabajo").unwrap();
    library.add_tag(dos, "trabajo").unwrap();
    library.add_tag(dos, "personal").unwrap();

    assert_eq!(
        library.tags().unwrap(),
        vec![("personal".to_owned(), 1), ("trabajo".to_owned(), 2),]
    );
}

#[test]
fn pruning_removes_tags_nobody_uses() {
    let (library, [una, _, _]) = stocked();
    library.add_tag(una, "trabajo").unwrap();
    library.remove_tag(una, "trabajo").unwrap();

    assert_eq!(library.prune_tags().unwrap(), 1);
    assert!(library.tags().unwrap().is_empty());
}

// --- Borrado ---

#[test]
fn forgetting_a_capture_removes_it_from_the_gallery() {
    let (library, [una, _, _]) = stocked();
    library.forget(una).unwrap();

    assert_eq!(library.count().unwrap(), 2);
}

#[test]
fn forgetting_a_capture_takes_its_tag_links_with_it() {
    // Sin `ON DELETE CASCADE` la etiqueta seguiría contando una captura que ya no está.
    let (library, [una, _, _]) = stocked();
    library.add_tag(una, "trabajo").unwrap();

    library.forget(una).unwrap();

    assert!(library.tags().unwrap().is_empty());
}

#[test]
fn forgetting_something_that_is_gone_says_so() {
    let library = Library::open_in_memory().unwrap();
    assert!(matches!(library.forget(3), Err(LibraryError::NotFound { id: 3 })));
}

// --- Combinaciones ---

#[test]
fn filters_combine_instead_of_replacing_each_other() {
    let (library, [una, dos, tres]) = stocked();
    for id in [una, dos, tres] {
        library.add_tag(id, "trabajo").unwrap();
    }
    library.set_favorite(dos, true).unwrap();
    library.set_favorite(tres, true).unwrap();
    library.set_text(dos, "informe trimestral").unwrap();

    let query = Query {
        text: Some("informe".to_owned()),
        tag: Some("trabajo".to_owned()),
        favorites_only: true,
        ..Query::all()
    };

    assert_eq!(ids_of(&library.list(&query).unwrap()), vec![dos]);
}

// --- Persistencia en disco ---

#[test]
fn a_library_on_disk_survives_being_closed_and_reopened() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("biblioteca.sqlite");

    let id = {
        let library = Library::open(&path).unwrap();
        let id = library.record(&capture("una", 9)).unwrap();
        library.add_tag(id, "trabajo").unwrap();
        library.set_favorite(id, true).unwrap();
        id
    };

    let reopened = Library::open(&path).unwrap();
    let found = reopened.get(id).unwrap();

    assert!(found.favorite);
    assert_eq!(found.tags, vec!["trabajo".to_owned()]);
}

#[test]
fn opening_a_library_creates_its_folder() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("nueva").join("biblioteca.sqlite");

    Library::open(&path).unwrap();

    assert!(path.is_file());
}

// --- Rutas conocidas y retiradas ---
//
// Es lo que necesitan la importación y el escaneo de la carpeta: saber qué
// imágenes ya están dentro, y cuáles el usuario sacó a propósito.

#[test]
fn una_ruta_indexada_se_reconoce() {
    let (library, _) = stocked();

    assert!(library.knows(&PathBuf::from(r"C:\Capturas\una.png")).unwrap());
    assert!(!library.knows(&PathBuf::from(r"C:\Capturas\jamas.png")).unwrap());
}

#[test]
fn una_ruta_nueva_no_esta_retirada() {
    let library = Library::open_in_memory().unwrap();

    assert!(!library.is_dismissed(&PathBuf::from(r"C:\Capturas\una.png")).unwrap());
}

#[test]
fn retirar_una_ruta_la_deja_marcada() {
    let library = Library::open_in_memory().unwrap();
    let ruta = PathBuf::from(r"C:\Capturas\una.png");

    library.dismiss(&ruta).unwrap();

    assert!(library.is_dismissed(&ruta).unwrap());
}

#[test]
fn retirar_dos_veces_la_misma_ruta_no_falla() {
    // Puede pasar: el usuario quita una imagen, el escaneo la trae de vuelta
    // por lo que sea, y la vuelve a quitar. La segunda vez no debe romper nada.
    let library = Library::open_in_memory().unwrap();
    let ruta = PathBuf::from(r"C:\Capturas\una.png");

    library.dismiss(&ruta).unwrap();
    library.dismiss(&ruta).unwrap();

    assert!(library.is_dismissed(&ruta).unwrap());
}

#[test]
fn indexar_de_nuevo_levanta_el_veto() {
    // Retirar una imagen no puede dejarla inimportable para siempre. Si alguien
    // la trae otra vez a propósito, esa decisión manda sobre la anterior; si no,
    // el usuario intentaría importarla, no pasaría nada, y no habría forma de
    // adivinar por qué.
    let library = Library::open_in_memory().unwrap();
    let ficha = capture("una", 9);

    library.record(&ficha).unwrap();
    library.dismiss(&ficha.path).unwrap();
    assert!(library.is_dismissed(&ficha.path).unwrap());

    library.record(&ficha).unwrap();

    assert!(!library.is_dismissed(&ficha.path).unwrap(), "el veto debería haberse levantado");
}

#[test]
fn retirar_una_ruta_no_la_saca_del_indice_por_su_cuenta() {
    // `dismiss` solo anota la intención; sacarla del índice es cosa de
    // `forget`. Confundir las dos haría que anotar una preferencia borrara.
    let (library, ids) = stocked();
    let ruta = PathBuf::from(r"C:\Capturas\una.png");

    library.dismiss(&ruta).unwrap();

    assert_eq!(library.count().unwrap(), 3);
    assert!(library.get(ids[0]).is_ok());
}
