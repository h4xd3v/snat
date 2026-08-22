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
];

/// Versión del esquema que entiende este binario.
pub const VERSION: u32 = STEPS.len() as u32;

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

    #[test]
    fn the_path_of_a_capture_is_unique() {
        let connection = migrated();
        let insert = "INSERT INTO captures (path, captured_at, source, width, height, bytes)
                      VALUES ('C:\\x.png', '2026-01-01T00:00:00+00:00', 'Región', 1, 1, 1)";

        connection.execute(insert, []).unwrap();
        assert!(connection.execute(insert, []).is_err(), "la ruta debe ser única");
    }
}
