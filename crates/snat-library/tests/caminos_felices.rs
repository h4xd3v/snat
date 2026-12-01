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

#[test]
fn hu15_editar_no_toca_el_archivo_y_se_puede_volver_al_original() {
    // El criterio de integridad, recorrido entero: se edita, se guarda la
    // edición, se recupera para seguir donde se dejó, y se vuelve al original.
    // En ningún momento cambia la ruta ni el archivo: las anotaciones viven en
    // la biblioteca y la imagen sigue siendo la que se capturó.
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&ficha("captura", 9)).unwrap();
    let archivo = library.get(id).unwrap().path;

    // Recién capturada no tiene ediciones: no hay nada que deshacer.
    assert_eq!(library.edits_of(id).unwrap(), None);

    // Se edita. Lo que se guarda es el documento del editor, no una imagen.
    let documento = r#"{"annotations":[{"kind":"rect"}],"turns":0}"#;
    library.set_edits(id, Some(documento)).unwrap();

    // Se recupera tal cual para seguir editando.
    assert_eq!(library.edits_of(id).unwrap().as_deref(), Some(documento));
    assert_eq!(library.get(id).unwrap().edits.as_deref(), Some(documento));

    // Y volver al original es olvidar la edición; el archivo nunca se tocó.
    library.set_edits(id, None).unwrap();
    assert_eq!(library.edits_of(id).unwrap(), None);
    assert_eq!(library.get(id).unwrap().path, archivo, "editar cambió el archivo de sitio");
}

#[test]
fn hu39_una_imagen_de_codigo_recuerda_su_codigo_al_regenerarse() {
    // El criterio de «imagen texto»: se guarda el código, se cambia el texto, se
    // vuelve a dibujar la imagen sobre el mismo archivo y la ficha sigue siendo
    // la misma —con su código, sus etiquetas y su favorito—. Si cada regenerado
    // creara una ficha nueva, la galería se llenaría de copias y la de antes se
    // quedaría apuntando a un archivo que ya no es el suyo.
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&ficha("codigo", 9)).unwrap();

    // Una captura normal no tiene código: no salió de ningún texto.
    assert_eq!(library.snippet_of(id).unwrap(), None);

    let fragmento = r#"{"codigo":"fn main() {}","lenguaje":"rust","tema":"noche"}"#;
    library.set_snippet(id, Some(fragmento)).unwrap();
    assert_eq!(library.snippet_of(id).unwrap().as_deref(), Some(fragmento));
    assert_eq!(library.get(id).unwrap().snippet.as_deref(), Some(fragmento));

    library.add_tag(id, "documentación").unwrap();
    library.set_favorite(id, true).unwrap();

    // Se edita el texto y se regenera la imagen: mismo archivo, más alto.
    let nuevo = r#"{"codigo":"fn main() {\n    todo!()\n}","lenguaje":"rust","tema":"noche"}"#;
    library.set_snippet(id, Some(nuevo)).unwrap();

    let mut regenerada = ficha("codigo", 10);
    regenerada.height = 2000;
    let mismo = library.record(&regenerada).unwrap();

    assert_eq!(mismo, id, "regenerar la imagen creó otra ficha");
    let vuelta = library.get(id).unwrap();
    assert_eq!(vuelta.height, 2000, "la ficha no se enteró del tamaño nuevo");
    assert_eq!(vuelta.snippet.as_deref(), Some(nuevo));
    assert_eq!(vuelta.tags, vec!["documentación".to_owned()]);
    assert!(vuelta.favorite, "regenerar la imagen perdió el favorito");

    // Y quitar el código deja una imagen normal: sigue en la galería y se puede
    // anotar, pero ya no hay texto que editar.
    library.set_snippet(id, None).unwrap();
    assert_eq!(library.snippet_of(id).unwrap(), None);
    assert_eq!(library.get(id).unwrap().path, regenerada.path, "la imagen se movió de sitio");
}

