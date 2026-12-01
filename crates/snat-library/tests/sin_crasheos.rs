#![allow(clippy::unwrap_used)]

//! Que la biblioteca no reviente con lo que se le pueda meter.
//!
//! Cubre lo añadido en las últimas historias —espacios de trabajo (HU-31) y el documento
//! de edición (HU-15)— con entradas que un usuario puede producir sin querer:
//! nombres larguísimos, texto con comillas, JSON que no es JSON,
//! identificadores de capturas que ya no existen.
//!
//! Lo que se afirma es siempre lo mismo: **devuelve, no revienta**. Un `Err` es
//! una respuesta que la interfaz puede enseñar; un pánico se lleva la
//! aplicación y con ella lo que el usuario estuviera haciendo.

use chrono::{Local, TimeZone as _};
use snat_library::{Library, NewCapture, Query};
use std::path::PathBuf;

fn ficha(nombre: &str) -> NewCapture {
    NewCapture {
        path: PathBuf::from(format!(r"C:\Capturas\{nombre}.png")),
        thumbnail: None,
        captured_at: Local.with_ymd_and_hms(2026, 8, 30, 9, 0, 0).unwrap(),
        source: "Pantalla principal".to_owned(),
        width: 1920,
        height: 1080,
        bytes: 512_000,
    }
}

/// Textos con los que la gente rompe las cosas sin proponérselo.
fn textos_dificiles() -> Vec<String> {
    vec![
        String::new(),
        " ".repeat(200),
        "'; DROP TABLE captures; --".to_owned(),
        "\"comillas\" y \\barras\\".to_owned(),
        "salto\nde\nlínea".to_owned(),
        "emoji 🎯 y acentos áéíóú".to_owned(),
        "\0nulo en medio".to_owned(),
        "a".repeat(10_000),
    ]
}

#[test]
fn los_nombres_dificiles_no_revientan_los_espacios() {
    let library = Library::open_in_memory().unwrap();

    for texto in textos_dificiles() {
        // Crear puede fallar —hay nombres que no valen— y eso está bien; lo que
        // no puede es reventar.
        if let Ok(id) = library.create_workspace(&texto) {
            let _ = library.rename_workspace(id, &texto);
            let _ = library.workspace(id);
            let _ = library.set_active_workspace(Some(id));
            let _ = library.delete_workspace(id);
        }
    }

    // Y la biblioteca sigue utilizable después de todo eso.
    assert!(library.workspaces().is_ok());
    assert!(library.active_workspace().unwrap().is_none(), "el activo se borró con su espacio");
}

#[test]
fn un_documento_de_edicion_raro_se_guarda_y_se_lee_tal_cual() {
    // La biblioteca **no interpreta** el documento: lo guarda y lo devuelve. Que
    // sea JSON válido es cosa del editor, y validarlo aquí solo añadiría un
    // sitio más donde una edición se puede perder.
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&ficha("una")).unwrap();

    for texto in textos_dificiles() {
        library.set_edits(id, Some(&texto)).unwrap();
        let vuelta = library.edits_of(id).unwrap();

        // SQLite corta en el primer nulo; con el resto tiene que devolver
        // exactamente lo mismo que se le dio.
        if !texto.contains('\0') {
            assert_eq!(vuelta.as_deref(), Some(texto.as_str()));
        }
    }
}

#[test]
fn operar_sobre_capturas_y_espacios_que_no_existen_devuelve_error() {
    // Pasa de verdad: la galería tiene la lista en pantalla y el usuario borra
    // desde otra ventana, o desde el Explorador.
    let library = Library::open_in_memory().unwrap();
    const FANTASMA: i64 = 999_999;

    assert!(library.set_edits(FANTASMA, Some("{}")).is_err());
    assert!(library.edits_of(FANTASMA).is_err());
    assert!(library.set_snippet(FANTASMA, Some("{}")).is_err());
    assert!(library.snippet_of(FANTASMA).is_err());
    assert!(library.set_watermark(FANTASMA, Some("logo.png")).is_err());
    assert!(library.workspace(FANTASMA).is_err());
    assert!(library.rename_workspace(FANTASMA, "otro").is_err());
    assert!(library.delete_workspace(FANTASMA).is_err());
    assert!(library.set_active_workspace(Some(FANTASMA)).is_err());
    assert!(library.move_to_workspace(Some(FANTASMA), &[1]).is_err());
    assert!(library.move_to_workspace(None, &[FANTASMA]).is_err());
    assert!(
        library.active_workspace().unwrap().is_none(),
        "un fallo al activar no deja nada activo"
    );
}

