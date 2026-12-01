//! Puente TCP entre el servidor MCP y el lienzo del WebView (HU-39).
//!
//! # Por qué existe
//!
//! El servidor MCP (`crates/snat-mcp`) es otro proceso y no tiene con qué
//! dibujar una imagen de código: el dibujo vive en el lienzo de la pantalla
//! «Código» (ver [`crate::codigo`] para por qué no hay un segundo motor en
//! Rust). Este puente le presta ese lienzo: recibe el fragmento por TCP, se lo
//! pasa al WebView, espera el PNG y lo guarda por el mismo camino que la
//! interfaz.
//!
//! # Protocolo
//!
//! Una petición por conexión, una línea de JSON en cada sentido:
//!
//! - entra `{"fragmento": {...}}` para una imagen de código, o `{"http": {...}}`
//!   para una petición HTTP con su respuesta en una sola imagen
//! - sale `{"ok": true, "id": 42, "ruta": "...", "ancho": 800, "alto": 600, "bytes": 12345}`
//!   o `{"ok": false, "error": "..."}`
//!
//! El puerto lo elige el sistema y queda anotado, junto al PID, en
//! `%APPDATA%\snat\puente.json`, que es donde lo busca el servidor MCP.
//!
//! # Una petición cada vez
//!
//! El servidor atiende las conexiones en serie y solo hay un hueco de entrega
//! ([`PuenteSlot`]): el lienzo oculto es uno, y dos fragmentos a la vez se
//! pisarían. Quien llega mientras hay otra en curso espera en la cola del
//! sistema.
//!
//! # Solo escucha en local
//!
//! Se enlaza a `127.0.0.1`, nunca a todas las interfaces: lo que entra por aquí
//! acaba escribiendo archivos en la carpeta de capturas del usuario.

use std::io::{BufRead, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter as _, Manager as _};

use crate::state::AppState;

/// Evento con el que se pide al WebView que renderice. Carga el `Fragmento`, o
/// la `VistaHttp`: la interfaz las distingue por sus campos.
pub const EVENTO_RENDERIZAR: &str = "snat://renderizar-codigo";

/// Lo que se espera al WebView antes de dar el renderizado por perdido.
const ESPERA_RENDER: Duration = Duration::from_secs(30);

/// Lo que se espera a que el cliente mande su línea, o a que lea la respuesta.
///
/// Sin este límite, una conexión que se abre y no dice nada dejaría el puente
/// parado para todas las demás.
const ESPERA_RED: Duration = Duration::from_secs(10);

/// Tope de la petición. Un fragmento de código es texto; algo mayor no lo es.
const MAX_PETICION: u64 = 4 * 1024 * 1024;

/// Lo que devuelve el WebView: el PNG, o por qué no pudo dibujarlo.
type Entrega = Result<Vec<u8>, String>;

/// Hueco por el que el WebView devuelve el PNG al hilo que atiende el TCP.
///
/// Está vacío salvo mientras hay un renderizado en curso.
#[derive(Default)]
pub struct PuenteSlot {
    emisor: Mutex<Option<mpsc::SyncSender<Entrega>>>,
}

impl PuenteSlot {
    /// Entrega el resultado del renderizado a quien lo esté esperando.
    ///
    /// Si no espera nadie —la petición caducó, o el WebView contestó dos
    /// veces— el resultado se descarta: no hay a quién dárselo.
    pub fn entrega(&self, resultado: Entrega) {
        let emisor = self.emisor.lock().unwrap_or_else(PoisonError::into_inner).take();

        let Some(emisor) = emisor else {
            tracing::warn!("el puente recibió un renderizado que nadie esperaba");
            return;
        };

        // El canal tiene sitio para uno, así que esto no bloquea el hilo de los
        // comandos; solo falla si el receptor ya se fue.
        if emisor.try_send(resultado).is_err() {
            tracing::warn!("el puente ya no esperaba el renderizado");
        }
    }

    /// Deja el hueco listo para un renderizado y devuelve por dónde llegará.
    fn prepara(&self) -> mpsc::Receiver<Entrega> {
        let (emisor, receptor) = mpsc::sync_channel(1);
        *self.emisor.lock().unwrap_or_else(PoisonError::into_inner) = Some(emisor);
        receptor
    }