#[test]
fn hu34_la_imagen_editada_va_y_viene_con_la_edicion() {
    // Lo que la galería copia como «versión editada» es una imagen aparte del
    // archivo, y su vida está atada a la edición: sin documento no hay imagen,
    // y volver al original la suelta a la vez que el documento.
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&ficha("captura", 9)).unwrap();
    let editada = PathBuf::from(r"C:\Snat\editadas\1.png");

    // Sin edición guardada, la imagen editada no tiene de qué ser.
    assert!(library.set_edited(id, Some(&editada)).is_err(), "aceptó una imagen sin edición");
    assert_eq!(library.get(id).unwrap().edited, None);

    library.set_edits(id, Some(r#"{"annotations":[{"kind":"rect"}]}"#)).unwrap();
    library.set_edited(id, Some(&editada)).unwrap();
    assert_eq!(library.get(id).unwrap().edited.as_deref(), Some(editada.as_path()));

    // Guardar otra vez el documento no pierde la imagen: se reescribirá justo
    // después, y entre medias la galería sigue teniendo algo que copiar.
    library.set_edits(id, Some(r#"{"annotations":[]}"#)).unwrap();
    assert_eq!(library.get(id).unwrap().edited.as_deref(), Some(editada.as_path()));

    // Volver al original se lleva las dos cosas.
    library.set_edits(id, None).unwrap();
    let vuelta = library.get(id).unwrap();
    assert_eq!(vuelta.edits, None);
    assert_eq!(vuelta.edited, None, "la imagen editada sobrevivió a volver al original");
}

#[test]
fn hu15_la_edicion_sobrevive_a_cerrar_y_abrir_snat() {
    // Una edición que se pierde al cerrar el programa no sirve para «volver a
    // la última edición», que es justo lo que se pide.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("biblioteca.sqlite");
    let documento = r#"{"annotations":[],"turns":2}"#;

    let id = {
        let library = Library::open(&path).unwrap();
        let id = library.record(&ficha("editada", 9)).unwrap();
        library.set_edits(id, Some(documento)).unwrap();
        id
    };

    let library = Library::open(&path).unwrap();
    assert_eq!(library.edits_of(id).unwrap().as_deref(), Some(documento));
}

#[test]
fn hu15_editar_una_captura_no_afecta_a_las_demas() {
    let library = Library::open_in_memory().unwrap();
    let una = library.record(&ficha("una", 9)).unwrap();
    let otra = library.record(&ficha("otra", 10)).unwrap();

    library.set_edits(una, Some(r#"{"annotations":[]}"#)).unwrap();

    assert!(library.edits_of(una).unwrap().is_some());
    assert_eq!(library.edits_of(otra).unwrap(), None, "la edición se coló en otra captura");
}

#[test]
fn hu32_la_marca_se_anota_para_no_estamparla_dos_veces() {
    // Aplicar la marca a lo ya guardado reescribe el archivo, así que hacerlo
    // dos veces pondría dos logos y no habría original al que volver. La
    // anotación es lo único que lo impide.
    let library = Library::open_in_memory().unwrap();
    let una = library.record(&ficha("una", 9)).unwrap();
    let otra = library.record(&ficha("otra", 10)).unwrap();

    // Al principio ninguna la lleva, así que las dos entran en la tanda.
    assert_eq!(library.without_watermark("rimac.png").unwrap().len(), 2);

    library.set_watermark(una, Some("rimac.png")).unwrap();

    let pendientes = library.without_watermark("rimac.png").unwrap();
    assert_eq!(pendientes.len(), 1, "la ya marcada no puede volver a entrar");
    assert_eq!(pendientes[0].id, otra);
    assert_eq!(library.get(una).unwrap().watermark.as_deref(), Some("rimac.png"));
}

#[test]
fn hu32_cambiar_de_logo_vuelve_a_poner_las_capturas_en_la_tanda() {
    // Guardar el nombre y no un sí/no es lo que permite esto: quien cambia de
    // logo quiere volver a marcar, y con un booleano no habría forma de saber
    // que la marca que tienen es la de antes.
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&ficha("una", 9)).unwrap();
    library.set_watermark(id, Some("viejo.png")).unwrap();

    assert!(library.without_watermark("viejo.png").unwrap().is_empty());
    assert_eq!(library.without_watermark("nuevo.png").unwrap().len(), 1);
}

#[test]
fn hu32_la_anotacion_de_la_marca_sobrevive_a_cerrar_y_abrir() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("biblioteca.sqlite");

    let id = {
        let library = Library::open(&path).unwrap();
        let id = library.record(&ficha("marcada", 9)).unwrap();
        library.set_watermark(id, Some("rimac.png")).unwrap();
        id
    };

    let library = Library::open(&path).unwrap();
    assert_eq!(library.get(id).unwrap().watermark.as_deref(), Some("rimac.png"));
}

#[test]
fn hu31_trabajar_en_un_espacio_de_principio_a_fin() {
    // El recorrido que describió el usuario: abre un espacio, se pone a
    // trabajar en él, lo que captura cae ahí solo, mira solo eso, y al terminar
    // lo cierra sin perder las imágenes.
    let library = Library::open_in_memory().unwrap();
    let suelta = library.record(&ficha("nota-suelta", 8)).unwrap();

    // Se crea vacío y sin activar: el espacio existe antes de tener nada dentro.
    let rimac = library.create_workspace("Proyecto Rimac").unwrap();
    assert_eq!(library.workspace(rimac).unwrap().total, 0);
    assert!(!library.workspace(rimac).unwrap().active, "crearlo no es ponerse a trabajar en él");
    assert!(
        library.workspaces().unwrap().iter().any(|each| each.id == rimac),
        "un espacio recién creado tiene que salir en la lista aunque esté vacío"
    );

    // Se activa, y lo que entra desde entonces cae dentro.
    library.set_active_workspace(Some(rimac)).unwrap();
    assert_eq!(library.active_workspace().unwrap().map(|w| w.id), Some(rimac));
    let login = library.record(&ficha("rimac-login", 9)).unwrap();
    assert_eq!(library.get(login).unwrap().workspace, Some(rimac));
    assert_eq!(library.get(suelta).unwrap().workspace, None, "activar no mueve lo de antes");

    // Ver el espacio enseña solo lo suyo.
    let dentro = library.list(&Query::in_workspace(rimac)).unwrap();
    assert_eq!(dentro.len(), 1, "el espacio enseñó algo que no era suyo");
    assert_eq!(dentro[0].id, login);

    // La vista combinada sigue teniendo las dos, y la de «sin espacio» una.
    assert_eq!(library.list(&Query::all()).unwrap().len(), 2);
    assert_eq!(library.list(&Query::without_workspace()).unwrap().len(), 1);
    assert_eq!(library.count_without_workspace().unwrap(), 1);

    // Cerrar el espacio no se lleva las capturas por delante, y deja de estar activo.
    library.delete_workspace(rimac).unwrap();
    let quedan = library.list(&Query::all()).unwrap();
    assert_eq!(quedan.len(), 2, "borrar el espacio se llevó capturas");
    assert_eq!(library.get(login).unwrap().workspace, None);
    assert!(library.active_workspace().unwrap().is_none());
}

#[test]
fn hu31_una_captura_esta_en_un_espacio_o_en_ninguno() {
    // Lo que separa un espacio de un álbum: es un sitio, y en un sitio se está
    // en uno solo. Moverla a otro la saca del anterior.
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&ficha("compartida", 9)).unwrap();
    let uno = library.create_workspace("Rimac").unwrap();
    let dos = library.create_workspace("Stefanini").unwrap();

    assert_eq!(library.move_to_workspace(Some(uno), &[id]).unwrap(), 1);
    assert_eq!(library.move_to_workspace(Some(dos), &[id]).unwrap(), 1);

    assert!(library.list(&Query::in_workspace(uno)).unwrap().is_empty());
    assert_eq!(library.list(&Query::in_workspace(dos)).unwrap().len(), 1);
    assert_eq!(library.workspace(uno).unwrap().total, 0);
    assert_eq!(library.workspace(dos).unwrap().total, 1);
}

#[test]
fn hu31_sacar_una_captura_del_espacio_no_la_borra_de_la_biblioteca() {
    // La distinción que más fácil sería equivocar: sacar del espacio, quitar
    // del índice y borrar el archivo son tres cosas distintas.
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&ficha("una", 9)).unwrap();
    let rimac = library.create_workspace("Rimac").unwrap();
    library.move_to_workspace(Some(rimac), &[id]).unwrap();

    assert_eq!(library.move_to_workspace(None, &[id]).unwrap(), 1);

    assert!(library.list(&Query::in_workspace(rimac)).unwrap().is_empty());
    assert_eq!(library.list(&Query::all()).unwrap().len(), 1, "la captura se fue de la biblioteca");
    assert_eq!(
        library.workspace(rimac).unwrap().total,
        0,
        "el espacio tiene que seguir existiendo"
    );
}

#[test]
fn hu31_borrar_una_captura_no_toca_su_espacio() {
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&ficha("una", 9)).unwrap();
    let rimac = library.create_workspace("Rimac").unwrap();
    library.move_to_workspace(Some(rimac), &[id]).unwrap();

    library.forget(id).unwrap();

    assert_eq!(library.workspace(rimac).unwrap().total, 0);
    assert!(library.list(&Query::in_workspace(rimac)).unwrap().is_empty());
}

