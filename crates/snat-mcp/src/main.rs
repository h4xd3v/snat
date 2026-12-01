//! Servidor MCP de Snat: capturar y consultar desde un agente.
//!
//! # Qué es esto
//!
//! Un programa que no tiene ventana. Habla MCP por la entrada y la salida
//! estándar —una línea de JSON por mensaje— y ofrece nueve herramientas: listar
//! monitores, listar ventanas, capturar, listar los espacios de trabajo, buscar
//! en la biblioteca, extraer texto, leer el código de una imagen y generar una
//! imagen de código. Lo arranca el cliente que lo use; no hay servicio que dejar puesto ni
//! puerto que abrir.
//!
//! Funciona **con Snat cerrado**: enlaza los mismos crates que la aplicación,
//! que no dependen de Tauri. Y funciona con Snat abierto, porque la biblioteca
//! se abre en solo lectura y SQLite deja leer mientras la ventana escribe.
//!
//! # Lo que conviene tener claro antes de enchufarlo
//!
//! Esto le da a un agente la capacidad de **ver la pantalla**: lo que haya
//! delante en ese momento —un correo, una contraseña a medio escribir, el
//! historial de otra conversación— acaba en el modelo que lo pidió. No hay
//! forma de que la herramienta distinga lo que es sensible de lo que no, así
//! que la decisión de enchufarlo es del usuario y cada captura queda anotada en
//! el registro, que sale por `stderr` y el cliente enseña.
//!
//! # Cómo se conecta
//!
//! En el archivo de configuración del cliente MCP, como servidor de tipo stdio:
//!
//! ```json
//! {
//!   "mcpServers": {
//!     "snat": { "command": "C:\\ruta\\a\\snat-mcp.exe" }
//!   }
//! }
//! ```
//!
//! # Una regla que no se puede romper
//!
//! Por `stdout` solo sale protocolo. Un `println!` de depuración rompe la
//! sesión entera, porque el cliente está leyendo JSON de ahí. Las trazas van a
//! `stderr`, y así está configurado más abajo.

mod base64;
mod herramientas;
mod protocolo;

use std::io::{BufRead, BufWriter, Write as _};

use crate::herramientas::Herramientas;
use crate::protocolo::Identidad;

fn main() {
    // A `stderr` **siempre**: ver la nota de arriba. `SNAT_LOG=debug` sube el
    // detalle; por defecto solo se anota lo que el usuario querría saber, que
    // es cuándo alguien le ha mirado la pantalla.
    let filtro = std::env::var("SNAT_LOG").unwrap_or_else(|_| "info".to_owned());
    tracing_subscriber::fmt()
        .with_env_filter(filtro)
        .with_writer(std::io::stderr)
        .with_target(false)
        .init();

    // Antes de capturar nada: sin esto Windows le enseña a este proceso una
    // pantalla virtual reducida, y sus capturas saldrían más pequeñas que las
    // de la aplicación sobre el mismo monitor. Ver `snat_capture::dpi`.
    let _ = snat_capture::dpi::make_process_aware();

    let identidad = Identidad {
        nombre: env!("CARGO_PKG_NAME"),
        version: env!("CARGO_PKG_VERSION"),
        instrucciones: herramientas::INSTRUCCIONES,
    };
    let herramientas = Herramientas::nuevas();

    tracing::info!(version = identidad.version, "servidor MCP de Snat en marcha");

    let mut entrada = std::io::stdin().lock();
    let mut salida = BufWriter::new(std::io::stdout().lock());

    // Un mensaje por línea, y se contesta en orden. No hace falta concurrencia:
    // un agente espera la respuesta de una herramienta antes de pedir la
    // siguiente, y capturar la pantalla no es algo que convenga hacer dos veces
    // a la vez.
    loop {
        let respuesta = match lee_linea(&mut entrada) {
            Ok(None) => break,
            Ok(Some(Linea::Texto(texto))) => {
                if texto.trim().is_empty() {
                    continue;
                }
                let Some(respuesta) = protocolo::atiende(&texto, &identidad, &herramientas) else {
                    continue;
                };
                respuesta
            }
            Ok(Some(Linea::Ilegible(motivo))) => protocolo::rechazo(&motivo),
            Err(err) => {
                tracing::error!(?err, "no se pudo leer la entrada; se cierra");
                break;
            }
        };

        if let Err(err) = writeln!(salida, "{respuesta}").and_then(|()| salida.flush()) {
            // Si el cliente cerró la tubería, no hay a quién contestar.
            tracing::error!(?err, "no se pudo escribir la respuesta; se cierra");
            break;
        }
    }

    tracing::info!("servidor MCP de Snat cerrado");
}

