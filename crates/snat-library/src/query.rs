//! Filtros de la galería (HU-25, HU-26).
//!
//! Una consulta se traduce a SQL con parámetros enlazados, nunca interpolando
//! el texto del usuario: lo que se escribe en el buscador es un dato, no parte
//! de la sentencia.

use serde::Deserialize;

/// Número de capturas que devuelve una página si no se pide otra cosa.
pub const DEFAULT_LIMIT: u32 = 60;

/// Qué capturas quiere ver la galería.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Query {
    /// Texto libre. Busca en la ruta, el origen y el texto reconocido (HU-23).
    pub text: Option<String>,
    /// Solo capturas con esta etiqueta.
    pub tag: Option<String>,
    /// Solo capturas de este álbum (HU-31).
    ///
    /// Se filtra por identificador y no por nombre, al revés que la etiqueta:
    /// un álbum se puede renombrar, y una vista guardada por nombre dejaría de
    /// encontrarlo. La etiqueta *es* su nombre, así que ahí no hay nada que
    /// desincronizar.
    pub album: Option<i64>,
    /// Solo favoritas.
    pub favorites_only: bool,
    /// Cuántas devolver.
    pub limit: u32,
    /// Cuántas saltar, para paginar.
    pub offset: u32,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            text: None,
            tag: None,
            album: None,
            favorites_only: false,
            limit: DEFAULT_LIMIT,
            offset: 0,
        }
    }
}

impl Query {
    /** Consulta de todo, con el límite por defecto. */
    #[must_use]
    pub fn all() -> Self {
        Self::default()
    }

    /// Consulta filtrada por texto libre.
    #[must_use]
    pub fn matching(text: impl Into<String>) -> Self {
        Self { text: Some(text.into()), ..Self::default() }
    }

    /// Consulta filtrada por etiqueta.
    #[must_use]
    pub fn tagged(tag: impl Into<String>) -> Self {
        Self { tag: Some(tag.into()), ..Self::default() }
    }

    /// Consulta filtrada por álbum (HU-31).
    #[must_use]
    pub fn in_album(album: i64) -> Self {
        Self { album: Some(album), ..Self::default() }
    }

    /// Solo las favoritas.
    #[must_use]
    pub fn favorites() -> Self {
        Self { favorites_only: true, ..Self::default() }
    }

    /// Texto de búsqueda ya utilizable, o `None` si está en blanco.
    ///
    /// Un buscador vacío o con solo espacios no debe filtrar nada; sin esto,
    /// borrar lo escrito dejaría la galería buscando la cadena vacía.
    #[must_use]
    pub fn search_term(&self) -> Option<&str> {
        self.text.as_deref().map(str::trim).filter(|term| !term.is_empty())
    }

    /// Etiqueta ya utilizable, o `None` si está en blanco.
    #[must_use]
    pub fn tag_name(&self) -> Option<&str> {
        self.tag.as_deref().map(str::trim).filter(|name| !name.is_empty())
    }

    /// Límite efectivo, acotado para que una consulta no se traiga la biblioteca entera.
    #[must_use]
    pub fn effective_limit(&self) -> u32 {
        const MAX: u32 = 500;
        if self.limit == 0 { DEFAULT_LIMIT } else { self.limit.min(MAX) }
    }
}

/// Envuelve un término en comodines para el `LIKE` de SQL.
///
/// Los comodines que escriba el usuario se escapan: quien busca «100 %» quiere
/// esa cadena, no «100 seguido de cualquier cosa».
#[must_use]
pub fn like_pattern(term: &str) -> String {
    let escaped = term.replace('\\', r"\\").replace('%', r"\%").replace('_', r"\_");
    format!("%{escaped}%")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_query_asks_for_everything() {
        let query = Query::all();
        assert!(query.search_term().is_none() && query.tag_name().is_none());
        assert!(!query.favorites_only);
    }

    #[test]
    fn a_blank_search_filters_nothing() {
        assert_eq!(Query::matching("   ").search_term(), None);
    }

    #[test]
    fn a_search_term_is_trimmed() {
        assert_eq!(Query::matching("  factura  ").search_term(), Some("factura"));
    }

    #[test]
    fn a_blank_tag_filters_nothing() {
        assert_eq!(Query::tagged(" ").tag_name(), None);
    }

    #[test]
    fn a_zero_limit_falls_back_to_the_default() {
        let query = Query { limit: 0, ..Query::all() };
        assert_eq!(query.effective_limit(), DEFAULT_LIMIT);
    }

    #[test]
    fn an_absurd_limit_is_capped() {
        let query = Query { limit: 100_000, ..Query::all() };
        assert_eq!(query.effective_limit(), 500);
    }

    #[test]
    fn a_reasonable_limit_is_respected() {
        let query = Query { limit: 24, ..Query::all() };
        assert_eq!(query.effective_limit(), 24);
    }

    #[test]
    fn a_pattern_matches_anywhere_in_the_text() {
        assert_eq!(like_pattern("factura"), "%factura%");
    }

    #[test]
    fn wildcards_typed_by_the_user_are_escaped() {
        // Quien busca «100 %» quiere esa cadena, no un comodín.
        assert_eq!(like_pattern("100 %"), r"%100 \%%");
    }

    #[test]
    fn underscores_are_escaped_too() {
        assert_eq!(like_pattern("a_b"), r"%a\_b%");
    }

    #[test]
    fn backslashes_are_escaped_before_the_wildcards() {
        // Si no se escapara primero, la barra del escape se volvería a escapar.
        assert_eq!(like_pattern(r"C:\x"), r"%C:\\x%");
    }

    #[test]
    fn a_query_deserialises_from_the_frontend() {
        let query: Query =
            serde_json::from_str(r#"{"text":"factura","favoritesOnly":true}"#).unwrap();

        assert_eq!(query.search_term(), Some("factura"));
        assert!(query.favorites_only);
        assert_eq!(query.limit, DEFAULT_LIMIT, "los campos ausentes toman su valor por defecto");
    }

    #[test]
    fn la_consulta_de_todo_no_filtra_por_album() {
        assert_eq!(Query::all().album, None);
    }

    #[test]
    fn una_consulta_puede_pedir_un_album() {
        assert_eq!(Query::in_album(7).album, Some(7));
    }

    #[test]
    fn el_album_llega_desde_el_frontend() {
        // La galería manda `album` en camelCase junto al resto del filtro; sin
        // esto el panel de proyecto pediría el álbum y recibiría la biblioteca
        // entera, que es justo lo que la historia quiere evitar.
        let query: Query = serde_json::from_str(r#"{"album":3,"favoritesOnly":false}"#).unwrap();

        assert_eq!(query.album, Some(3));
    }

    #[test]
    fn el_album_se_puede_combinar_con_los_demas_filtros() {
        // Buscar dentro de un proyecto es lo normal: el álbum acota y el texto
        // busca dentro de lo acotado.
        let query: Query = serde_json::from_str(r#"{"album":3,"text":"error"}"#).unwrap();

        assert_eq!(query.album, Some(3));
        assert_eq!(query.search_term(), Some("error"));
    }
}