#[test]
fn hu31_el_espacio_se_puede_combinar_con_la_busqueda() {
    // Buscar dentro de un espacio: el espacio acota y el texto busca dentro.
    let library = Library::open_in_memory().unwrap();
    let login = library.record(&ficha("rimac-login", 9)).unwrap();
    let pago = library.record(&ficha("rimac-pago", 10)).unwrap();
    let rimac = library.create_workspace("Rimac").unwrap();
    library.move_to_workspace(Some(rimac), &[login, pago]).unwrap();

    let filtrado =
        library.list(&Query { workspace: Some(rimac), ..Query::matching("login") }).unwrap();

    assert_eq!(filtrado.len(), 1);
    assert_eq!(filtrado[0].id, login);
}

#[test]
fn hu31_mover_a_donde_ya_estaba_no_cuenta() {
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&ficha("una", 9)).unwrap();
    let rimac = library.create_workspace("Rimac").unwrap();

    assert_eq!(library.move_to_workspace(Some(rimac), &[id]).unwrap(), 1);
    assert_eq!(library.move_to_workspace(Some(rimac), &[id]).unwrap(), 0, "ya estaba ahí");
    assert_eq!(library.move_to_workspace(None, &[id]).unwrap(), 1);
    assert_eq!(library.move_to_workspace(None, &[id]).unwrap(), 0, "ya estaba fuera");
}

