//! Lo que la biblioteca guarda de cada captura (HU-25, HU-26).

use std::path::PathBuf;

use chrono::{DateTime, Local, Utc};
use serde::Serialize;

use crate::error::{LibraryError, Result};

/// Datos de una captura recién guardada, antes de tener identificador.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCapture {
    /// Archivo definitivo en disco.
    pub path: PathBuf,
    /// Miniatura para la galería, si se pudo generar.
    pub thumbnail: Option<PathBuf>,
    /// Instante en que se tomó.
    pub captured_at: DateTime<Local>,
    /// Etiqueta del origen: nombre del monitor, la aplicación, «Región»…
    pub source: String,
    /// Anchura en píxeles.
    pub width: u32,
    /// Altura en píxeles.
    pub height: u32,
    /// Tamaño del archivo en bytes.
    pub bytes: u64,
}

/// Una captura ya indexada, tal como la ve la galería.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capture {
    /// Identificador dentro de la biblioteca.
    pub id: i64,
    /// Archivo en disco. Puede haber desaparecido: ver [`Capture::exists`].
    pub path: PathBuf,
    /// Miniatura para la galería.
    pub thumbnail: Option<PathBuf>,
    /// Instante de la captura, en RFC 3339 con la zona local.
    pub captured_at: String,
    /// Etiqueta del origen.
    pub source: String,
    /// Anchura en píxeles.
    pub width: u32,
    /// Altura en píxeles.
    pub height: u32,
    /// Tamaño del archivo en bytes.
    pub bytes: u64,
    /// Marcada como favorita (HU-26).
    pub favorite: bool,
    /// Texto reconocido por OCR, si se ha extraído (HU-23).
    pub text: Option<String>,
    /// Logo que esta captura lleva **quemado dentro del archivo** (HU-32).
    ///
    /// Solo lo tienen las capturas a las que una versión anterior de Snat les
    /// estampó la marca reescribiendo el archivo. Eso ya no se hace —la marca
    /// es una capa— pero lo hecho no se puede deshacer, así que se recuerda:
    /// sirve para no pintarles una segunda marca encima y para poder decir por
    /// qué esas no se quedan limpias al apagarla.
    pub watermark: Option<String>,
    /// Documento del editor guardado para esta captura, en JSON (HU-15).
    ///
    /// `None` cuando nunca se ha editado, o cuando se volvió al original. Es lo
    /// que permite abrir el editor donde se dejó sin haber tocado el archivo:
    /// las anotaciones viven aquí y la imagen sigue siendo la que se capturó.
    pub edits: Option<String>,
    /// Imagen ya aplanada de la edición guardada (HU-34).
    ///
    /// Es lo que la galería copia cuando se pide «la versión editada»: el
    /// documento de [`Capture::edits`] solo lo sabe dibujar el editor. Va y
    /// viene con él: guardar la edición la escribe, volver al original la
    /// borra. `None` también en las ediciones guardadas por una versión de Snat
    /// anterior a esta columna, hasta que se vuelvan a guardar.
    pub edited: Option<PathBuf>,
    /// Miniatura de la versión editada, para la galería (HU-34).
    ///
    /// Va y viene con [`Capture::edited`]: es lo que permite mirar la galería
    /// «en su versión editada» sin decodificar sesenta imágenes a tamaño real.
    /// `None` también en las ediciones guardadas antes de que existiera, hasta
    /// que se rellene.
    pub edited_thumbnail: Option<PathBuf>,
    /// El fragmento de código del que salió esta imagen, en JSON (HU-39).
    ///
    /// Solo lo tienen las imágenes que Snat fabricó a partir de código: el
    /// código, el lenguaje, el tema y el marco. Es lo que permite volver a
    /// abrirla, cambiar una línea y regenerar el PNG; sin esto habría que
    /// teclear el fragmento otra vez, porque de los píxeles no se saca el texto.
    ///
    /// `None` en todo lo demás, que es la inmensa mayoría: una captura de
    /// pantalla no viene de ningún texto.
    pub snippet: Option<String>,
    /// Espacio de trabajo al que pertenece, si está en alguno (HU-31).
    ///
    /// Una captura está en un espacio o en ninguno: es dónde se archivó, no
    /// una lista de las que se apuntó. Lo pone la biblioteca al indexarla, con
    /// el espacio activo en ese momento, y se cambia moviéndola.
    pub workspace: Option<i64>,
    /// Etiquetas del usuario, en orden alfabético (HU-26).
    pub tags: Vec<String>,
}

impl Capture {
    /// `true` si el archivo sigue estando donde la biblioteca cree.
    ///
    /// La biblioteca no vigila el disco: el usuario puede mover o borrar sus
    /// capturas desde el Explorador, y la galería tiene que poder decirlo en vez
    /// de enseñar un hueco.
    #[must_use]
    pub fn exists(&self) -> bool {
        self.path.is_file()
    }
}

/// Convierte un instante al texto que se guarda en la base de datos.
///
/// Se normaliza a UTC a propósito: así el texto ordena igual que el tiempo, que
/// es lo que permite paginar por fecha sin convertir cada fila. En zonas con
/// horario de verano, guardar la hora local con su desplazamiento rompería ese
/// orden justo en el cambio de hora.
pub(crate) fn encode_instant(instant: DateTime<Local>) -> String {
    instant.with_timezone(&Utc).to_rfc3339()
}

/// Lee un instante guardado y lo devuelve en la zona local del usuario.
pub(crate) fn decode_instant(id: i64, raw: &str) -> Result<DateTime<Local>> {
    DateTime::parse_from_rfc3339(raw).map(|parsed| parsed.with_timezone(&Local)).map_err(|source| {
        LibraryError::Corrupt { id, reason: format!("fecha «{raw}» ilegible: {source}") }
    })
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone as _;

    use super::*;

    #[test]
    fn an_instant_survives_the_round_trip() {
        let original = Local.with_ymd_and_hms(2026, 8, 21, 14, 5, 9).unwrap();
        let decoded = decode_instant(1, &encode_instant(original)).unwrap();

        assert_eq!(decoded, original);
    }

    #[test]
    fn stored_instants_are_normalised_to_utc() {
        let instant = Local.with_ymd_and_hms(2026, 8, 21, 14, 5, 9).unwrap();
        let encoded = encode_instant(instant);

        assert!(encoded.ends_with("+00:00"), "esperaba UTC, guardé {encoded}");
    }

    #[test]
    fn stored_instants_sort_like_time() {
        // Es la propiedad de la que depende ordenar por fecha en SQL.
        let earlier = encode_instant(Local.with_ymd_and_hms(2026, 8, 21, 1, 0, 0).unwrap());
        let later = encode_instant(Local.with_ymd_and_hms(2026, 8, 21, 23, 0, 0).unwrap());

        assert!(earlier < later, "{earlier} debería ordenar antes que {later}");
    }

    #[test]
    fn an_unreadable_date_names_the_row() {
        let err = decode_instant(42, "ayer por la tarde").unwrap_err();
        assert!(matches!(err, LibraryError::Corrupt { id: 42, .. }));
    }

    #[test]
    fn a_capture_pointing_nowhere_reports_it() {
        let capture = Capture {
            id: 1,
            path: PathBuf::from(r"C:\no\existe.png"),
            thumbnail: None,
            captured_at: String::new(),
            source: "Región".to_owned(),
            width: 10,
            height: 10,
            bytes: 100,
            favorite: false,
            text: None,
            watermark: None,
            edits: None,
            edited: None,
            edited_thumbnail: None,
            snippet: None,
            workspace: None,
            tags: Vec::new(),
        };

        assert!(!capture.exists());
    }
}