    /// Vacía el hueco: una respuesta que llegue tarde ya no encuentra a nadie.
    fn vacia(&self) {
        self.emisor.lock().unwrap_or_else(PoisonError::into_inner).take();
    }
}

/// Respuesta que se escribe por el TCP, en una línea.
#[derive(Debug, Serialize)]
pub struct Respuesta {
    pub ok: bool,
    /// Ficha de la biblioteca de la imagen guardada.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    /// Archivo escrito.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ruta: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ancho: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alto: Option<u32>,
    /// Lo que ocupa el archivo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Respuesta {
    fn fallo(error: impl Into<String>) -> Self {
        Self {
            ok: false,
            id: None,
            ruta: None,
            ancho: None,
            alto: None,
            bytes: None,
            error: Some(error.into()),
        }
    }
}

/// Borra el archivo del puerto cuando el servidor termina.
///
/// Un archivo que sobrevive al servidor mandaría al MCP a un puerto donde ya no
/// escucha nadie, o peor, donde escucha otro programa.
struct ArchivoDePuerto(PathBuf);

impl Drop for ArchivoDePuerto {
    fn drop(&mut self) {
        if let Err(err) = std::fs::remove_file(&self.0) {
            tracing::warn!(?err, ruta = %self.0.display(), "no se pudo borrar el archivo del puente");
        }
    }
}

/// Registra el hueco de entrega y arranca el servidor en su propio hilo.
///
/// Que el puente no arranque no impide usar Snat: solo deja al servidor MCP sin
/// imágenes de código, y queda dicho en el registro.
pub fn install(app: &AppHandle) {
    app.manage(PuenteSlot::default());

    let handle = app.clone();
    let hilo = std::thread::Builder::new().name("snat-puente-mcp".to_owned()).spawn(move || {
        if let Err(err) = servidor(&handle) {
            tracing::error!(error = %err, "el puente MCP se detuvo");
        }
    });

    if let Err(err) = hilo {
        tracing::error!(?err, "no se pudo arrancar el hilo del puente MCP");
    }
}

/// Escucha en un puerto local, lo anota y atiende las conexiones una a una.
fn servidor(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let escucha = TcpListener::bind("127.0.0.1:0")?;
    let puerto = escucha.local_addr()?.port();

    let archivo = snat_core::paths::config_dir()?.join("puente.json");
    if let Some(carpeta) = archivo.parent() {
        snat_core::paths::ensure_dir(carpeta)?;
    }

    let anuncio = serde_json::json!({ "puerto": puerto, "pid": std::process::id() });
    std::fs::write(&archivo, anuncio.to_string())?;
    let _limpieza = ArchivoDePuerto(archivo.clone());

    tracing::info!(puerto, ruta = %archivo.display(), "puente MCP a la escucha");

    for conexion in escucha.incoming() {
        let mut stream = match conexion {
            Ok(stream) => stream,
            Err(err) => {
                tracing::warn!(?err, "el puente no pudo aceptar una conexión");
                continue;
            }
        };

        let respuesta = atiende(app, &mut stream);
        if let Err(err) = responde(&mut stream, &respuesta) {
            tracing::warn!(?err, "el puente no pudo contestar al servidor MCP");
        }
    }

    Ok(())
}

/// Atiende una petición entera: leer, renderizar, guardar.
///
/// Nunca falla hacia fuera: cualquier tropiezo se convierte en una respuesta
/// con `ok: false`, que es lo único que el otro lado sabe leer.
fn atiende(app: &AppHandle, stream: &mut TcpStream) -> Respuesta {
    match procesa(app, stream) {
        Ok(respuesta) => respuesta,
        Err(error) => {
            tracing::warn!(%error, "petición del puente MCP rechazada");
            Respuesta::fallo(error)
        }
    }
}

/// Lo que se pide dibujar.
enum Peticion {
    /// Un fragmento de código, que se guarda con la imagen para reeditarla.
    Codigo(Value),
    /// Una petición HTTP con su respuesta.
    Http(Value),
}

