//! JSON-RPC 2.0 y el apretón de manos de MCP.
//!
//! # Por qué está escrito a mano
//!
//! Hay SDK oficial de Rust para MCP, y traerlo habría significado traer también
//! un runtime asíncrono entero para un bucle que lee una línea y escribe otra.
//! Lo que un servidor de solo herramientas tiene que hablar son cinco mensajes
//! —`initialize`, la notificación de que ya está, `tools/list`, `tools/call` y
//! `ping`—, y eso cabe en este archivo y se prueba sin levantar nada.
//!
//! El precio está dicho: si el protocolo crece, esto hay que actualizarlo a
//! mano. Por eso vive aparte de las herramientas y no sabe qué hace ninguna:
//! cambiar de protocolo —o pasarse al SDK el día que compense— es cambiar este
//! archivo y ninguno más.
//!
//! # Lo que no se puede escribir por la salida estándar
//!
//! **Nada que no sea protocolo.** El cliente lee `stdout` esperando JSON, así
//! que un `println!` de depuración rompe la sesión entera. Las trazas van a
//! `stderr`; ver [`crate::main`].

use serde_json::{Value, json};

/// Versiones del protocolo que este servidor entiende, de la más nueva abajo.
///
/// MCP las numera por fecha. Si el cliente pide una de estas, se le contesta
/// con la suya —es lo que dice la especificación—; si pide otra, se le contesta
/// con la más nueva que conocemos y él decide si sigue.
const VERSIONES: &[&str] = &["2024-11-05", "2025-03-26", "2025-06-18"];

/// Lo que el servidor sabe hacer, visto desde el protocolo.
///
/// La capa de protocolo no conoce ninguna herramienta: pide la lista y pasa las
/// llamadas. Así se puede probar con un catálogo de mentira, que es como están
/// escritas las pruebas de aquí abajo.
pub trait Catalogo {
    /// Las herramientas, ya en la forma que espera `tools/list`.
    fn lista(&self) -> Vec<Value>;

    /// Ejecuta una herramienta.
    ///
    /// El `Err` es para cuando **la herramienta** falla, no el protocolo: MCP
    /// quiere que eso vuelva como un resultado con `isError`, para que el
    /// modelo lo lea y pueda corregir. Un error de JSON-RPC es otra cosa —el
    /// mensaje no se entendió— y lo decide esta capa.
    fn llama(&self, nombre: &str, argumentos: &Value) -> Result<Vec<Value>, String>;
}

/// Nombre y versión con los que el servidor se presenta.
pub struct Identidad {
    pub nombre: &'static str,
    pub version: &'static str,
    /// Lo que el cliente le enseña al modelo antes de la primera llamada: el
    /// flujo entre herramientas y la advertencia de privacidad.
    pub instrucciones: &'static str,
}

/// Atiende una línea de entrada y devuelve la línea de respuesta, si la hay.
///
/// Devuelve `None` cuando no toca contestar: una notificación —un mensaje sin
/// `id`— no lleva respuesta, y contestarla es un error de protocolo.
pub fn atiende(linea: &str, identidad: &Identidad, catalogo: &dyn Catalogo) -> Option<String> {
    let mensaje: Value = match serde_json::from_str(linea) {
        Ok(valor) => valor,
        // Sin JSON no hay `id` que devolver, así que va nulo: es lo que dice
        // JSON-RPC para un error de análisis.
        Err(err) => return Some(error(Value::Null, -32700, &format!("JSON ilegible: {err}"))),
    };

    // Un mensaje es un objeto. Una lista sería un lote de JSON-RPC, que MCP no
    // usa y esto no atiende; un número o una cadena no son nada. Antes se
    // descartaban **sin contestar** y el cliente se quedaba esperando.
    if !mensaje.is_object() {
        return Some(error(
            Value::Null,
            -32600,
            "se esperaba un objeto JSON-RPC; los lotes no se admiten",
        ));
    }

    let metodo = mensaje.get("method").and_then(Value::as_str).unwrap_or("");
    let id = mensaje.get("id").cloned();

    // Una notificación no lleva `id`. `initialized` es la única que importa, y
    // lo que hay que hacer con ella es exactamente nada.
    let Some(id) = id else {
        tracing::debug!(metodo, "notificación");
        return None;
    };

    if metodo.is_empty() {
        return Some(error(id, -32600, "falta el método"));
    }

    let parametros = match mensaje.get("params") {
        None | Some(Value::Null) => json!({}),
        Some(valor) if valor.is_object() => valor.clone(),
        Some(_) => return Some(error(id, -32602, "«params» tiene que ser un objeto")),
    };

    match metodo {
        "initialize" => Some(exito(id, saludo(&parametros, identidad))),
        "ping" => Some(exito(id, json!({}))),
        "tools/list" => Some(exito(id, json!({ "tools": catalogo.lista() }))),
        "tools/call" => Some(llamada(id, &parametros, catalogo)),
        otro => Some(error(id, -32601, &format!("método desconocido: {otro}"))),
    }
}