#[test]
fn una_tanda_vacia_o_gigante_no_revienta() {
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&ficha("una")).unwrap();
    let espacio = library.create_workspace("Proyecto").unwrap();

    // Vacía: no hay nada que hacer y no es un error.
    assert_eq!(library.move_to_workspace(Some(espacio), &[]).unwrap(), 0);
    assert_eq!(library.move_to_workspace(None, &[]).unwrap(), 0);

    // La misma captura repetida mil veces: se mueve una vez.
    let repetida: Vec<i64> = std::iter::repeat_n(id, 1000).collect();
    assert_eq!(library.move_to_workspace(Some(espacio), &repetida).unwrap(), 1);
    assert_eq!(library.list(&Query::in_workspace(espacio)).unwrap().len(), 1);
}

#[test]
fn buscar_con_filtros_absurdos_no_revienta() {
    let library = Library::open_in_memory().unwrap();
    library.record(&ficha("una")).unwrap();

    let absurdos = [
        Query { limit: 0, offset: u32::MAX, ..Query::all() },
        Query { limit: u32::MAX, ..Query::all() },
        Query { workspace: Some(-1), ..Query::all() },
        Query { workspace: Some(i64::MAX), ..Query::all() },
        Query { workspace: Some(1), without_workspace: true, ..Query::all() },
        Query::matching("%_\\"),
        Query::tagged("'; DROP TABLE tags; --"),
    ];

    for query in absurdos {
        assert!(library.list(&query).is_ok(), "esta consulta no debería fallar: {query:?}");
    }

    // Y la tabla sigue ahí, que es lo que comprueba la de la inyección.
    assert_eq!(library.count().unwrap(), 1);
}

#[test]
fn una_captura_borrada_deja_su_edicion_y_su_espacio_en_orden() {
    // Borrar una captura tiene que llevarse lo suyo sin dejar filas colgando
    // que hagan fallar la consulta siguiente.
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&ficha("una")).unwrap();
    let espacio = library.create_workspace("Proyecto").unwrap();

    library.move_to_workspace(Some(espacio), &[id]).unwrap();
    library.set_edits(id, Some(r#"{"annotations":[]}"#)).unwrap();
    library.set_watermark(id, Some("logo.png")).unwrap();

    library.forget(id).unwrap();

    assert!(library.edits_of(id).is_err(), "la captura ya no está");
    assert_eq!(library.workspace(espacio).unwrap().total, 0);
    assert!(library.list(&Query::in_workspace(espacio)).unwrap().is_empty());
    assert!(library.workspaces().is_ok());
}

#[test]
fn en_solo_lectura_no_se_puede_escribir_ni_migrar() {
    // La garantía que necesita el servidor MCP: no es «no llamo a los métodos
    // que escriben», es que SQLite los rechaza. Se comprueba contra una
    // biblioteca de verdad en disco, porque en memoria no hay archivo que abrir
    // dos veces.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("library.sqlite");

    let id = {
        let library = Library::open(&path).unwrap();
        library.record(&ficha("una")).unwrap()
    };

    let solo_lectura = Library::open_read_only(&path).unwrap();

    // Leer, todo.
    assert_eq!(solo_lectura.count().unwrap(), 1);
    assert_eq!(solo_lectura.get(id).unwrap().id, id);
    assert_eq!(solo_lectura.list(&Query::default()).unwrap().len(), 1);

    // Escribir, nada: y el que lo intente se lleva un error, no un silencio.
    assert!(solo_lectura.set_favorite(id, true).is_err());
    assert!(solo_lectura.add_tag(id, "agente").is_err());
    assert!(solo_lectura.set_snippet(id, Some("{}")).is_err());
    assert!(solo_lectura.create_workspace("agente").is_err());
    assert!(solo_lectura.set_active_workspace(None).is_err());
    assert!(solo_lectura.forget(id).is_err());

    // Y lo de fuera sigue como estaba.
    assert!(!Library::open(&path).unwrap().get(id).unwrap().favorite);
}

#[test]
fn en_solo_lectura_una_biblioteca_que_no_existe_no_se_crea() {
    // Abrir en lectura no puede dejar un archivo nuevo: quien pregunta por una
    // biblioteca que no está tiene que enterarse, no recibir una vacía.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("no-existe.sqlite");

    assert!(Library::open_read_only(&path).is_err());
    assert!(!path.exists(), "la abrió creándola");
}
