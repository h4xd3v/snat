//! Esquema de la base de datos y su migración.
//!
//! La versión vive en `PRAGMA user_version`, que SQLite guarda en la cabecera
//! del archivo: no hace falta una tabla de migraciones ni leer nada antes de
//! saber en qué versión estamos.
//!
//! Migrar es añadir un paso a [`STEPS`] y no tocar los anteriores. Un archivo de
//! una versión más nueva que este binario se rechaza en vez de abrirse: abrirlo
//! a ciegas corrompería la biblioteca del usuario.

use rusqlite::Connection;

use crate::error::Result;

/// Pasos de migración, en orden. El índice + 1 es la versión que dejan aplicada.
const STEPS: &[&str] = &[
    // v1 — índice de capturas, etiquetas y su relación.
    "
    CREATE TABLE captures (
        id          INTEGER PRIMARY KEY,
        path        TEXT    NOT NULL UNIQUE,
        thumbnail   TEXT,
        captured_at TEXT    NOT NULL,
        source      TEXT    NOT NULL,
        width       INTEGER NOT NULL,
        height      INTEGER NOT NULL,
        bytes       INTEGER NOT NULL,
        favorite    INTEGER NOT NULL DEFAULT 0,
        text        TEXT
    );

    -- La galería siempre pide lo más reciente primero.
    CREATE INDEX captures_by_date ON captures (captured_at DESC);

    -- `NOCASE` para que «Trabajo» y «trabajo» sean la misma etiqueta: el usuario
    -- no lleva la cuenta de cómo la escribió la primera vez.
    CREATE TABLE tags (
        id   INTEGER PRIMARY KEY,
        name TEXT NOT NULL UNIQUE COLLATE NOCASE
    );

    CREATE TABLE capture_tags (
        capture_id INTEGER NOT NULL REFERENCES captures (id) ON DELETE CASCADE,
        tag_id     INTEGER NOT NULL REFERENCES tags (id)     ON DELETE CASCADE,
        PRIMARY KEY (capture_id, tag_id)
    );

    CREATE INDEX capture_tags_by_tag ON capture_tags (tag_id);
    ",
    // v2 — rutas retiradas a mano, para que el escaneo no las devuelva.
    //
    // Quitar una captura de la galería sin borrar el archivo la saca del índice
    // y deja la imagen en su carpeta. Sin esta tabla, el siguiente escaneo la
    // encontraría y la volvería a meter: el usuario la quita, reaparece, y no
    // hay forma de que se quede fuera.
    //
    // Guarda solo la ruta. No hace falta más: la pregunta que responde es «¿el
    // usuario ya dijo que esta no la quiere?».
    "
    CREATE TABLE dismissed (
        path TEXT PRIMARY KEY
    );
    ",
    // v3 — álbumes de proyecto (HU-31).
    //
    // # Por qué un álbum no es una etiqueta
    //
    // Se parecen: las dos agrupan capturas y las dos filtran la galería. La
    // diferencia está en quién manda sobre su existencia. Una etiqueta vive
    // mientras alguien la use —`prune_tags` borra las que se quedan sin
    // capturas— porque una etiqueta sin nada etiquetado no significa nada.
    //
    // Un álbum de proyecto es al revés: se crea **antes** de tener nada dentro
    // y sigue estando ahí cuando se vacía. «Proyecto Rimac» existe porque el
    // usuario dijo que existe, no porque tenga fotos hoy. Por eso tiene tabla
    // propia con su nombre y su fecha, y por eso vaciarlo no lo borra.
    //
    // `NOCASE` por el mismo motivo que en `tags`: nadie recuerda si lo escribió
    // con mayúscula la primera vez.
    "
    CREATE TABLE albums (
        id         INTEGER PRIMARY KEY,
        name       TEXT NOT NULL UNIQUE COLLATE NOCASE,
        created_at TEXT NOT NULL
    );

    -- Una captura puede estar en varios álbumes, y un álbum tiene varias
    -- capturas: la clave primaria compuesta es lo que impide meter la misma
    -- dos veces en el mismo álbum.
    --
    -- El `CASCADE` va en los dos lados y significa cosas distintas: borrar un
    -- álbum suelta sus capturas (que siguen en la biblioteca), y borrar una
    -- captura la saca de los álbumes donde estuviera.
    CREATE TABLE album_captures (
        album_id   INTEGER NOT NULL REFERENCES albums   (id) ON DELETE CASCADE,
        capture_id INTEGER NOT NULL REFERENCES captures (id) ON DELETE CASCADE,
        PRIMARY KEY (album_id, capture_id)
    );

    CREATE INDEX album_captures_by_capture ON album_captures (capture_id);
    ",
    // v4 — qué capturas tienen una marca **quemada dentro del archivo** (HU-32).
    //
    // # Esta columna quedó con otro significado del que nació
    //
    // Se creó para llevar la cuenta de a cuáles se les había aplicado la marca
    // reescribiendo el archivo. Esa función se retiró: la marca pasó a ser una
    // capa que se compone al enseñar y al compartir, y no toca la imagen.
    //
    // Pero lo que aquella función dejó hecho **no se puede deshacer**, y en una
    // biblioteca real quedaron 599 capturas con el logo estampado encima. La
    // columna se queda para saber cuáles son, y sirve para dos cosas concretas:
    //
    //   - no pintarles la capa, que se vería como una segunda marca encima de
    //     la que ya llevan dentro;
    //   - poder decírselo al usuario, porque es lo único que explica por qué
    //     esas capturas no se quedan limpias al apagar la marca.
    //
    // Guarda el nombre del logo, que es lo que permite decir cuál se estampó.
    "
    ALTER TABLE captures ADD COLUMN watermark TEXT;
    ",
    // v5 — la edición como documento, no como imagen aplanada (HU-15).
    //
    // # Por qué el JSON del editor y no un PNG
    //
    // Hasta ahora editar una captura producía una imagen nueva y ahí acababa
    // todo: las anotaciones quedaban horneadas en los píxeles y no había forma
    // de volver al original ni de retocar lo que se hizo. Guardar el documento
    // —las anotaciones, el recorte, los giros— deja las tres cosas resueltas a
    // la vez: el archivo sigue siendo el original, se puede volver a él
    // borrando esta columna, y se puede seguir editando donde se dejó.
    //
    // Es texto y no una tabla de anotaciones porque el editor ya tiene su
    // propio formato y lo entiende entero. Partirlo en filas obligaría a
    // mantener dos modelos en paralelo —el del editor y el de la base— y a
    // migrarlos juntos cada vez que aparezca una herramienta nueva.
    "
    ALTER TABLE captures ADD COLUMN edits TEXT;
    ",
    // v6 — la edición también como imagen, además de como documento (HU-34).
    //
    // # Por qué vuelve a haber un PNG si la v5 lo quitó
    //
    // La v5 dejó la edición como documento para que el archivo siguiera siendo
    // el original. Eso resolvió la integridad, pero dejó una pregunta sin
    // respuesta fuera del editor: «copia la versión editada». La galería no
    // sabe dibujar el documento —solo el lienzo del editor sabe—, así que la
    // única forma de copiarla era abrir el editor y pulsar Copiar.
    //
    // Esta columna guarda la **ruta** de la imagen ya aplanada que el editor
    // manda al guardar la edición. No sustituye al documento: el documento
    // sigue siendo la verdad y lo que se reabre; la imagen es una copia
    // derivada, como la miniatura, y se borra con la edición.
    "
    ALTER TABLE captures ADD COLUMN edited TEXT;
    ",
    // v7 — el código del que salió una imagen de código (HU-39).
    //
    // # Por qué una imagen necesita guardar texto
    //
    // Una imagen de código se fabrica: se escribe el código, se elige lenguaje,
    // tema y marco, y Snat dibuja el PNG. El PNG son píxeles, y de los píxeles
    // no se saca el texto de vuelta: sin esta columna, cambiar una línea
    // obligaría a volver a teclear el fragmento entero.
    //
    // Guarda el fragmento en JSON —código, lenguaje, tema, marco, título y las
    // medidas—, que es justo lo que hace falta para volver a dibujar la misma
    // imagen. Es la misma decisión que la v5 tomó con el documento del editor, y
    // por el mismo motivo: lo que se guarda es **de dónde sale** la imagen, no
    // la imagen.
    //
    // # Por qué aquí y no dentro del archivo
    //
    // Se consultó. Dentro del PNG la imagen sería autosuficiente —se podría
    // llevar a otro equipo y seguir editándola—, pero cualquiera con el archivo
    // leería el código aunque la imagen lo tuviera tapado, y la galería tendría
    // que abrir y decodificar cada PNG para saber cuáles llevan código. En la
    // biblioteca la pregunta «¿esta se puede editar?» es una columna.
    "
    ALTER TABLE captures ADD COLUMN snippet TEXT;
    ",
    // v8 — espacios de trabajo en vez de álbumes (HU-31).
    //
    // # Qué cambia respecto al álbum
    //
    // El álbum agrupaba **después**: se capturaba, se marcaba y se metía. Y una
    // captura podía estar en varios. Lo que se pidió es otra cosa: *trabajar
    // dentro de* un espacio, de modo que lo que se capture caiga ahí solo y la
    // galería enseñe solo eso. Un espacio es un sitio donde se está, no una
    // lista en la que se apunta; y en un sitio se está en uno solo.
    //
    // Por eso la pertenencia pasa de una tabla intermedia a una **columna de la
    // captura**: una captura tiene un espacio o ninguno. Y por eso hay un
    // espacio **activo**, que vive aquí y no en la configuración: es un
    // identificador de esta biblioteca, y guardarlo fuera dejaría a la
    // configuración apuntando a algo que un índice reiniciado no tiene.
    //
    // # Qué pasa con lo que había
    //
    // Cada álbum se convierte en un espacio con el mismo identificador, nombre
    // y fecha, así que nada que apuntara a él deja de encontrarlo. Cada captura
    // se queda en el **primer** álbum en que la metieron: con el modelo nuevo
    // no puede estar en dos, y el primero es el proyecto al que se archivó
    // originalmente. Las demás pertenencias se pierden a sabiendas; se dice en
    // el registro de cambios.
    //
    // `ON DELETE SET NULL` y no `CASCADE`: borrar un espacio suelta sus
    // capturas, que se quedan en la biblioteca sin espacio. Cerrar un trabajo
    // no es tirar sus imágenes, igual que con el álbum.
    //
    // El índice único parcial es lo que impide que haya dos activos aunque dos
    // ventanas escriban a la vez.
    "
    CREATE TABLE workspaces (
        id         INTEGER PRIMARY KEY,
        name       TEXT    NOT NULL UNIQUE COLLATE NOCASE,
        created_at TEXT    NOT NULL,
        active     INTEGER NOT NULL DEFAULT 0
    );

    CREATE UNIQUE INDEX workspaces_one_active ON workspaces (active) WHERE active = 1;

    INSERT INTO workspaces (id, name, created_at)
    SELECT id, name, created_at FROM albums;

    ALTER TABLE captures ADD COLUMN workspace_id INTEGER
        REFERENCES workspaces (id) ON DELETE SET NULL;

    UPDATE captures SET workspace_id = (
        SELECT MIN(ac.album_id) FROM album_captures ac WHERE ac.capture_id = captures.id
    );

    CREATE INDEX captures_by_workspace ON captures (workspace_id);

    DROP TABLE album_captures;
    DROP TABLE albums;
    ",
    // v9 — la miniatura de la versión editada (HU-34).
    //
    // La galería enseña miniaturas, y hasta aquí solo había una por captura:
    // la del original. Con la edición guardada como documento (v5) y aplanada
    // como imagen (v6), faltaba poder **mirar la galería en su versión
    // editada**: ver de un vistazo qué quedó de cada captura después de
    // anotarla, sin abrir una a una.
    //
    // Es una columna aparte y no una sustitución de `thumbnail` porque las dos
    // vistas tienen que poder convivir: el original sigue siendo el archivo,
    // y la edición se puede descartar. Nace vacía; se escribe al guardar la
    // edición y se rellena para las ediciones anteriores la primera vez que
    // se pide la vista.
    "
    ALTER TABLE captures ADD COLUMN edited_thumbnail TEXT;
    ",
];

