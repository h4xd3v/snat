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
pub mod workspace;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension as _, params, params_from_iter};

pub use entry::{Capture, NewCapture};
pub use error::{LibraryError, Result};
pub use query::{DEFAULT_LIMIT, Query};
pub use workspace::{MAX_WORKSPACE_NAME, Workspace};

/// Columnas de una captura, en el orden en que las lee [`read_capture`].
const COLUMNS: &str = "c.id, c.path, c.thumbnail, c.captured_at, c.source,
                       c.width, c.height, c.bytes, c.favorite, c.text, c.watermark,
                       c.edits, c.edited, c.snippet, c.workspace_id,
                       c.edited_thumbnail";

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

    /// Abre la biblioteca **en solo lectura**, sin migrarla.
    ///
    /// Para quien solo consulta y no quiere tocar el índice del usuario: el
    /// servidor MCP, un diagnóstico, un volcado. La garantía no es de buenas
    /// intenciones, la pone SQLite —la conexión rechaza cualquier escritura— y
    /// el esquema se comprueba en vez de migrarse. Ver [`schema::check`] para
    /// por qué migrar desde aquí sería dañino.
    ///
    /// Se le pone un tiempo de espera: con Snat abierto puede haber una
    /// escritura en curso, y un lector que se rinde al instante convierte una
    /// consulta normal en un error aleatorio.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Open`] si el archivo no existe o no se puede
    /// abrir —en solo lectura no se crea— y [`LibraryError::Corrupt`] si su
    /// esquema no es el que este binario entiende.
    pub fn open_read_only(path: &Path) -> Result<Self> {
        use rusqlite::OpenFlags;

        let connection = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
        )
        .map_err(|source| LibraryError::Open { path: path.to_path_buf(), source })?;

        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        schema::check(&connection)?;

        tracing::info!(path = %path.display(), "biblioteca abierta en solo lectura");
        Ok(Self { connection })
    }

    /// Igual que [`Library::open_read_only`], en la ruta estándar.
    ///
    /// # Errors
    ///
    /// Las mismas que [`Library::open_read_only`], más [`LibraryError::Core`]
    /// si no se puede resolver la carpeta de datos.
    pub fn open_default_read_only() -> Result<Self> {
        Self::open_read_only(&snat_core::paths::library_db()?)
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
    /// duplicarla, conservando etiquetas, favorito y espacio: volver a guardar
    /// sobre el mismo archivo es reemplazar la captura, no añadir otra.
    ///
    /// Una captura **nueva cae en el espacio de trabajo activo** (HU-31), si
    /// hay uno. Es la biblioteca quien lo decide y no quien llama, a propósito:
    /// entran capturas por tres caminos —la captura, la importación y la imagen
    /// de código— y la regla es una sola, «lo que entra mientras se trabaja en
    /// un espacio, entra en el espacio». Con cada camino decidiéndolo por su
    /// cuenta, uno se olvidaría.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Database`] si la inserción falla.
    pub fn record(&self, capture: &NewCapture) -> Result<i64> {
        self.connection.execute(
            "INSERT INTO captures
                 (path, thumbnail, captured_at, source, width, height, bytes, workspace_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, (SELECT id FROM workspaces WHERE active = 1))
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
        let (filter, mut bindings) = filter_of(query);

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

    /// Cuántas capturas cumplen una consulta, sin paginar.
    ///
    /// Es lo que necesita quien pagina para saber si queda algo detrás: el
    /// límite y el salto de la consulta se ignoran. Con [`Library::count`] no
    /// bastaba —cuenta el índice entero— y una búsqueda sin resultados seguía
    /// diciendo «887», que es lo que hacía pasar página sobre la nada.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Database`] si la consulta falla.
    pub fn count_matching(&self, query: &Query) -> Result<u32> {
        let (filter, bindings) = filter_of(query);
        let total: i64 = self.connection.query_row(
            &format!("SELECT COUNT(*) FROM captures c {filter}"),
            params_from_iter(bindings),
            |row| row.get(0),
        )?;
        Ok(u32::try_from(total).unwrap_or(u32::MAX))
    }
}

/// El `WHERE` de una consulta y sus parámetros, compartido por listar y contar.
///
/// Si listar y contar construyeran el filtro cada uno por su lado, acabarían
/// discrepando en algún caso y la paginación mentiría justo ahí.
fn filter_of(query: &Query) -> (String, Vec<Value>) {
    {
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

        // «Las de ninguno» manda sobre «las de este»: ver [`Query::without_workspace`].
        if query.without_workspace {
            clauses.push("c.workspace_id IS NULL".to_owned());
        } else if let Some(workspace) = query.workspace {
            bindings.push(Value::Integer(workspace));
            let slot = bindings.len();
            clauses.push(format!("c.workspace_id = ?{slot}"));
        }

        if query.favorites_only {
            clauses.push("c.favorite = 1".to_owned());
        }

        // Las fechas se comparan como texto: vale porque las dos partes están
        // en UTC y RFC 3339. Ver [`Query::from_bound`]. Desde incluido, hasta
        // excluido.
        if let Some(from) = query.from_bound() {
            bindings.push(Value::Text(from));
            let slot = bindings.len();
            clauses.push(format!("c.captured_at >= ?{slot}"));
        }
        if let Some(to) = query.to_bound() {
            bindings.push(Value::Text(to));
            let slot = bindings.len();
            clauses.push(format!("c.captured_at < ?{slot}"));
        }

        let filter = if clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", clauses.join(" AND "))
        };

        (filter, bindings)
    }
}

impl Library {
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

    /// Anota qué logo lleva estampado una captura, o quita la anotación (HU-32).
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::NotFound`] si la captura ya no está indexada.
    pub fn set_watermark(&self, id: i64, logo: Option<&str>) -> Result<()> {
        let changed = self
            .connection
            .execute("UPDATE captures SET watermark = ?1 WHERE id = ?2", params![logo, id])?;

        if changed == 0 { Err(LibraryError::NotFound { id }) } else { Ok(()) }
    }

    /// Guarda el documento del editor de una captura, o lo borra (HU-15).
    ///
    /// Pasar `None` es **volver al original**: la captura se queda como se
    /// tomó, porque el archivo nunca dejó de serlo. No hay nada que restaurar,
    /// solo que olvidar.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::NotFound`] si la captura ya no está indexada.
    pub fn set_edits(&self, id: i64, edits: Option<&str>) -> Result<()> {
        // Sin documento no hay imagen editada que valga: la ruta se vacía a la
        // vez, para que «volver al original» no deje una imagen huérfana que la
        // galería seguiría ofreciendo como «la versión editada» (HU-34).
        let changed = self.connection.execute(
            "UPDATE captures
             SET edits = ?1,
                 edited = CASE WHEN ?1 IS NULL THEN NULL ELSE edited END,
                 edited_thumbnail = CASE WHEN ?1 IS NULL THEN NULL ELSE edited_thumbnail END
             WHERE id = ?2",
            params![edits, id],
        )?;

        if changed == 0 { Err(LibraryError::NotFound { id }) } else { Ok(()) }
    }

    /// Anota dónde quedó la imagen aplanada de la edición guardada (HU-34).
    ///
    /// Solo tiene sentido con un documento guardado: si la captura no tiene
    /// edición, se rechaza, porque una imagen «editada» de algo que no se
    /// editó no significa nada y la galería la ofrecería igual.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::NotFound`] si la captura ya no está indexada o
    /// no tiene ninguna edición guardada.
    pub fn set_edited(&self, id: i64, edited: Option<&Path>) -> Result<()> {
        // Una imagen nueva deja la miniatura anterior sin dueño —ya no se
        // parece a lo que hay—, así que se borra aquí y quien la escribe la
        // vuelve a poner con [`Library::set_edited_thumbnail`].
        let changed = self.connection.execute(
            "UPDATE captures SET edited = ?1, edited_thumbnail = NULL
             WHERE id = ?2 AND edits IS NOT NULL",
            params![edited.map(path_to_text), id],
        )?;

        if changed == 0 { Err(LibraryError::NotFound { id }) } else { Ok(()) }
    }

    /// Anota dónde quedó la miniatura de la imagen editada (HU-34).
    ///
    /// Solo con una imagen editada anotada: una miniatura de algo que no existe
    /// no significa nada, y la galería la enseñaría igual.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::NotFound`] si la captura ya no está indexada o
    /// no tiene imagen editada.
    pub fn set_edited_thumbnail(&self, id: i64, thumbnail: Option<&Path>) -> Result<()> {
        let changed = self.connection.execute(
            "UPDATE captures SET edited_thumbnail = ?1 WHERE id = ?2 AND edited IS NOT NULL",
            params![thumbnail.map(path_to_text), id],
        )?;

        if changed == 0 { Err(LibraryError::NotFound { id }) } else { Ok(()) }
    }

    /// Capturas con imagen editada pero **sin** su miniatura todavía (HU-34).
    ///
    /// Son las ediciones guardadas antes de que la miniatura existiera. Es la
    /// lista que hay que recorrer para rellenarlas, y se vacía sola conforme
    /// se rellenan.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Database`] si la consulta falla.
    pub fn without_edited_thumbnail(&self) -> Result<Vec<Capture>> {
        let sql = format!(
            "SELECT {COLUMNS} FROM captures c
             WHERE c.edited IS NOT NULL AND c.edited_thumbnail IS NULL
             ORDER BY c.captured_at DESC, c.id DESC"
        );

        let mut statement = self.connection.prepare(&sql)?;
        let rows = statement.query_map([], read_capture)?;

        let mut captures = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        self.attach_tags(&mut captures)?;
        Ok(captures)
    }

    /// Guarda el fragmento de código del que salió una imagen, o lo borra (HU-39).
    ///
    /// Pasar `None` deja la imagen como una captura cualquiera: sigue en la
    /// galería y se puede anotar, pero ya no se podrá editar su código, porque
    /// el código era esto.
    ///
    /// No se toca el archivo ni la miniatura: quien reescribe el PNG es quien
    /// dibuja, y lo hace sobre la misma ruta para que la ficha siga siendo esta.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::NotFound`] si la captura ya no está indexada.
    pub fn set_snippet(&self, id: i64, snippet: Option<&str>) -> Result<()> {
        let changed = self
            .connection
            .execute("UPDATE captures SET snippet = ?1 WHERE id = ?2", params![snippet, id])?;

        if changed == 0 { Err(LibraryError::NotFound { id }) } else { Ok(()) }
    }

    /// El fragmento de código de una imagen, si vino de uno (HU-39).
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::NotFound`] si la captura ya no está indexada.
    pub fn snippet_of(&self, id: i64) -> Result<Option<String>> {
        self.connection
            .query_row("SELECT snippet FROM captures WHERE id = ?1", params![id], |row| row.get(0))
            .optional()?
            .ok_or(LibraryError::NotFound { id })
    }

    /// El documento del editor de una captura, si tiene uno guardado (HU-15).
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::NotFound`] si la captura ya no está indexada.
    pub fn edits_of(&self, id: i64) -> Result<Option<String>> {
        self.connection
            .query_row("SELECT edits FROM captures WHERE id = ?1", params![id], |row| row.get(0))
            .optional()?
            .ok_or(LibraryError::NotFound { id })
    }

    /// Capturas que **no** llevan todavía el logo indicado (HU-32).
    ///
    /// Es la lista que hay que recorrer al aplicar la marca a lo que ya estaba
    /// guardado. Deja fuera las que ya la tienen, que es lo que evita estampar
    /// dos logos sobre la misma imagen sin poder deshacerlo.
    ///
    /// No filtra por si el archivo sigue en disco: eso se sabe al abrirlo, y
    /// una consulta que tocara el disco por cada fila tardaría lo suyo en una
    /// biblioteca grande.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Database`] si la consulta falla.
    pub fn without_watermark(&self, logo: &str) -> Result<Vec<Capture>> {
        let sql = format!(
            "SELECT {COLUMNS} FROM captures c
             WHERE c.watermark IS NULL OR c.watermark <> ?1
             ORDER BY c.captured_at DESC, c.id DESC"
        );

        let mut statement = self.connection.prepare(&sql)?;
        let rows = statement.query_map(params![logo], read_capture)?;

        let mut captures = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        self.attach_tags(&mut captures)?;
        Ok(captures)
    }

    // --- Espacios de trabajo (HU-31) ---

    /// Crea un espacio de trabajo vacío y devuelve su identificador.
    ///
    /// Nace vacío y **sin activar**: abrir un espacio y ponerse a trabajar en
    /// él son dos gestos, y el segundo es [`Library::set_active_workspace`].
    /// Que la interfaz los encadene es decisión suya; la biblioteca no se pone
    /// a trabajar en ningún sitio por su cuenta.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::BlankWorkspace`] o
    /// [`LibraryError::WorkspaceNameTooLong`] si el nombre no vale, y
    /// [`LibraryError::DuplicateWorkspace`] si ya hay uno así llamado.
    pub fn create_workspace(&self, name: &str) -> Result<i64> {
        let name = workspace::clean_name(name)?;

        // La fecha la pone la biblioteca y no quien llama: dos espacios creados
        // en el mismo segundo desde sitios distintos tendrían formatos
        // distintos, y la lista se ordenaría mal.
        let created_at = chrono::Local::now().to_rfc3339();

        let inserted = self.connection.execute(
            "INSERT OR IGNORE INTO workspaces (name, created_at) VALUES (?1, ?2)",
            params![name, created_at],
        )?;

        if inserted == 0 {
            return Err(LibraryError::DuplicateWorkspace { name });
        }

        Ok(self.connection.last_insert_rowid())
    }

    /// Cambia el nombre de un espacio de trabajo.
    ///
    /// # Errors
    ///
    /// Las mismas que [`Library::create_workspace`] para el nombre, y
    /// [`LibraryError::WorkspaceNotFound`] si el espacio ya no existe.
    pub fn rename_workspace(&self, id: i64, name: &str) -> Result<()> {
        let name = workspace::clean_name(name)?;
        self.ensure_workspace_exists(id)?;

        // Se mira el choque antes de escribir para poder decir de quién es el
        // nombre. Con la restricción de la tabla a secas saldría un error de
        // SQLite, que no distingue este caso de una avería.
        //
        // El propio espacio no cuenta como choque: renombrar «rimac» a «Rimac»
        // —solo cambiando mayúsculas— es legítimo, y `NOCASE` haría que
        // chocara consigo mismo.
        let ocupado: Option<i64> = self
            .connection
            .query_row(
                "SELECT id FROM workspaces WHERE name = ?1 AND id <> ?2",
                params![name, id],
                |row| row.get(0),
            )
            .optional()?;

        if ocupado.is_some() {
            return Err(LibraryError::DuplicateWorkspace { name });
        }

        self.connection
            .execute("UPDATE workspaces SET name = ?1 WHERE id = ?2", params![name, id])?;

        Ok(())
    }

    /// Borra un espacio de trabajo. **No borra sus capturas.**
    ///
    /// El `ON DELETE SET NULL` de la columna las deja en la biblioteca sin
    /// espacio, que es lo que pide la historia: cerrar un trabajo no es tirar
    /// sus capturas. Si era el activo, deja de haber espacio activo.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::WorkspaceNotFound`] si ya no existía.
    pub fn delete_workspace(&self, id: i64) -> Result<()> {
        let changed =
            self.connection.execute("DELETE FROM workspaces WHERE id = ?1", params![id])?;

        if changed == 0 { Err(LibraryError::WorkspaceNotFound { id }) } else { Ok(()) }
    }

    /// Todos los espacios, con cuántas capturas tiene cada uno y cuál está activo.
    ///
    /// Ordenados por nombre. Un `LEFT JOIN` y no un `JOIN`: con el segundo, un
    /// espacio recién creado no saldría en la lista hasta meterle algo, y el
    /// usuario no encontraría el que acaba de abrir.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Database`] si la consulta falla.
    pub fn workspaces(&self) -> Result<Vec<Workspace>> {
        let mut statement = self.connection.prepare(
            "SELECT w.id, w.name, w.created_at, w.active, COUNT(c.id) AS total
             FROM workspaces w
             LEFT JOIN captures c ON c.workspace_id = w.id
             GROUP BY w.id
             ORDER BY w.name COLLATE NOCASE",
        )?;

        let rows = statement.query_map([], |row| {
            let total: i64 = row.get(4)?;
            Ok(Workspace {
                id: row.get(0)?,
                name: row.get(1)?,
                created_at: row.get(2)?,
                active: row.get::<_, i64>(3)? != 0,
                total: u32::try_from(total).unwrap_or(u32::MAX),
            })
        })?;

        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Un espacio de trabajo por su identificador.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::WorkspaceNotFound`] si no existe.
    pub fn workspace(&self, id: i64) -> Result<Workspace> {
        self.workspaces()?
            .into_iter()
            .find(|each| each.id == id)
            .ok_or(LibraryError::WorkspaceNotFound { id })
    }

    /// Elige en qué espacio se trabaja, o en ninguno con `None`.
    ///
    /// Desde ese momento lo que entre en la biblioteca cae ahí (ver
    /// [`Library::record`]). Lo que ya estaba no se mueve: activar un espacio
    /// es decir dónde va lo siguiente, no reorganizar lo anterior.
    ///
    /// Las dos escrituras van en una transacción porque el índice único de la
    /// tabla no admite dos activos ni un instante: apagar el anterior y
    /// encender el nuevo tiene que verse como un solo cambio.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::WorkspaceNotFound`] si el espacio no existe.
    pub fn set_active_workspace(&self, id: Option<i64>) -> Result<()> {
        if let Some(id) = id {
            self.ensure_workspace_exists(id)?;
        }

        let transaction = self.connection.unchecked_transaction()?;
        transaction.execute("UPDATE workspaces SET active = 0 WHERE active = 1", [])?;
        if let Some(id) = id {
            transaction.execute("UPDATE workspaces SET active = 1 WHERE id = ?1", params![id])?;
        }
        transaction.commit()?;

        tracing::info!(?id, "espacio de trabajo activo");
        Ok(())
    }

    /// El espacio en el que se está trabajando, si hay uno.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Database`] si la consulta falla.
    pub fn active_workspace(&self) -> Result<Option<Workspace>> {
        Ok(self.workspaces()?.into_iter().find(|each| each.active))
    }

    /// Mueve capturas a un espacio, o las saca de todos con `None`.
    ///
    /// Devuelve cuántas cambiaron de sitio de verdad, que es lo que la
    /// interfaz necesita para decir «3 movidas» en vez de repetir el total
    /// marcado: las que ya estaban allí no cuentan.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::WorkspaceNotFound`] si el espacio no existe y
    /// [`LibraryError::NotFound`] si alguna captura no está indexada. En ese
    /// caso **no se mueve ninguna**: se comprueban todas antes de escribir, y
    /// así una lista con un identificador viejo no deja el trabajo a medias.
    pub fn move_to_workspace(&self, workspace: Option<i64>, captures: &[i64]) -> Result<usize> {
        if let Some(workspace) = workspace {
            self.ensure_workspace_exists(workspace)?;
        }
        for id in captures {
            self.ensure_exists(*id)?;
        }

        let mut moved = 0;
        for id in captures {
            // `IS NOT` y no `<>`: compara bien con NULL, que es «sin espacio».
            moved += self.connection.execute(
                "UPDATE captures SET workspace_id = ?1
                 WHERE id = ?2 AND workspace_id IS NOT ?1",
                params![workspace, id],
            )?;
        }

        Ok(moved)
    }

    /// Cuántas capturas no están en ningún espacio.
    ///
    /// Es el número de la última sección de la vista por espacios, que no sale
    /// de [`Library::workspaces`] porque ahí no hay fila que lo lleve.
    ///
    /// # Errors
    ///
    /// Devuelve [`LibraryError::Database`] si la consulta falla.
    pub fn count_without_workspace(&self) -> Result<u32> {
        let total: i64 = self.connection.query_row(
            "SELECT COUNT(*) FROM captures WHERE workspace_id IS NULL",
            [],
            |row| row.get(0),
        )?;
        Ok(u32::try_from(total).unwrap_or(u32::MAX))
    }

    /// Falla si el espacio de trabajo no existe.
    fn ensure_workspace_exists(&self, id: i64) -> Result<()> {
        let found: Option<i64> = self
            .connection
            .query_row("SELECT id FROM workspaces WHERE id = ?1", params![id], |row| row.get(0))
            .optional()?;

        found.map(|_| ()).ok_or(LibraryError::WorkspaceNotFound { id })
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
        watermark: row.get(10)?,
        edits: row.get(11)?,
        edited: row.get::<_, Option<String>>(12)?.map(PathBuf::from),
        snippet: row.get(13)?,
        workspace: row.get(14)?,
        edited_thumbnail: row.get::<_, Option<String>>(15)?.map(PathBuf::from),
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