#[test]
fn hu31_una_tanda_con_un_identificador_muerto_no_mueve_nada() {
    // Si se movieran una a una sin comprobar antes, la primera entraría y la
    // segunda fallaría: el usuario vería un error y el trabajo a medias, sin
    // saber qué llegó a moverse.
    let library = Library::open_in_memory().unwrap();
    let buena = library.record(&ficha("buena", 9)).unwrap();
    let rimac = library.create_workspace("Rimac").unwrap();

    let error = library.move_to_workspace(Some(rimac), &[buena, 9_999]).unwrap_err();

    assert!(matches!(error, snat_library::LibraryError::NotFound { id } if id == 9_999));
    assert!(
        library.list(&Query::in_workspace(rimac)).unwrap().is_empty(),
        "no debería haberse movido ninguna"
    );
}

#[test]
fn hu31_volver_a_guardar_sobre_el_mismo_archivo_no_cambia_de_espacio() {
    // Pasa al regenerar una imagen de código o al reindexar: la ficha es la
    // misma, y el espacio activo de ahora no manda sobre dónde se archivó.
    let library = Library::open_in_memory().unwrap();
    let rimac = library.create_workspace("Rimac").unwrap();
    let otro = library.create_workspace("Otro").unwrap();

    library.set_active_workspace(Some(rimac)).unwrap();
    let id = library.record(&ficha("codigo", 9)).unwrap();

    library.set_active_workspace(Some(otro)).unwrap();
    let mismo = library.record(&ficha("codigo", 9)).unwrap();

    assert_eq!(mismo, id);
    assert_eq!(
        library.get(id).unwrap().workspace,
        Some(rimac),
        "cambió de espacio sin que nadie la moviera"
    );
}

#[test]
fn hu31_un_espacio_se_renombra_sin_perder_lo_que_tiene() {
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&ficha("una", 9)).unwrap();
    let rimac = library.create_workspace("Proyecto sin nombre").unwrap();
    library.move_to_workspace(Some(rimac), &[id]).unwrap();

    library.rename_workspace(rimac, "Proyecto Rimac").unwrap();

    let renombrado = library.workspace(rimac).unwrap();
    assert_eq!(renombrado.name, "Proyecto Rimac");
    assert_eq!(renombrado.total, 1, "renombrar vació el espacio");
}