/// Versión del esquema que entiende este binario.
pub const VERSION: u32 = STEPS.len() as u32;

/// Comprueba que el esquema sea el de este binario, **sin migrar nada**.
///
/// Es lo que necesita quien abre la biblioteca en solo lectura (el servidor
/// MCP): migrar es escribir, y escribir en el índice del usuario desde un
/// proceso que prometió no hacerlo sería peor que no abrirlo. Y hay un daño
/// concreto detrás: una migración desde un binario más nuevo dejaría el archivo
/// en una versión que el Snat instalado **rechaza abrir**, así que la galería
/// del usuario se quedaría vacía por haber leído su biblioteca.
///
/// # Errors
///
/// Devuelve [`crate::LibraryError::Corrupt`] si el archivo es de una versión
/// distinta de la que este binario entiende, diciendo cuál en cada caso.
pub fn check(connection: &Connection) -> Result<()> {
    let current: u32 =
        connection.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))? as u32;

    if current == VERSION {
        return Ok(());
    }

    Err(crate::LibraryError::Corrupt {
        id: 0,
        reason: if current > VERSION {
            format!("la biblioteca es de la versión {current} y esto entiende hasta la {VERSION}")
        } else {
            format!(
                "la biblioteca está en la versión {current} y esto espera la {VERSION}: ábrela \
                 una vez con Snat, que es quien migra"
            )
        },
    })
}