/// La respuesta a `initialize`.
fn saludo(parametros: &Value, identidad: &Identidad) -> Value {
    let pedida = parametros.get("protocolVersion").and_then(Value::as_str).unwrap_or("");
    let version = if VERSIONES.contains(&pedida) {
        pedida
    } else {
        VERSIONES.last().copied().unwrap_or("2025-06-18")
    };

    json!({
        "protocolVersion": version,
        // Solo herramientas: este servidor no ofrece recursos ni prompts.
        "capabilities": { "tools": {} },
        "serverInfo": { "name": identidad.nombre, "version": identidad.version },
        "instructions": identidad.instrucciones,
    })
}

/// La respuesta a `tools/call`.
fn llamada(id: Value, parametros: &Value, catalogo: &dyn Catalogo) -> String {
    let Some(nombre) = parametros.get("name").and_then(Value::as_str) else {
        return error(id, -32602, "la llamada no dice qué herramienta");
    };
    // `arguments` es un objeto o no viene. Cualquier otra cosa es un error de
    // protocolo, no «ningún argumento»: tomarlo como `{}` hacía que `capturar`
    // con `"arguments": "cadena"` capturara la pantalla con los valores por
    // defecto, que es lo último que puede hacer una herramienta que la ve.
    let argumentos = match parametros.get("arguments") {
        None | Some(Value::Null) => json!({}),
        Some(valor) if valor.is_object() => valor.clone(),
        Some(_) => return error(id, -32602, "«arguments» tiene que ser un objeto"),
    };

    match catalogo.llama(nombre, &argumentos) {
        Ok(contenido) => exito(id, json!({ "content": contenido, "isError": false })),
        // Que una herramienta falle **no** es un fallo de protocolo: vuelve como
        // resultado para que el agente lo lea y lo intente de otra forma. Un
        // error de JSON-RPC haría que el cliente cortara la conversación.
        Err(motivo) => exito(
            id,
            json!({
                "content": [{ "type": "text", "text": motivo }],
                "isError": true,
            }),
        ),
    }
}

/// El error para una línea que no llegó a ser un mensaje: demasiado larga o
/// que no es texto. Sin `id`, porque no se pudo leer ninguno.
#[must_use]
pub fn rechazo(motivo: &str) -> String {
    error(Value::Null, -32600, motivo)
}

/// Una respuesta correcta, ya serializada.
fn exito(id: Value, resultado: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "result": resultado }).to_string()
}