#[test]
fn hu31_dos_espacios_no_pueden_llamarse_igual() {
    let library = Library::open_in_memory().unwrap();
    library.create_workspace("Rimac").unwrap();

    // Ni escribiéndolo distinto: nadie recuerda cómo lo puso la primera vez, y
    // dos «Rimac» en la lista no se distinguen mirándolos.
    let repetido = library.create_workspace("rimac").unwrap_err();

    assert!(matches!(repetido, snat_library::LibraryError::DuplicateWorkspace { .. }));
    assert_eq!(library.workspaces().unwrap().len(), 1);
}

#[test]
fn hu31_un_espacio_se_puede_reescribir_cambiando_solo_las_mayusculas() {
    // El caso que el control de duplicados podría romper sin querer: el espacio
    // chocaría consigo mismo y no habría forma de corregir la mayúscula.
    let library = Library::open_in_memory().unwrap();
    let rimac = library.create_workspace("proyecto rimac").unwrap();

    library.rename_workspace(rimac, "Proyecto Rimac").unwrap();

    assert_eq!(library.workspace(rimac).unwrap().name, "Proyecto Rimac");
}

#[test]
fn hu31_cambiar_de_espacio_activo_apaga_el_anterior() {
    let library = Library::open_in_memory().unwrap();
    let uno = library.create_workspace("Rimac").unwrap();
    let dos = library.create_workspace("Stefanini").unwrap();

    library.set_active_workspace(Some(uno)).unwrap();
    library.set_active_workspace(Some(dos)).unwrap();

    let activos: Vec<i64> =
        library.workspaces().unwrap().into_iter().filter(|w| w.active).map(|w| w.id).collect();
    assert_eq!(activos, vec![dos]);

    library.set_active_workspace(None).unwrap();
    assert!(library.active_workspace().unwrap().is_none(), "trabajar en ninguno también vale");
}

#[test]
fn hu31_los_espacios_y_el_activo_sobreviven_a_cerrar_y_abrir_snat() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("biblioteca.sqlite");

    let rimac = {
        let library = Library::open(&path).unwrap();
        let rimac = library.create_workspace("Proyecto Rimac").unwrap();
        library.set_active_workspace(Some(rimac)).unwrap();
        library.record(&ficha("una", 9)).unwrap();
        rimac
    };

    let library = Library::open(&path).unwrap();
    let recuperado = library.workspace(rimac).unwrap();

    assert_eq!(recuperado.name, "Proyecto Rimac");
    assert_eq!(recuperado.total, 1);
    assert!(recuperado.active, "al volver a abrir Snat se sigue trabajando donde se estaba");
    assert_eq!(library.list(&Query::in_workspace(rimac)).unwrap().len(), 1);
}

#[test]
fn hu25_el_rango_de_fechas_acota_la_galeria() {
    // «Las de esta semana», «las de ayer»: el filtro que faltaba. Desde
    // incluido, hasta excluido, para que «hasta el día X» sea «antes de X+1».
    let library = Library::open_in_memory().unwrap();
    let temprana = library.record(&ficha("temprana", 8)).unwrap();
    let media = library.record(&ficha("media", 12)).unwrap();
    let tardia = library.record(&ficha("tardia", 20)).unwrap();

    let desde = Local.with_ymd_and_hms(2026, 8, 29, 12, 0, 0).unwrap().to_rfc3339();
    let hasta = Local.with_ymd_and_hms(2026, 8, 29, 20, 0, 0).unwrap().to_rfc3339();

    let solo_media = library
        .list(&Query { from: Some(desde.clone()), to: Some(hasta.clone()), ..Query::all() })
        .unwrap();
    assert_eq!(solo_media.iter().map(|c| c.id).collect::<Vec<_>>(), vec![media]);

    let desde_el_mediodia = library.list(&Query { from: Some(desde), ..Query::all() }).unwrap();
    assert_eq!(desde_el_mediodia.len(), 2, "«desde» incluye el instante exacto");
    assert!(desde_el_mediodia.iter().all(|c| c.id != temprana));

    let antes_de_la_tarde = library.list(&Query { to: Some(hasta), ..Query::all() }).unwrap();
    assert_eq!(antes_de_la_tarde.len(), 2, "«hasta» excluye el instante exacto");
    assert!(antes_de_la_tarde.iter().all(|c| c.id != tardia));
}

