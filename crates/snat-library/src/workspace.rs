//! Espacios de trabajo (HU-31).
//!
//! Un espacio de trabajo es **dónde se está trabajando**: mientras uno está
//! activo, todo lo que entra en la biblioteca cae en él, y la galería enseña
//! solo lo suyo. Sustituye a los álbumes de proyecto, que agrupaban a mano y
//! después; el porqué del cambio está en el paso v8 de [`crate::schema`].
//!
//! La diferencia con una etiqueta sigue siendo la de siempre: la etiqueta
//! existe mientras se use, el espacio existe porque el usuario lo abrió.

use serde::Serialize;

use crate::error::{LibraryError, Result};

/// Un espacio de trabajo, tal como lo ve la galería.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    /// Identificador dentro de la biblioteca.
    pub id: i64,
    /// Nombre que le puso el usuario.
    pub name: String,
    /// Cuándo se creó, en RFC 3339 con la zona local.
    pub created_at: String,
    /// Cuántas capturas contiene ahora mismo.
    pub total: u32,
    /// `true` si es en el que se está trabajando.
    ///
    /// Como mucho uno lo es. Va en la propia fila y no en la configuración
    /// porque es un dato de **esta** biblioteca: un identificador guardado
    /// fuera seguiría apuntando a algo aunque el índice se reiniciara.
    pub active: bool,
}

/// Longitud máxima del nombre de un espacio, en caracteres.
///
/// No es un límite de la base de datos, que aceptaría un texto enorme: es que
/// un nombre de doscientos caracteres rompe la lista de la galería y no
/// describe ningún trabajo. Se cuentan **caracteres y no bytes** para que un
/// nombre con acentos o emoji quepa lo mismo que uno sin ellos.
pub const MAX_WORKSPACE_NAME: usize = 60;

/// Deja el nombre listo para guardarlo, o dice por qué no vale.
///
/// Se aplica igual al crear y al renombrar: si solo se validara al crear, un
/// renombrado podría dejar en la base de datos un nombre que la creación habría
/// rechazado.
///
/// # Errors
///
/// Devuelve [`LibraryError::BlankWorkspace`] si no queda nada tras recortar los
/// espacios, y [`LibraryError::WorkspaceNameTooLong`] si pasa de
/// [`MAX_WORKSPACE_NAME`].
pub fn clean_name(name: &str) -> Result<String> {
    let trimmed = name.trim();

    if trimmed.is_empty() {
        return Err(LibraryError::BlankWorkspace);
    }

    let length = trimmed.chars().count();
    if length > MAX_WORKSPACE_NAME {
        return Err(LibraryError::WorkspaceNameTooLong { length, max: MAX_WORKSPACE_NAME });
    }

    Ok(trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_nombre_corriente_se_acepta_tal_cual() {
        assert_eq!(clean_name("Proyecto Rimac").unwrap(), "Proyecto Rimac");
    }

    #[test]
    fn los_espacios_de_los_lados_se_recortan() {
        // Quien escribe en un campo de texto deja espacios sin querer, y sin
        // esto «Rimac» y «Rimac » serían dos espacios distintos.
        assert_eq!(clean_name("  Rimac  ").unwrap(), "Rimac");
    }

    #[test]
    fn un_nombre_en_blanco_se_rechaza() {
        assert!(matches!(clean_name("   "), Err(LibraryError::BlankWorkspace)));
    }

    #[test]
    fn un_nombre_vacio_se_rechaza() {
        assert!(matches!(clean_name(""), Err(LibraryError::BlankWorkspace)));
    }

    #[test]
    fn un_nombre_del_largo_maximo_cabe() {
        let justo = "a".repeat(MAX_WORKSPACE_NAME);
        assert_eq!(clean_name(&justo).unwrap(), justo);
    }

    #[test]
    fn un_nombre_demasiado_largo_se_rechaza_diciendo_cuanto() {
        // El mensaje lleva los dos números porque «demasiado largo» sin decir
        // cuánto obliga a probar a ojo hasta acertar.
        let error = clean_name(&"a".repeat(MAX_WORKSPACE_NAME + 1)).unwrap_err();

        assert!(matches!(
            error,
            LibraryError::WorkspaceNameTooLong { length, max }
                if length == MAX_WORKSPACE_NAME + 1 && max == MAX_WORKSPACE_NAME
        ));
    }

    #[test]
    fn el_largo_se_mide_en_caracteres_y_no_en_bytes() {
        // «á» ocupa dos bytes en UTF-8. Contando bytes, un nombre de sesenta
        // acentos se rechazaría y uno de sesenta letras sin acento pasaría: el
        // usuario vería un límite que cambia según cómo escriba.
        let con_acentos = "á".repeat(MAX_WORKSPACE_NAME);
        assert!(
            con_acentos.len() > MAX_WORKSPACE_NAME,
            "la prueba no valdría si no ocupara más bytes"
        );

        assert_eq!(clean_name(&con_acentos).unwrap(), con_acentos);
    }

    #[test]
    fn los_espacios_se_recortan_antes_de_medir() {
        // Si se midiera antes de recortar, un nombre que cabe se rechazaría por
        // los espacios que se van a tirar de todas formas.
        let justo_con_espacios = format!("  {}  ", "a".repeat(MAX_WORKSPACE_NAME));
        assert!(clean_name(&justo_con_espacios).is_ok());
    }
}
