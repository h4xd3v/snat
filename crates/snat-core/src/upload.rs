//! Ajustes del servicio de subida para el enlace compartido (HU-28).
//!
//! # Por qué no viene ninguno configurado
//!
//! Esta es la única función de Snat que **saca las capturas del equipo del
//! usuario**. Elegir por él a qué servidor van sería tomar una decisión que no
//! es del programa: puede tener un S3 propio, una instancia self-hosted, o
//! ninguna gana de subir nada a ninguna parte.
//!
//! Así que no hay ningún servicio de fábrica y la función está apagada hasta que
//! alguien escriba una dirección. Ver [`UploadConfig::is_configured`].
//!
//! # Por qué es genérico y no una lista de servicios
//!
//! Casi todos los servicios de imágenes hablan el mismo idioma: un
//! `multipart/form-data` por POST y una respuesta JSON con el enlace dentro. Lo
//! que cambia entre uno y otro es el nombre del campo, la cabecera de
//! autenticación y dónde queda el enlace en la respuesta.
//!
//! Con esos tres datos configurables, apuntar Snat a un servicio nuevo es
//! rellenar un formulario en vez de esperar a que alguien escriba código. Es la
//! misma idea que el catálogo de destinos de HU-27: añadir uno no obliga a tocar
//! el resto.

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, Result};

/// Cómo hablar con el servicio de subida del usuario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct UploadConfig {
    /// Dirección a la que se manda la imagen.
    ///
    /// Vacía mientras el usuario no configure nada, que es como viene.
    pub endpoint: String,
    /// Nombre del campo del formulario que lleva el archivo.
    ///
    /// Cambia de un servicio a otro: `image`, `file`, `upload`…
    pub field: String,
    /// Cabeceras extra, para la autenticación.
    ///
    /// Se guardan tal cual porque son del usuario y sólo él sabe qué pide su
    /// servicio. **No se escriben en el registro**: ahí suele ir la clave.
    pub headers: Vec<Header>,
    /// Dónde está el enlace dentro de la respuesta.
    ///
    /// Una ruta de claves separadas por puntos, con índices para las listas:
    /// `data.link`, `files.0.url`. Vacía si el servicio devuelve el enlace a
    /// secas, sin JSON alrededor.
    pub link_path: String,
}

/// Una cabecera HTTP que el usuario añade a la petición.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Header {
    /// Nombre de la cabecera, por ejemplo `Authorization`.
    pub name: String,
    /// Su valor.
    pub value: String,
}

impl Default for UploadConfig {
    fn default() -> Self {
        Self {
            // Sin servicio: la función está apagada hasta que se configure uno.
            endpoint: String::new(),
            // `file` es lo más común; se puede cambiar.
            field: "file".to_owned(),
            headers: Vec::new(),
            link_path: String::new(),
        }
    }
}

impl UploadConfig {
    /// `true` si hay un servicio al que subir.
    ///
    /// Mientras sea `false`, la interfaz no ofrece subir nada: es lo que impide
    /// que una captura salga del equipo sin que nadie lo haya pedido.
    #[must_use]
    pub fn is_configured(&self) -> bool {
        !self.endpoint.trim().is_empty()
    }

    /// El servidor al que iría la captura, para poder decirlo antes de subirla.
    ///
    /// Devuelve `None` si la dirección no se entiende, en cuyo caso tampoco se
    /// debería subir nada.
    #[must_use]
    pub fn host(&self) -> Option<String> {
        let rest = self
            .endpoint
            .trim()
            .strip_prefix("https://")
            .or_else(|| self.endpoint.trim().strip_prefix("http://"))?;

        let host = rest.split(['/', '?', '#']).next()?.trim();
        (!host.is_empty()).then(|| host.to_owned())
    }