#[test]
fn hu25_el_rango_de_fechas_se_combina_con_el_espacio_y_el_texto() {
    let library = Library::open_in_memory().unwrap();
    let rimac = library.create_workspace("Rimac").unwrap();
    library.set_active_workspace(Some(rimac)).unwrap();
    let login = library.record(&ficha("rimac-login", 9)).unwrap();
    library.record(&ficha("rimac-pago", 18)).unwrap();
    library.set_active_workspace(None).unwrap();
    library.record(&ficha("otro-login", 10)).unwrap();

    let hasta = Local.with_ymd_and_hms(2026, 8, 29, 12, 0, 0).unwrap().to_rfc3339();
    let filtrado = library
        .list(&Query { workspace: Some(rimac), to: Some(hasta), ..Query::matching("login") })
        .unwrap();

    assert_eq!(filtrado.iter().map(|c| c.id).collect::<Vec<_>>(), vec![login]);
}

#[test]
fn hu34_la_miniatura_editada_va_y_viene_con_la_imagen_editada() {
    // La vista «ediciones» de la galería se apoya en esto: la miniatura solo
    // existe mientras exista la imagen editada, y volver al original la suelta.
    let library = Library::open_in_memory().unwrap();
    let id = library.record(&ficha("captura", 9)).unwrap();
    let editada = PathBuf::from(r"C:\Snat\editadas\1.png");
    let miniatura = PathBuf::from(r"C:\Snat\miniaturas\editada_1.png");

    // Sin imagen editada no hay miniatura que anotar.
    assert!(library.set_edited_thumbnail(id, Some(&miniatura)).is_err());
    assert_eq!(library.without_edited_thumbnail().unwrap().len(), 0);

    library.set_edits(id, Some(r#"{"annotations":[]}"#)).unwrap();
    library.set_edited(id, Some(&editada)).unwrap();
    assert_eq!(
        library.without_edited_thumbnail().unwrap().iter().map(|c| c.id).collect::<Vec<_>>(),
        vec![id],
        "con imagen y sin miniatura, está pendiente"
    );

    library.set_edited_thumbnail(id, Some(&miniatura)).unwrap();
    assert_eq!(library.get(id).unwrap().edited_thumbnail.as_deref(), Some(miniatura.as_path()));
    assert!(library.without_edited_thumbnail().unwrap().is_empty());

    // Una imagen editada nueva deja la miniatura vieja sin valor.
    library.set_edited(id, Some(&PathBuf::from(r"C:\Snat\editadas\1-v2.png"))).unwrap();
    assert_eq!(library.get(id).unwrap().edited_thumbnail, None, "la miniatura vieja sobrevivió");

    // Volver al original se lleva las dos.
    library.set_edited_thumbnail(id, Some(&miniatura)).unwrap();
    library.set_edits(id, None).unwrap();
    let vuelta = library.get(id).unwrap();
    assert_eq!(vuelta.edited, None);
    assert_eq!(vuelta.edited_thumbnail, None, "volver al original dejó la miniatura editada");
}

#[test]
fn hu25_contar_las_coincidencias_ignora_la_paginacion_y_sigue_al_filtro() {
    // Lo que necesita quien pagina —el MCP, la galería— para saber si queda
    // algo detrás: cuántas cumplen el filtro, no cuántas hay en total.
    let library = Library::open_in_memory().unwrap();
    for (nombre, hora) in [("rimac-login", 9), ("rimac-pago", 10), ("nota", 11)] {
        library.record(&ficha(nombre, hora)).unwrap();
    }

    assert_eq!(library.count_matching(&Query::all()).unwrap(), 3);
    assert_eq!(library.count_matching(&Query::matching("rimac")).unwrap(), 2);
    assert_eq!(library.count_matching(&Query::matching("no existe")).unwrap(), 0);

    // La página no cambia la cuenta.
    let paginada = Query { limit: 1, offset: 5, ..Query::matching("rimac") };
    assert!(library.list(&paginada).unwrap().is_empty(), "el salto se pasa de largo");
    assert_eq!(library.count_matching(&paginada).unwrap(), 2);
}
