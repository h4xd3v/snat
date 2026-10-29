//! Servidor MCP de Snat: capturar y consultar desde un agente.
//!
//! # Qué es esto
//!
//! Un programa que no tiene ventana. Habla MCP por la entrada y la salida
//! estándar —una línea de JSON por mensaje— y ofrece cinco herramientas: listar
//! monitores, listar ventanas, capturar, buscar en la biblioteca y extraer
//! texto. Lo arranca el cliente que lo use; no hay servicio que dejar puesto ni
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

use std::io::{BufRead as _, BufWriter, Write as _};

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

    let identidad =
        Identidad { nombre: env!("CARGO_PKG_NAME"), version: env!("CARGO_PKG_VERSION") };
    let herramientas = Herramientas::nuevas();

    tracing::info!(version = identidad.version, "servidor MCP de Snat en marcha");

    let entrada = std::io::stdin().lock();
    let mut salida = BufWriter::new(std::io::stdout().lock());

    // Un mensaje por línea, y se contesta en orden. No hace falta concurrencia:
    // un agente espera la respuesta de una herramienta antes de pedir la
    // siguiente, y capturar la pantalla no es algo que convenga hacer dos veces
    // a la vez.
    for linea in entrada.lines() {
        let linea = match linea {
            Ok(texto) => texto,
            Err(err) => {
                tracing::error!(?err, "no se pudo leer la entrada; se cierra");
                break;
            }
        };

        if linea.trim().is_empty() {
            continue;
        }

        let Some(respuesta) = protocolo::atiende(&linea, &identidad, &herramientas) else {
            continue;
        };

        if let Err(err) = writeln!(salida, "{respuesta}").and_then(|()| salida.flush()) {
            // Si el cliente cerró la tubería, no hay a quién contestar.
            tracing::error!(?err, "no se pudo escribir la respuesta; se cierra");
            break;
        }
    }

    tracing::info!("servidor MCP de Snat cerrado");
}