    /// Comprueba que los ajustes se pueden usar.
    ///
    /// # Errors
    ///
    /// Devuelve [`CoreError::InvalidValue`] indicando el campo problemático.
    pub fn validate(&self) -> Result<()> {
        if !self.is_configured() {
            return Ok(());
        }

        if self.host().is_none() {
            return Err(CoreError::invalid(
                "upload.endpoint",
                "tiene que empezar por http:// o https://",
            ));
        }

        if self.field.trim().is_empty() {
            return Err(CoreError::invalid(
                "upload.field",
                "hace falta el nombre del campo que lleva el archivo",
            ));
        }

        if let Some(bad) = self.headers.iter().find(|header| header.name.trim().is_empty()) {
            return Err(CoreError::invalid(
                "upload.headers",
                format!("hay una cabecera sin nombre, con valor «{}»", bad.value),
            ));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn de_fabrica_no_hay_a_donde_subir() {
        // Es lo que impide que una captura salga del equipo sin que nadie lo
        // haya pedido.
        assert!(!UploadConfig::default().is_configured());
    }

    #[test]
    fn una_direccion_en_blanco_no_cuenta() {
        let solo_espacios = UploadConfig { endpoint: "   ".to_owned(), ..Default::default() };

        assert!(!solo_espacios.is_configured());
    }

    #[test]
    fn el_servidor_se_saca_de_la_direccion() {
        // Se le enseña al usuario antes de subir, para que sepa a dónde va.
        let config = UploadConfig {
            endpoint: "https://api.ejemplo.com/v1/subir?clave=x".to_owned(),
            ..Default::default()
        };

        assert_eq!(config.host().as_deref(), Some("api.ejemplo.com"));
    }

    #[test]
    fn el_servidor_incluye_el_puerto() {
        // Distinguir localhost:8080 de localhost:9000 importa: son dos servicios
        // distintos.
        let config = UploadConfig {
            endpoint: "http://localhost:8080/subir".to_owned(),
            ..Default::default()
        };

        assert_eq!(config.host().as_deref(), Some("localhost:8080"));
    }

    #[test]
    fn una_direccion_sin_protocolo_no_se_acepta() {
        // Sin `https://` no se sabe si va cifrado, y no se va a adivinar.
        let config =
            UploadConfig { endpoint: "api.ejemplo.com/subir".to_owned(), ..Default::default() };

        assert!(config.host().is_none());
        assert!(config.validate().is_err());
    }

    #[test]
    fn sin_configurar_no_hay_nada_que_validar() {
        // El estado de fábrica es válido: es «apagado», no «mal puesto».
        assert!(UploadConfig::default().validate().is_ok());
    }

    #[test]
    fn hace_falta_saber_como_se_llama_el_campo() {
        let config = UploadConfig {
            endpoint: "https://api.ejemplo.com/subir".to_owned(),
            field: "  ".to_owned(),
            ..Default::default()
        };

        assert!(config.validate().is_err());
    }

    #[test]
    fn una_cabecera_sin_nombre_se_rechaza() {
        // Mandarla sin nombre no falla en el cliente: falla en el servidor, con
        // un error que no dice nada.
        let config = UploadConfig {
            endpoint: "https://api.ejemplo.com/subir".to_owned(),
            headers: vec![Header { name: String::new(), value: "abc123".to_owned() }],
            ..Default::default()
        };

        assert!(config.validate().is_err());
    }

    #[test]
    fn unos_ajustes_completos_valen() {
        let config = UploadConfig {
            endpoint: "https://api.ejemplo.com/subir".to_owned(),
            field: "image".to_owned(),
            headers: vec![Header {
                name: "Authorization".to_owned(),
                value: "Client-ID abc".to_owned(),
            }],
            link_path: "data.link".to_owned(),
        };

        assert!(config.validate().is_ok());
    }

    #[test]
    fn los_ajustes_sobreviven_al_json() {
        let config = UploadConfig {
            endpoint: "https://api.ejemplo.com/subir".to_owned(),
            field: "image".to_owned(),
            headers: vec![Header { name: "X-Clave".to_owned(), value: "abc".to_owned() }],
            link_path: "data.0.link".to_owned(),
        };

        let json = serde_json::to_string(&config).expect("serializar");
        let vuelta: UploadConfig = serde_json::from_str(&json).expect("deserializar");

        assert_eq!(vuelta, config);
    }
}