/// Lo más que se lee de una línea: 16 MiB.
///
/// Un mensaje MCP real cabe de sobra, y sin tope una línea sin fin se comería
/// la memoria del proceso antes de poder decir nada.
const LINEA_MAXIMA: usize = 16 * 1024 * 1024;

/// Una línea leída de la entrada, o por qué no se pudo usar.
enum Linea {
    Texto(String),
    /// Se leyó, pero no sirve: demasiado larga o con bytes que no son UTF-8.
    /// Se contesta con un error en vez de cerrar, que es lo que pasaba antes.
    Ilegible(String),
}

/// Lee una línea en bytes, sin dar por sentado que sea UTF-8 ni que acabe.
///
/// `BufRead::lines` devolvía un error de E/S con un UTF-8 inválido, y el
/// bucle lo trataba como «se acabó la entrada»: una línea mala cerraba el
/// servidor con el cliente aún conectado. Aquí se lee crudo, se descarta lo
/// que sobre del tope, y la decisión de qué contestar la toma quien llama.
fn lee_linea(entrada: &mut impl BufRead) -> std::io::Result<Option<Linea>> {
    let mut bytes = Vec::new();
    let mut excedida = false;

    loop {
        let disponible = entrada.fill_buf()?;
        if disponible.is_empty() {
            // Fin de la entrada: lo que haya acumulado es la última línea.
            if bytes.is_empty() && !excedida {
                return Ok(None);
            }
            break;
        }

        let (trozo, con_salto) = match disponible.iter().position(|&b| b == b'\n') {
            Some(pos) => (&disponible[..pos], true),
            None => (disponible, false),
        };
        if bytes.len() + trozo.len() > LINEA_MAXIMA {
            excedida = true;
        } else {
            bytes.extend_from_slice(trozo);
        }
        let consumidos = trozo.len() + usize::from(con_salto);
        entrada.consume(consumidos);
        if con_salto {
            break;
        }
    }

    if excedida {
        return Ok(Some(Linea::Ilegible(format!(
            "la línea pasa de {} bytes y se ha descartado",
            LINEA_MAXIMA
        ))));
    }
    if bytes.last() == Some(&b'\r') {
        bytes.pop();
    }
    Ok(Some(match String::from_utf8(bytes) {
        Ok(texto) => Linea::Texto(texto),
        Err(_) => Linea::Ilegible("la línea no es UTF-8 válido".to_owned()),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lineas(entrada: &[u8]) -> Vec<Option<String>> {
        let mut lector = std::io::Cursor::new(entrada.to_vec());
        let mut salida = Vec::new();
        while let Some(linea) = lee_linea(&mut lector).unwrap() {
            salida.push(match linea {
                Linea::Texto(t) => Some(t),
                Linea::Ilegible(_) => None,
            });
        }
        salida
    }

    #[test]
    fn las_lineas_normales_salen_enteras_y_sin_el_salto() {
        assert_eq!(
            lineas(b"uno\ndos\r\ntres"),
            vec![Some("uno".to_owned()), Some("dos".to_owned()), Some("tres".to_owned())]
        );
    }

    #[test]
    fn un_utf8_invalido_no_corta_las_lineas_siguientes() {
        // Antes cerraba el servidor. Ahora esa línea sale como ilegible y la
        // siguiente se lee con normalidad.
        let salida = lineas(b"{\"a\":1}\n\xff\xfe\n{\"b\":2}\n");
        assert_eq!(salida, vec![Some("{\"a\":1}".to_owned()), None, Some("{\"b\":2}".to_owned())]);
    }

    #[test]
    fn una_linea_vacia_al_final_no_cuenta() {
        assert_eq!(lineas(b"uno\n"), vec![Some("uno".to_owned())]);
        assert!(lineas(b"").is_empty());
    }
}