fn procesa(app: &AppHandle, stream: &mut TcpStream) -> Result<Respuesta, String> {
    // La vista HTTP **no** se guarda como fragmento: la pestaña Código la
    // abriría como un fragmento vacío —no tiene «codigo»— y al guardar pisaría
    // la imagen con nada.
    let (carga, fragmento_json) = match lee_peticion(stream)? {
        Peticion::Codigo(fragmento) => {
            let json = fragmento.to_string();
            (fragmento, Some(json))
        }
        Peticion::Http(vista) => (vista, None),
    };

    let png = renderiza(app, &carga)?;
    crate::export::validate(&png).map_err(|err| err.to_string())?;

    let config = app.state::<AppState>().config();
    let resultado =
        crate::codigo::guarda(app, &png, None, &config).map_err(|err| err.to_string())?;

    if let Some(fragmento_json) = fragmento_json {
        if let Err(err) = crate::commands::with_library(app, |library| {
            library.set_snippet(resultado.id, Some(&fragmento_json))
        }) {
            tracing::warn!(?err, id = resultado.id, "la imagen se guardó sin su fragmento");
        }
    }

    tracing::info!(id = resultado.id, ruta = %resultado.path.display(), "imagen de código por MCP");

    Ok(Respuesta {
        ok: true,
        id: Some(resultado.id),
        ruta: Some(resultado.path.to_string_lossy().into_owned()),
        ancho: Some(resultado.width),
        alto: Some(resultado.height),
        bytes: Some(resultado.bytes),
        error: None,
    })
}

/// Lee la línea de la petición y saca de ella lo que hay que dibujar.
fn lee_peticion(stream: &TcpStream) -> Result<Peticion, String> {
    stream
        .set_read_timeout(Some(ESPERA_RED))
        .map_err(|err| format!("no se pudo preparar la conexión: {err}"))?;

    let mut linea = String::new();
    BufReader::new(std::io::Read::take(stream, MAX_PETICION))
        .read_line(&mut linea)
        .map_err(|err| format!("no se pudo leer la petición: {err}"))?;

    if linea.trim().is_empty() {
        return Err("la petición llegó vacía".to_owned());
    }

    let mut peticion: Value = serde_json::from_str(&linea)
        .map_err(|err| format!("la petición no es JSON válido: {err}"))?;

    if let Some(fragmento) = peticion.get_mut("fragmento").map(Value::take) {
        return if fragmento.is_object() {
            Ok(Peticion::Codigo(fragmento))
        } else {
            Err("«fragmento» tiene que ser un objeto".to_owned())
        };
    }

    match peticion.get_mut("http").map(Value::take) {
        Some(vista) if vista.is_object() => Ok(Peticion::Http(vista)),
        Some(_) => Err("«http» tiene que ser un objeto".to_owned()),
        None => Err("la petición no trae «fragmento» ni «http»".to_owned()),
    }
}

/// Pide el dibujo al WebView y espera el PNG.
fn renderiza(app: &AppHandle, carga: &Value) -> Result<Vec<u8>, String> {
    let slot = app.state::<PuenteSlot>();

    let receptor = slot.prepara();

    if let Err(err) = app.emit(EVENTO_RENDERIZAR, carga) {
        slot.vacia();
        return Err(format!("no se pudo pedir el renderizado a la interfaz: {err}"));
    }

    match receptor.recv_timeout(ESPERA_RENDER) {
        Ok(entrega) => entrega,
        Err(_) => {
            slot.vacia();
            Err(format!(
                "la interfaz no devolvió la imagen en {} segundos",
                ESPERA_RENDER.as_secs()
            ))
        }
    }
}

/// Escribe la respuesta en una línea.
fn responde(stream: &mut TcpStream, respuesta: &Respuesta) -> std::io::Result<()> {
    stream.set_write_timeout(Some(ESPERA_RED))?;

    let mut linea = serde_json::to_string(respuesta).map_err(std::io::Error::other)?;
    linea.push('\n');

    stream.write_all(linea.as_bytes())?;
    stream.flush()
}
