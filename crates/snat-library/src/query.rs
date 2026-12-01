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
    /// Solo capturas de este espacio de trabajo (HU-31).
    ///
    /// Se filtra por identificador y no por nombre, al revés que la etiqueta:
    /// un espacio se puede renombrar, y una vista guardada por nombre dejaría
    /// de encontrarlo. La etiqueta *es* su nombre, así que ahí no hay nada que
    /// desincronizar.
    pub workspace: Option<i64>,
    /// Solo las capturas que no están en ningún espacio (HU-31).
    ///
    /// Es lo que necesita la vista por espacios para su última sección: las
    /// que quedaron fuera de todos. Va aparte de `workspace` porque `None` ahí
    /// ya significa «no filtrar», y hacía falta una forma de pedir «las de
    /// ninguno». Si vienen las dos, manda esta: pedir «las de ninguno» y «las
    /// del 3» a la vez no tiene respuesta, y antes vacío que inventarse una.
    pub without_workspace: bool,
    /// Solo favoritas.
    pub favorites_only: bool,
    /// Solo capturas tomadas **desde** este instante, incluido (HU-25).
    ///
    /// En RFC 3339, con la zona que sea: se normaliza antes de comparar. Un
    /// valor ilegible se ignora en vez de fallar, porque viene de un campo de
    /// fecha de la interfaz y un filtro roto no debe dejar la galería en blanco.
    pub from: Option<String>,
    /// Solo capturas tomadas **antes** de este instante, excluido (HU-25).
    ///
    /// Excluido para que «hasta el día 21» se pueda pedir como «antes del 22 a
    /// las 0:00» sin tener que calcular el último instante del 21.
    pub to: Option<String>,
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
            workspace: None,
            without_workspace: false,
            favorites_only: false,
            from: None,
            to: None,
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

    /// Consulta filtrada por espacio de trabajo (HU-31).
    #[must_use]
    pub fn in_workspace(workspace: i64) -> Self {
        Self { workspace: Some(workspace), ..Self::default() }
    }

    /// Solo las capturas que no están en ningún espacio (HU-31).
    #[must_use]
    pub fn without_workspace() -> Self {
        Self { without_workspace: true, ..Self::default() }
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

    /// El límite inferior del rango de fechas, en el formato en que se guarda.
    #[must_use]
    pub fn from_bound(&self) -> Option<String> {
        self.from.as_deref().and_then(stored_instant)
    }

    /// El límite superior del rango de fechas, en el formato en que se guarda.
    #[must_use]
    pub fn to_bound(&self) -> Option<String> {
        self.to.as_deref().and_then(stored_instant)
    }

    /// Límite efectivo, acotado para que una consulta no se traiga la biblioteca entera.
    #[must_use]
    pub fn effective_limit(&self) -> u32 {
        const MAX: u32 = 500;
        if self.limit == 0 { DEFAULT_LIMIT } else { self.limit.min(MAX) }
    }
}

/// Un instante de la consulta, reescrito **exactamente** como se guarda.
///
/// Las fechas se comparan como texto en SQL, y eso solo vale si las dos partes
/// tienen la misma forma: UTC y RFC 3339, que es lo que escribe
/// [`crate::entry::encode_instant`]. Un «2026-11-21T00:00:00-05:00» que llegara
/// tal cual se compararía letra a letra con un «2026-11-21T05:00:00+00:00» y
/// daría un resultado que no es ni verdadero ni falso, sino casual.
///
/// Un texto que no es una fecha devuelve `None`, y el filtro no se aplica.
fn stored_instant(raw: &str) -> Option<String> {
    let parsed = chrono::DateTime::parse_from_rfc3339(raw.trim()).ok()?;
    Some(parsed.with_timezone(&chrono::Utc).to_rfc3339())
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
    fn un_limite_de_fecha_se_normaliza_a_utc() {
        // Es lo que hace que la comparación como texto sea correcta.
        let query = Query { from: Some("2026-11-21T00:00:00-05:00".into()), ..Query::all() };
        assert_eq!(query.from_bound().as_deref(), Some("2026-11-21T05:00:00+00:00"));
    }

    #[test]
    fn un_limite_de_fecha_ilegible_no_filtra() {
        let query = Query { to: Some("ayer".into()), ..Query::all() };
        assert_eq!(query.to_bound(), None);
    }

    #[test]
    fn la_consulta_de_todo_no_tiene_fechas() {
        let query = Query::all();
        assert!(query.from_bound().is_none() && query.to_bound().is_none());
    }

    #[test]
    fn las_fechas_llegan_desde_el_frontend() {
        let query: Query =
            serde_json::from_str(r#"{"from":"2026-11-01T00:00:00Z","to":"2026-11-22T00:00:00Z"}"#)
                .unwrap();
        assert_eq!(query.from_bound().as_deref(), Some("2026-11-01T00:00:00+00:00"));
        assert_eq!(query.to_bound().as_deref(), Some("2026-11-22T00:00:00+00:00"));
    }

    #[test]
    fn la_consulta_de_todo_no_filtra_por_workspace() {
        let query = Query::all();
        assert_eq!(query.workspace, None);
        assert!(!query.without_workspace);
    }

    #[test]
    fn una_consulta_puede_pedir_un_workspace() {
        assert_eq!(Query::in_workspace(7).workspace, Some(7));
    }

    #[test]
    fn una_consulta_puede_pedir_las_que_no_tienen_workspace() {
        assert!(Query::without_workspace().without_workspace);
    }

    #[test]
    fn el_workspace_llega_desde_el_frontend() {
        // La galería manda `workspace` en camelCase junto al resto del filtro;
        // sin esto la vista del espacio pediría el espacio y recibiría la
        // biblioteca entera, que es justo lo que la historia quiere evitar.
        let query: Query =
            serde_json::from_str(r#"{"workspace":3,"favoritesOnly":false}"#).unwrap();

        assert_eq!(query.workspace, Some(3));
    }

    #[test]
    fn las_sin_workspace_llegan_desde_el_frontend() {
        let query: Query = serde_json::from_str(r#"{"withoutWorkspace":true}"#).unwrap();

        assert!(query.without_workspace);
    }

    #[test]
    fn el_workspace_se_puede_combinar_con_los_demas_filtros() {
        // Buscar dentro de un espacio es lo normal: el espacio acota y el texto
        // busca dentro de lo acotado.
        let query: Query = serde_json::from_str(r#"{"workspace":3,"text":"error"}"#).unwrap();

        assert_eq!(query.workspace, Some(3));
        assert_eq!(query.search_term(), Some("error"));
    }
}