/// Un error de JSON-RPC, ya serializado.
fn error(id: Value, codigo: i32, mensaje: &str) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": codigo, "message": mensaje },
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct CatalogoFalso;

    impl Catalogo for CatalogoFalso {
        fn lista(&self) -> Vec<Value> {
            vec![json!({ "name": "saluda", "description": "prueba", "inputSchema": {} })]
        }

        fn llama(&self, nombre: &str, argumentos: &Value) -> Result<Vec<Value>, String> {
            match nombre {
                "saluda" => Ok(vec![json!({ "type": "text", "text": argumentos.to_string() })]),
                "revienta" => Err("se rompió a propósito".to_owned()),
                otro => Err(format!("no existe {otro}")),
            }
        }
    }

    fn pide(linea: &str) -> Option<Value> {
        let identidad = Identidad {
            nombre: "prueba",
            version: "0.0.0",
            instrucciones: "cuidado con la pantalla",
        };
        atiende(linea, &identidad, &CatalogoFalso).map(|texto| {
            serde_json::from_str(&texto).expect("la respuesta tiene que ser JSON válido")
        })
    }

    #[test]
    fn el_saludo_devuelve_la_version_que_piden_si_la_conocemos() {
        let respuesta =
            pide(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#)
                .unwrap();

        assert_eq!(respuesta["result"]["protocolVersion"], "2024-11-05");
        assert!(respuesta["result"]["capabilities"]["tools"].is_object());
    }

    #[test]
    fn una_version_desconocida_recibe_la_mas_nueva_que_tenemos() {
        // No se puede contestar «vale» a un protocolo que no se habla, pero
        // tampoco cortar: se dice cuál se habla y que decida el cliente.
        let respuesta =
            pide(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"3000-01-01"}}"#)
                .unwrap();

        assert_eq!(respuesta["result"]["protocolVersion"], *VERSIONES.last().unwrap());
    }

    #[test]
    fn el_saludo_lleva_las_instrucciones() {
        let respuesta =
            pide(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#).unwrap();
        assert_eq!(respuesta["result"]["instructions"], "cuidado con la pantalla");
    }

    #[test]
    fn un_lote_o_un_valor_suelto_se_contesta_con_error_y_no_con_silencio() {
        // Antes el cliente se quedaba esperando una respuesta que no llegaba.
        for malo in [r#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#, "42", r#""hola""#, "null"] {
            let respuesta = pide(malo).unwrap_or_else(|| panic!("{malo} se quedó sin respuesta"));
            assert_eq!(respuesta["error"]["code"], -32600, "{malo}");
            assert!(respuesta["id"].is_null());
        }
    }

    #[test]
    fn unos_params_que_no_son_objeto_son_un_error_de_protocolo() {
        let respuesta =
            pide(r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":"saluda"}"#).unwrap();
        assert_eq!(respuesta["error"]["code"], -32602);
    }

    #[test]
    fn unos_arguments_que_no_son_objeto_no_llegan_a_la_herramienta() {
        // El hallazgo P0: `"arguments":"cadena"` se tomaba como `{}` y la
        // herramienta corría con sus valores por defecto.
        for malo in [r#""cadena""#, "7", "[1]", "true"] {
            let linea = format!(
                r#"{{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{{"name":"saluda","arguments":{malo}}}}}"#
            );
            let respuesta = pide(&linea).unwrap();
            assert_eq!(respuesta["error"]["code"], -32602, "{malo}");
            assert!(respuesta.get("result").is_none(), "{malo} llegó a la herramienta");
        }
    }

    #[test]
    fn unos_arguments_nulos_cuentan_como_ninguno() {
        let respuesta = pide(
            r#"{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"saluda","arguments":null}}"#,
        )
        .unwrap();
        assert_eq!(respuesta["result"]["content"][0]["text"], "{}");
    }

    #[test]
    fn una_notificacion_no_se_contesta() {
        // Contestar a un mensaje sin `id` es un error de protocolo, y el
        // cliente manda `notifications/initialized` siempre.
        assert!(pide(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
    }

    #[test]
    fn el_catalogo_sale_en_tools_list() {
        let respuesta = pide(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#).unwrap();
        let herramientas = respuesta["result"]["tools"].as_array().unwrap();

        assert_eq!(herramientas.len(), 1);
        assert_eq!(herramientas[0]["name"], "saluda");
    }

    #[test]
    fn una_llamada_devuelve_lo_que_dice_la_herramienta() {
        let respuesta = pide(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"saluda","arguments":{"a":1}}}"#,
        )
        .unwrap();

        assert_eq!(respuesta["result"]["isError"], false);
        assert_eq!(respuesta["result"]["content"][0]["text"], r#"{"a":1}"#);
    }

    #[test]
    fn una_llamada_sin_argumentos_recibe_un_objeto_vacio() {
        // Los clientes los omiten cuando la herramienta no pide nada.
        let respuesta =
            pide(r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"saluda"}}"#)
                .unwrap();

        assert_eq!(respuesta["result"]["content"][0]["text"], "{}");
    }

    #[test]
    fn una_herramienta_que_falla_vuelve_como_resultado_con_error() {
        // Y **no** como error de JSON-RPC: el agente tiene que poder leer el
        // motivo y probar otra cosa, no quedarse sin sesión.
        let respuesta =
            pide(r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"revienta"}}"#)
                .unwrap();

        assert!(respuesta.get("error").is_none(), "no debía ser un error de protocolo");
        assert_eq!(respuesta["result"]["isError"], true);
        assert_eq!(respuesta["result"]["content"][0]["text"], "se rompió a propósito");
    }

    #[test]
    fn una_llamada_sin_nombre_si_es_un_error_de_protocolo() {
        let respuesta =
            pide(r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{}}"#).unwrap();

        assert_eq!(respuesta["error"]["code"], -32602);
    }

    #[test]
    fn un_metodo_desconocido_se_dice_con_su_codigo() {
        let respuesta = pide(r#"{"jsonrpc":"2.0","id":7,"method":"resources/list"}"#).unwrap();
        assert_eq!(respuesta["error"]["code"], -32601);
    }

    #[test]
    fn una_linea_que_no_es_json_no_tumba_el_servidor() {
        let respuesta = pide("{ esto no es json").unwrap();

        assert_eq!(respuesta["error"]["code"], -32700);
        assert!(respuesta["id"].is_null(), "sin JSON no hay id que devolver");
    }

    #[test]
    fn ping_contesta_vacio() {
        let respuesta = pide(r#"{"jsonrpc":"2.0","id":8,"method":"ping"}"#).unwrap();
        assert_eq!(respuesta["result"], json!({}));
    }
}
