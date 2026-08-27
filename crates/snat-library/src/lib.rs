//! Biblioteca de capturas de Snat (HU-25, HU-26).
//!
//! Cada captura que llega a disco se indexa en SQLite con su fecha, su origen,
//! sus dimensiones y una miniatura. Sobre ese índice se apoyan la galería, la
//! búsqueda, las etiquetas y los favoritos.
//!
//! # Qué indexa y qué no
//!
//! Solo lo que existe como archivo. Una captura que va únicamente al
//! portapapeles no deja nada que catalogar, y una fila apuntando a la nada sería
//! peor que no tenerla. La biblioteca tampoco vigila el disco: si el usuario
//! mueve o borra una captura desde el Explorador, la fila sigue ahí y
//! [`Capture::exists`] es lo que permite decirlo en la galería.
//!
//! # Concurrencia
//!
//! La conexión no es `Sync`, así que quien la use la protege con un `Mutex`. Es
//! deliberado: las escrituras son una por captura y las lecturas una por
//! pantalla de galería, de modo que un pool no compraría nada y sí añadiría
//! configuración que mantener.
//!
//! ```
//! use snat_library::{Library, Query};
//!
//! let library = Library::open_in_memory()?;
//! assert!(library.list(&Query::all())?.is_empty());
//! # Ok::<(), snat_library::LibraryError>(())
//! ```

pub mod entry;
pub mod error;
pub mod query;
pub mod schema;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension as _, params, params_from_iter};

pub use entry::{Capture, NewCapture};
pub use error::{LibraryError, Result};
pub use query::{DEFAULT_LIMIT, Query};

/// Columnas de una captura, en el orden en que las lee [`read_capture`].
const COLUMNS: &str = "c.id, c.path, c.thumbnail, c.captured_at, c.source,
                       c.width, c.height, c.bytes, c.favorite, c.text";

/// El índice de capturas.
pub struct Library {
    connection: Connection,
}