/// Deja la conexión lista para usarse: opciones, esquema y migraciones.
///
/// # Errors
///
/// Devuelve [`crate::LibraryError::Database`] si algún paso falla, y
/// [`crate::LibraryError::Corrupt`] si el archivo viene de una versión de Snat
/// más nueva que esta.
pub fn prepare(connection: &Connection) -> Result<()> {
    // Las claves ajenas están desactivadas por defecto en SQLite; sin esto, el
    // `ON DELETE CASCADE` de `capture_tags` no haría nada y borrar una captura
    // dejaría sus etiquetas colgando.
    connection.execute_batch("PRAGMA foreign_keys = ON;")?;

    // WAL deja leer la galería mientras se escribe una captura nueva.
    connection.pragma_update(None, "journal_mode", "WAL")?;

    let current: u32 =
        connection.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))? as u32;

    if current > VERSION {
        return Err(crate::LibraryError::Corrupt {
            id: 0,
            reason: format!(
                "la biblioteca es de la versión {current} y este Snat entiende hasta la {VERSION}"
            ),
        });
    }

    for (index, step) in STEPS.iter().enumerate().skip(current as usize) {
        let target = index + 1;
        tracing::info!(target_version = target, "migrando la biblioteca");

        // Cada paso va en su transacción: si el segundo falla, el primero queda
        // aplicado y anotado, y el siguiente arranque continúa donde se quedó.
        connection
            .execute_batch(&format!("BEGIN; {step} PRAGMA user_version = {target}; COMMIT;"))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn migrated() -> Connection {
        let connection = Connection::open_in_memory().unwrap();
        prepare(&connection).unwrap();
        connection
    }

    fn user_version(connection: &Connection) -> u32 {
        connection.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0)).unwrap() as u32
    }

    #[test]
    fn preparing_a_new_database_reaches_the_current_version() {
        assert_eq!(user_version(&migrated()), VERSION);
    }

    #[test]
    fn the_expected_tables_exist() {
        let connection = migrated();
        let count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name IN ('captures', 'tags', 'capture_tags')",
                [],
                |row| row.get(0),
            )
            .unwrap();

        assert_eq!(count, 3);
    }

    #[test]
    fn preparing_twice_is_harmless() {
        let connection = migrated();
        prepare(&connection).unwrap();

        assert_eq!(user_version(&connection), VERSION);
    }

    #[test]
    fn foreign_keys_are_enforced() {
        let connection = migrated();
        // Sin `PRAGMA foreign_keys = ON` esta inserción pasaría.
        let orphan = connection
            .execute("INSERT INTO capture_tags (capture_id, tag_id) VALUES (999, 999)", []);

        assert!(orphan.is_err(), "la clave ajena debería haber rechazado la fila");
    }

    #[test]
    fn tags_are_case_insensitive() {
        let connection = migrated();
        connection.execute("INSERT INTO tags (name) VALUES ('Trabajo')", []).unwrap();

        let duplicate = connection.execute("INSERT INTO tags (name) VALUES ('trabajo')", []);

        assert!(duplicate.is_err(), "«trabajo» y «Trabajo» deben ser la misma etiqueta");
    }

    #[test]
    fn a_database_from_the_future_is_refused() {
        let connection = Connection::open_in_memory().unwrap();
        connection.pragma_update(None, "user_version", i64::from(VERSION) + 1).unwrap();

        let err = prepare(&connection).unwrap_err();
        assert!(matches!(err, crate::LibraryError::Corrupt { .. }));
    }

    /// Deja la conexión en la versión 1, con los pasos posteriores sin aplicar.
    ///
    /// Simula la biblioteca que ya tiene un usuario que viene de una versión
    /// anterior de Snat.
    fn en_la_version_1() -> Connection {
        en_la_version(1)
    }

    /// Deja la conexión en la versión pedida, con los pasos posteriores sin aplicar.
    fn en_la_version(hasta: usize) -> Connection {
        let connection = Connection::open_in_memory().unwrap();
        connection.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        for (index, step) in STEPS.iter().enumerate().take(hasta) {
            connection
                .execute_batch(&format!(
                    "BEGIN; {step} PRAGMA user_version = {}; COMMIT;",
                    index + 1
                ))
                .unwrap();
        }
        connection
    }

    #[test]
    fn una_biblioteca_con_datos_sobrevive_a_la_migracion() {
        // La comprobación que de verdad importa al añadir un paso: quien ya
        // tenía capturas indexadas no puede perderlas al actualizar. Sin esto,
        // un paso mal escrito se descubriría en la máquina del usuario.
        let connection = en_la_version_1();
        connection
            .execute(
                "INSERT INTO captures (path, captured_at, source, width, height, bytes)
                 VALUES ('C:\\Capturas\\vieja.png', '2026-01-01T00:00:00+00:00', 'Región', 8, 6, 99)",
                [],
            )
            .unwrap();
        connection.execute("INSERT INTO tags (name) VALUES ('trabajo')", []).unwrap();
        connection
            .execute("INSERT INTO capture_tags (capture_id, tag_id) VALUES (1, 1)", [])
            .unwrap();

        prepare(&connection).unwrap();

        assert_eq!(user_version(&connection), VERSION, "no llegó a la versión actual");

        let capturas: i64 =
            connection.query_row("SELECT COUNT(*) FROM captures", [], |r| r.get(0)).unwrap();
        let etiquetas: i64 =
            connection.query_row("SELECT COUNT(*) FROM capture_tags", [], |r| r.get(0)).unwrap();
        let ruta: String =
            connection.query_row("SELECT path FROM captures", [], |r| r.get(0)).unwrap();

        assert_eq!(capturas, 1, "la captura se perdió al migrar");
        assert_eq!(etiquetas, 1, "la etiqueta se perdió al migrar");
        assert_eq!(ruta, r"C:\Capturas\vieja.png");
    }

    #[test]
    fn migrar_desde_la_version_1_crea_la_tabla_de_retiradas() {
        let connection = en_la_version_1();
        assert!(
            connection.execute("SELECT path FROM dismissed", []).is_err(),
            "la v1 no debería tener la tabla todavía"
        );

        prepare(&connection).unwrap();

        connection
            .execute("INSERT INTO dismissed (path) VALUES ('C:\\x.png')", [])
            .expect("la tabla debería existir tras migrar");
    }

    #[test]
    fn una_ruta_retirada_es_unica() {
        let connection = migrated();
        let insert = "INSERT INTO dismissed (path) VALUES ('C:\\x.png')";

        connection.execute(insert, []).unwrap();
        assert!(connection.execute(insert, []).is_err(), "la ruta retirada debe ser única");
    }

    #[test]
    fn migrar_desde_la_version_1_anade_la_columna_de_la_marca() {
        let connection = en_la_version_1();
        assert!(
            connection.execute("SELECT watermark FROM captures", []).is_err(),
            "la v1 no debería tener la columna todavía"
        );

        prepare(&connection).unwrap();

        connection
            .execute(
                "INSERT INTO captures (path, captured_at, source, width, height, bytes, watermark)
                 VALUES ('C:\\x.png', '2026-01-01T00:00:00+00:00', 'Región', 1, 1, 1, 'logo.png')",
                [],
            )
            .expect("la columna debería existir tras migrar");
    }

    #[test]
    fn una_captura_de_antes_no_se_da_por_marcada() {
        // La columna nace vacía, y eso tiene que significar «sin marca»: si
        // llegara a leerse como marcada, las capturas de siempre quedarían
        // fuera de la primera aplicación y el usuario no vería su logo.
        let connection = en_la_version_1();
        connection
            .execute(
                "INSERT INTO captures (path, captured_at, source, width, height, bytes)
                 VALUES ('C:\\vieja.png', '2026-01-01T00:00:00+00:00', 'Región', 8, 6, 99)",
                [],
            )
            .unwrap();

        prepare(&connection).unwrap();

        let marca: Option<String> =
            connection.query_row("SELECT watermark FROM captures", [], |row| row.get(0)).unwrap();

        assert_eq!(marca, None, "una captura anterior a la columna no lleva marca");
    }

    #[test]
    fn migrar_desde_la_version_1_anade_la_miniatura_de_la_edicion() {
        let connection = en_la_version_1();
        assert!(
            connection.execute("SELECT edited_thumbnail FROM captures", []).is_err(),
            "la v1 no debería tener la columna todavía"
        );

        prepare(&connection).unwrap();

        connection
            .execute(
                "INSERT INTO captures
                     (path, captured_at, source, width, height, bytes, edited_thumbnail)
                 VALUES ('C:\\x.png', '2026-01-01T00:00:00+00:00', 'Región', 1, 1, 1, 'C:\\m.png')",
                [],
            )
            .expect("la columna debería existir tras migrar");
    }

    #[test]
    fn migrar_desde_la_version_1_anade_la_columna_de_la_imagen_editada() {
        let connection = en_la_version_1();
        assert!(
            connection.execute("SELECT edited FROM captures", []).is_err(),
            "la v1 no debería tener la columna todavía"
        );

        prepare(&connection).unwrap();

        connection
            .execute(
                "INSERT INTO captures (path, captured_at, source, width, height, bytes, edited)
                 VALUES ('C:\\x.png', '2026-01-01T00:00:00+00:00', 'Región', 1, 1, 1, 'C:\\e.png')",
                [],
            )
            .expect("la columna debería existir tras migrar");
    }

    #[test]
    fn migrar_desde_la_version_1_crea_la_tabla_de_espacios() {
        let connection = en_la_version_1();
        assert!(
            connection.execute("SELECT id FROM workspaces", []).is_err(),
            "la v1 no debería tener la tabla todavía"
        );

        prepare(&connection).unwrap();

        connection
            .execute(
                "INSERT INTO workspaces (name, created_at) VALUES ('Rimac', '2026-08-29T00:00:00+00:00')",
                [],
            )
            .expect("la tabla debería existir tras migrar");
        connection
            .execute(
                "INSERT INTO captures (path, captured_at, source, width, height, bytes, workspace_id)
                 VALUES ('C:\\x.png', '2026-01-01T00:00:00+00:00', 'Región', 1, 1, 1, 1)",
                [],
            )
            .expect("la columna del espacio debería existir tras migrar");
    }

    #[test]
    fn los_albumes_se_convierten_en_espacios_al_migrar() {
        // La comprobación que importa a quien ya usaba álbumes: ninguno se
        // pierde, y cada captura se queda en el primero en que la metieron.
        let connection = en_la_version(3);
        for ruta in ["a", "b", "c"] {
            connection
                .execute(
                    &format!(
                        "INSERT INTO captures (path, captured_at, source, width, height, bytes)
                         VALUES ('C:\\Capturas\\{ruta}.png', '2026-01-01T00:00:00+00:00', 'Región', 8, 6, 99)"
                    ),
                    [],
                )
                .unwrap();
        }
        connection
            .execute(
                "INSERT INTO albums (id, name, created_at) VALUES
                 (7, 'Rimac', '2026-08-29T00:00:00+00:00'),
                 (9, 'Stefanini', '2026-08-30T00:00:00+00:00')",
                [],
            )
            .unwrap();
        // La «a» está en los dos, la «b» solo en el segundo, la «c» en ninguno.
        connection
            .execute(
                "INSERT INTO album_captures (album_id, capture_id) VALUES (7, 1), (9, 1), (9, 2)",
                [],
            )
            .unwrap();

        prepare(&connection).unwrap();

        let espacios: Vec<(i64, String)> = connection
            .prepare("SELECT id, name FROM workspaces ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            espacios,
            vec![(7, "Rimac".to_owned()), (9, "Stefanini".to_owned())],
            "los álbumes tienen que seguir ahí, con su mismo identificador"
        );

        let espacio_de = |id: i64| -> Option<i64> {
            connection
                .query_row("SELECT workspace_id FROM captures WHERE id = ?1", [id], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(espacio_de(1), Some(7), "la que estaba en dos se queda en el primero");
        assert_eq!(espacio_de(2), Some(9));
        assert_eq!(espacio_de(3), None, "la que no estaba en ninguno sigue sin espacio");

        assert!(
            connection.execute("SELECT 1 FROM albums", []).is_err(),
            "la tabla vieja no debería quedar"
        );
        let activos: i64 = connection
            .query_row("SELECT COUNT(*) FROM workspaces WHERE active = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            activos, 0,
            "migrar no puede ponerse a trabajar en ningún espacio por su cuenta"
        );
    }

    #[test]
    fn el_nombre_de_un_espacio_no_distingue_mayusculas() {
        let connection = migrated();
        connection
            .execute(
                "INSERT INTO workspaces (name, created_at) VALUES ('Rimac', '2026-08-29T00:00:00+00:00')",
                [],
            )
            .unwrap();

        let duplicado = connection.execute(
            "INSERT INTO workspaces (name, created_at) VALUES ('rimac', '2026-08-29T00:00:00+00:00')",
            [],
        );

        assert!(duplicado.is_err(), "«rimac» y «Rimac» deben ser el mismo espacio");
    }

    #[test]
    fn solo_puede_haber_un_espacio_activo() {
        // Lo garantiza la base y no el código que la usa: dos ventanas que
        // activen a la vez no pueden dejar dos encendidos.
        let connection = migrated();
        connection
            .execute(
                "INSERT INTO workspaces (name, created_at, active) VALUES
                 ('Rimac', '2026-08-29T00:00:00+00:00', 1)",
                [],
            )
            .unwrap();

        let segundo = connection.execute(
            "INSERT INTO workspaces (name, created_at, active) VALUES
             ('Stefanini', '2026-08-29T00:00:00+00:00', 1)",
            [],
        );

        assert!(segundo.is_err(), "no puede haber dos espacios activos");
    }

    /// Una captura dentro de un espacio, los dos recién creados.
    fn con_una_captura_en_un_espacio() -> Connection {
        let connection = migrated();
        connection
            .execute(
                "INSERT INTO workspaces (name, created_at) VALUES ('Rimac', '2026-08-29T00:00:00+00:00')",
                [],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO captures (path, captured_at, source, width, height, bytes, workspace_id)
                 VALUES ('C:\\Capturas\\a.png', '2026-01-01T00:00:00+00:00', 'Región', 8, 6, 99, 1)",
                [],
            )
            .unwrap();
        connection
    }

    #[test]
    fn borrar_un_espacio_no_borra_sus_capturas() {
        // El criterio de la HU-31 que más fácil sería incumplir: cerrar un
        // espacio es una operación sobre el espacio, no sobre las imágenes.
        let connection = con_una_captura_en_un_espacio();

        connection.execute("DELETE FROM workspaces WHERE id = 1", []).unwrap();

        let capturas: i64 =
            connection.query_row("SELECT COUNT(*) FROM captures", [], |r| r.get(0)).unwrap();
        let espacio: Option<i64> = connection
            .query_row("SELECT workspace_id FROM captures WHERE id = 1", [], |r| r.get(0))
            .unwrap();

        assert_eq!(capturas, 1, "borrar el espacio se llevó por delante la captura");
        assert_eq!(espacio, None, "la captura debería haberse quedado sin espacio");
    }

    #[test]
    fn borrar_una_captura_no_toca_su_espacio() {
        let connection = con_una_captura_en_un_espacio();

        connection.execute("DELETE FROM captures WHERE id = 1", []).unwrap();

        let espacios: i64 =
            connection.query_row("SELECT COUNT(*) FROM workspaces", [], |r| r.get(0)).unwrap();

        assert_eq!(espacios, 1, "el espacio tiene que sobrevivir a quedarse vacío");
    }

    #[test]
    fn the_path_of_a_capture_is_unique() {
        let connection = migrated();
        let insert = "INSERT INTO captures (path, captured_at, source, width, height, bytes)
                      VALUES ('C:\\x.png', '2026-01-01T00:00:00+00:00', 'Región', 1, 1, 1)";

        connection.execute(insert, []).unwrap();
        assert!(connection.execute(insert, []).is_err(), "la ruta debe ser única");
    }
}