impl Library {
    /// Abre —o crea— la biblioteca en la ruta indicada, ya migrada.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Open`] si el archivo no se puede abrir y
    /// [`LibraryError::Core`] si su carpeta no se puede crear.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            snat_core::paths::ensure_dir(parent)?;
        }

        let connection = Connection::open(path)
            .map_err(|source| LibraryError::Open { path: path.to_path_buf(), source })?;

        schema::prepare(&connection)?;
        tracing::info!(path = %path.display(), "biblioteca abierta");
        Ok(Self { connection })
    }

    /// Abre la biblioteca en la ruta estándar (`%APPDATA%\snat\library.sqlite`).
    ///
    /// # Errors
    ///
    /// Igual que [`Library::open`].
    pub fn open_default() -> Result<Self> {
        Self::open(&snat_core::paths::library_db()?)
    }

    /// Biblioteca en memoria, para pruebas.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Database`] si SQLite no puede crearla.
    pub fn open_in_memory() -> Result<Self> {
        let connection = Connection::open_in_memory()?;
        schema::prepare(&connection)?;
        Ok(Self { connection })
    }

    /// Indexa una captura recién guardada y devuelve su identificador.
    ///
    /// Si esa ruta ya estaba indexada se actualizan sus datos en lugar de
    /// duplicarla, conservando etiquetas y favorito: volver a guardar sobre el
    /// mismo archivo es reemplazar la captura, no añadir otra.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Database`] si la inserción falla.
    pub fn record(&self, capture: &NewCapture) -> Result<i64> {
        self.connection.execute(
            "INSERT INTO captures (path, thumbnail, captured_at, source, width, height, bytes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (path) DO UPDATE SET
                 thumbnail   = excluded.thumbnail,
                 captured_at = excluded.captured_at,
                 source      = excluded.source,
                 width       = excluded.width,
                 height      = excluded.height,
                 bytes       = excluded.bytes",
            params![
                path_to_text(&capture.path),
                capture.thumbnail.as_deref().map(path_to_text),
                entry::encode_instant(capture.captured_at),
                capture.source,
                capture.width,
                capture.height,
                capture.bytes as i64,
            ],
        )?;

        // Indexar levanta el veto de [`Self::dismiss`]: si la ruta vuelve a
        // entrar es porque alguien la trajo a propósito —una captura nueva sobre
        // el mismo archivo, o una importación explícita— y eso manda sobre un
        // «no la quiero» anterior. Sin esto, retirar una imagen una vez la
        // dejaría inimportable para siempre sin decir por qué.
        self.connection.execute(
            "DELETE FROM dismissed WHERE path = ?1",
            params![path_to_text(&capture.path)],
        )?;

        let id = self.connection.query_row(
            "SELECT id FROM captures WHERE path = ?1",
            params![path_to_text(&capture.path)],
            |row| row.get(0),
        )?;

        tracing::debug!(id, path = %capture.path.display(), "captura indexada");
        Ok(id)
    }

    /// `true` si esa ruta ya está en el índice.
    ///
    /// La usa el escaneo de la carpeta para no volver a decodificar imágenes que
    /// ya conoce: leer un PNG grande cuesta, y la pregunta se responde con una
    /// consulta sobre una columna `UNIQUE`.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Database`] si la consulta falla.
    pub fn knows(&self, path: &Path) -> Result<bool> {
        let found: Option<i64> = self
            .connection
            .query_row(
                "SELECT id FROM captures WHERE path = ?1",
                params![path_to_text(path)],
                |row| row.get(0),
            )
            .optional()?;

        Ok(found.is_some())
    }

    /// Anota que el usuario retiró esa ruta de la galería.
    ///
    /// Solo tiene sentido cuando el archivo **se queda en disco**: si se borró,
    /// el escaneo no lo va a encontrar y no hay nada que recordar.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Database`] si la inserción falla.
    pub fn dismiss(&self, path: &Path) -> Result<()> {
        self.connection.execute(
            "INSERT INTO dismissed (path) VALUES (?1) ON CONFLICT (path) DO NOTHING",
            params![path_to_text(path)],
        )?;

        Ok(())
    }

    /// `true` si el usuario retiró esa ruta y el escaneo debe respetarlo.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Database`] si la consulta falla.
    pub fn is_dismissed(&self, path: &Path) -> Result<bool> {
        let found: Option<String> = self
            .connection
            .query_row(
                "SELECT path FROM dismissed WHERE path = ?1",
                params![path_to_text(path)],
                |row| row.get(0),
            )
            .optional()?;

        Ok(found.is_some())
    }

    /// Devuelve una captura por su identificador.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::NotFound`] si ya no está indexada.
    pub fn get(&self, id: i64) -> Result<Capture> {
        let mut capture = self
            .connection
            .query_row(
                &format!("SELECT {COLUMNS} FROM captures c WHERE c.id = ?1"),
                params![id],
                read_capture,
            )
            .optional()?
            .ok_or(LibraryError::NotFound { id })?;

        capture.tags = self.tags_of(id)?;
        Ok(capture)
    }

    /// Busca capturas, de la más reciente a la más antigua (HU-25).
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Database`] si la consulta falla.
    pub fn list(&self, query: &Query) -> Result<Vec<Capture>> {
        let mut clauses = Vec::new();
        let mut bindings: Vec<Value> = Vec::new();

        if let Some(term) = query.search_term() {
            // El mismo patrón se compara con tres columnas; se enlaza una vez y
            // se referencia por posición.
            bindings.push(Value::Text(query::like_pattern(term)));
            let slot = bindings.len();
            clauses.push(format!(
                r"(c.path LIKE ?{slot} ESCAPE '\'
                   OR c.source LIKE ?{slot} ESCAPE '\'
                   OR IFNULL(c.text, '') LIKE ?{slot} ESCAPE '\')"
            ));
        }

        if let Some(tag) = query.tag_name() {
            bindings.push(Value::Text(tag.to_owned()));
            let slot = bindings.len();
            clauses.push(format!(
                "EXISTS (SELECT 1 FROM capture_tags ct
                         JOIN tags t ON t.id = ct.tag_id
                         WHERE ct.capture_id = c.id AND t.name = ?{slot})"
            ));
        }

        if query.favorites_only {
            clauses.push("c.favorite = 1".to_owned());
        }

        let filter = if clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", clauses.join(" AND "))
        };

        bindings.push(Value::Integer(i64::from(query.effective_limit())));
        bindings.push(Value::Integer(i64::from(query.offset)));
        let limit_slot = bindings.len() - 1;
        let offset_slot = bindings.len();

        // El desempate por `id` mantiene el orden estable entre páginas cuando
        // dos capturas comparten marca de tiempo.
        let sql = format!(
            "SELECT {COLUMNS} FROM captures c {filter}
             ORDER BY c.captured_at DESC, c.id DESC
             LIMIT ?{limit_slot} OFFSET ?{offset_slot}"
        );

        let mut statement = self.connection.prepare(&sql)?;
        let rows = statement.query_map(params_from_iter(bindings), read_capture)?;

        let mut captures = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        self.attach_tags(&mut captures)?;
        Ok(captures)
    }

    /// Cuántas capturas hay indexadas en total.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Database`] si la consulta falla.
    pub fn count(&self) -> Result<u32> {
        let total: i64 =
            self.connection.query_row("SELECT COUNT(*) FROM captures", [], |row| row.get(0))?;
        Ok(u32::try_from(total).unwrap_or(u32::MAX))
    }

    /// Marca o desmarca una captura como favorita (HU-26).
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::NotFound`] si la captura ya no está indexada.
    pub fn set_favorite(&self, id: i64, favorite: bool) -> Result<()> {
        let changed = self.connection.execute(
            "UPDATE captures SET favorite = ?2 WHERE id = ?1",
            params![id, i64::from(favorite)],
        )?;

        if changed == 0 { Err(LibraryError::NotFound { id }) } else { Ok(()) }
    }

    /// Guarda el texto reconocido en una captura (HU-23).
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::NotFound`] si la captura ya no está indexada.
    pub fn set_text(&self, id: i64, text: &str) -> Result<()> {
        let changed = self
            .connection
            .execute("UPDATE captures SET text = ?2 WHERE id = ?1", params![id, text])?;

        if changed == 0 { Err(LibraryError::NotFound { id }) } else { Ok(()) }
    }

    /// Añade una etiqueta a una captura, creándola si es nueva (HU-26).
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::BlankTag`] si el nombre está vacío y
    /// [`LibraryError::NotFound`] si la captura ya no está indexada.
    pub fn add_tag(&self, id: i64, tag: &str) -> Result<()> {
        let name = tag.trim();
        if name.is_empty() {
            return Err(LibraryError::BlankTag);
        }
        self.ensure_exists(id)?;

        self.connection.execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", params![name])?;

        // `name` es NOCASE, así que esto encuentra la etiqueta escrita de
        // cualquier forma y no crea una segunda.
        self.connection.execute(
            "INSERT OR IGNORE INTO capture_tags (capture_id, tag_id)
             SELECT ?1, id FROM tags WHERE name = ?2",
            params![id, name],
        )?;

        Ok(())
    }

    /// Quita una etiqueta de una captura.
    ///
    /// La etiqueta sigue existiendo aunque se quede sin capturas; limpiarlas es
    /// cosa de [`Library::prune_tags`].
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Database`] si la consulta falla.
    pub fn remove_tag(&self, id: i64, tag: &str) -> Result<()> {
        self.connection.execute(
            "DELETE FROM capture_tags
             WHERE capture_id = ?1
               AND tag_id IN (SELECT id FROM tags WHERE name = ?2)",
            params![id, tag.trim()],
        )?;
        Ok(())
    }

    /// Etiquetas de una captura, en orden alfabético.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Database`] si la consulta falla.
    pub fn tags_of(&self, id: i64) -> Result<Vec<String>> {
        let mut statement = self.connection.prepare(
            "SELECT t.name FROM tags t
             JOIN capture_tags ct ON ct.tag_id = t.id
             WHERE ct.capture_id = ?1
             ORDER BY t.name COLLATE NOCASE",
        )?;

        let names = statement.query_map(params![id], |row| row.get(0))?;
        Ok(names.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Todas las etiquetas en uso, con cuántas capturas tiene cada una.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Database`] si la consulta falla.
    pub fn tags(&self) -> Result<Vec<(String, u32)>> {
        let mut statement = self.connection.prepare(
            "SELECT t.name, COUNT(ct.capture_id) AS total
             FROM tags t
             JOIN capture_tags ct ON ct.tag_id = t.id
             GROUP BY t.id
             ORDER BY t.name COLLATE NOCASE",
        )?;

        let rows = statement.query_map([], |row| {
            let name: String = row.get(0)?;
            let total: i64 = row.get(1)?;
            Ok((name, u32::try_from(total).unwrap_or(u32::MAX)))
        })?;

        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Borra las etiquetas que ya no tiene ninguna captura.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Database`] si la consulta falla.
    pub fn prune_tags(&self) -> Result<usize> {
        Ok(self.connection.execute(
            "DELETE FROM tags
             WHERE id NOT IN (SELECT tag_id FROM capture_tags)",
            [],
        )?)
    }

    /// Quita una captura del índice. No toca el archivo en disco.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::NotFound`] si ya no estaba indexada.
    pub fn forget(&self, id: i64) -> Result<()> {
        let changed = self.connection.execute("DELETE FROM captures WHERE id = ?1", params![id])?;

        if changed == 0 { Err(LibraryError::NotFound { id }) } else { Ok(()) }
    }

    /// Falla si la captura no está indexada.
    fn ensure_exists(&self, id: i64) -> Result<()> {
        let found: Option<i64> = self
            .connection
            .query_row("SELECT id FROM captures WHERE id = ?1", params![id], |row| row.get(0))
            .optional()?;

        found.map(|_| ()).ok_or(LibraryError::NotFound { id })
    }

    /// Rellena las etiquetas de una tanda de capturas con una sola consulta.
    ///
    /// Pedirlas captura a captura serían sesenta viajes por página de galería.
    fn attach_tags(&self, captures: &mut [Capture]) -> Result<()> {
        if captures.is_empty() {
            return Ok(());
        }

        let ids: Vec<Value> = captures.iter().map(|capture| Value::Integer(capture.id)).collect();
        let slots = vec!["?"; ids.len()].join(", ");

        let mut statement = self.connection.prepare(&format!(
            "SELECT ct.capture_id, t.name
             FROM capture_tags ct
             JOIN tags t ON t.id = ct.tag_id
             WHERE ct.capture_id IN ({slots})
             ORDER BY t.name COLLATE NOCASE"
        ))?;

        let rows = statement.query_map(params_from_iter(ids), |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;

        let mut grouped: HashMap<i64, Vec<String>> = HashMap::new();
        for row in rows {
            let (id, name) = row?;
            grouped.entry(id).or_default().push(name);
        }

        for capture in captures {
            capture.tags = grouped.remove(&capture.id).unwrap_or_default();
        }
        Ok(())
    }
}

/// Lee una fila de captura, sin sus etiquetas.
///
/// La fecha se guarda en UTC para que ordene bien, pero quien la lee la quiere
/// en su propia hora; la conversión ocurre aquí y no en la interfaz.
fn read_capture(row: &rusqlite::Row<'_>) -> rusqlite::Result<Capture> {
    let id: i64 = row.get(0)?;
    let bytes: i64 = row.get(7)?;

    let stored: String = row.get(3)?;
    let captured_at = entry::decode_instant(id, &stored)
        .map_err(|source| {
            rusqlite::Error::FromSqlConversionFailure(
                3,
                rusqlite::types::Type::Text,
                Box::new(source),
            )
        })?
        .to_rfc3339();

    Ok(Capture {
        id,
        path: PathBuf::from(row.get::<_, String>(1)?),
        thumbnail: row.get::<_, Option<String>>(2)?.map(PathBuf::from),
        captured_at,
        source: row.get(4)?,
        width: row.get(5)?,
        height: row.get(6)?,
        bytes: bytes.unsigned_abs(),
        favorite: row.get::<_, i64>(8)? != 0,
        text: row.get(9)?,
        tags: Vec::new(),
    })
}

/// Ruta como texto para SQLite.
///
/// Windows admite rutas que no son UTF-8 válido; en ese caso se guarda la
/// versión con reemplazos en lugar de rechazar la captura, porque perder el
/// índice de una captura es peor que guardar su ruta con un carácter raro.
fn path_to_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
