//! Las cinco herramientas que el agente puede usar.
//!
//! # Qué hay y qué no, y por qué
//!
//! Capturar y consultar. Nada escribe en la biblioteca: no es una promesa de
//! buenas intenciones, es que el índice se abre en solo lectura y SQLite
//! rechaza cualquier escritura (ver [`snat_library::Library::open_read_only`]).
//!
//! Lo que no está, y no por falta de ganas:
//!
//! - **elegir** una región o una ventana a mano, porque eso es el overlay de la
//!   aplicación y aquí no hay ventana. Por coordenadas y por identificador sí;
//! - **dibujar** anotaciones o imágenes de código, porque las dibuja el lienzo
//!   del WebView. Hay un solo motor de dibujo a propósito: con dos, el archivo
//!   dejaría de ser lo que el usuario vio en pantalla.
//!
//! # El archivo que sí se escribe
//!
//! Capturar deja un PNG en la carpeta de capturas del usuario, con su plantilla
//! de nombre y su formato: eso es capturar. Lo que **no** hace es anotarlo en el
//! índice, porque eso sería escribir en la biblioteca. Snat lo recogerá la
//! próxima vez que escanee su carpeta (HU-25).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use snat_capture::{CaptureSource, Screenshot};
use snat_core::{Config, Rect};
use snat_library::{Library, Query};

use crate::base64;
use crate::protocolo::Catalogo;

/// Lado mayor, en píxeles, de la imagen que se devuelve dentro de la respuesta.
///
/// Una captura 4K en base64 son varios megas de texto metidos en la
/// conversación del agente, y para mirar una pantalla no hacen falta: 1280 es
/// de sobra para leer una interfaz y cabe sin ahogar a nadie. Quien quiera el
/// original lo tiene en disco, que es lo que devuelve la ruta.
const LADO_POR_DEFECTO: u32 = 1280;

/// Tope de lo que se deja devolver incrustado, pase lo que pase.
const LADO_MAXIMO: u32 = 3840;

/// Las herramientas, con la configuración del usuario ya leída.
pub struct Herramientas {
    config: Config,
}

impl Herramientas {
    /// Lee la configuración de Snat; si no hay, usa la de fábrica.
    ///
    /// Sin configuración se puede trabajar igual —la carpeta de capturas tiene
    /// un valor por defecto—, así que un ajuste ilegible no deja al agente sin
    /// herramientas: se dice en el registro y se sigue.
    #[must_use]
    pub fn nuevas() -> Self {
        let config = Config::load().unwrap_or_else(|err| {
            tracing::warn!(?err, "sin ajustes de Snat; se usan los de fábrica");
            Config::with_defaults()
        });

        Self { config }
    }

    /// Los monitores del sistema.
    fn monitores(&self) -> Result<Vec<Value>, String> {
        let monitores = snat_capture::monitor::list_monitors().map_err(|err| err.to_string())?;

        let lista: Vec<Value> = monitores
            .iter()
            .map(|monitor| {
                json!({
                    "id": monitor.id,
                    "nombre": monitor.name,
                    "primario": monitor.is_primary,
                    "escala": monitor.scale_factor,
                    "caja": caja(monitor.bounds),
                })
            })
            .collect();

        Ok(texto(&json!({ "monitores": lista })))
    }

    /// Las ventanas visibles, de la de delante a la de detrás.
    fn ventanas(&self) -> Result<Vec<Value>, String> {
        let ventanas = snat_capture::window::list_windows().map_err(|err| err.to_string())?;

        let lista: Vec<Value> = ventanas
            .iter()
            .map(|ventana| {
                json!({
                    "id": ventana.id,
                    "aplicacion": ventana.app_name,
                    "titulo": ventana.title,
                    "caja": caja(ventana.bounds),
                })
            })
            .collect();

        Ok(texto(&json!({
            "ventanas": lista,
            "nota": "en orden de delante hacia atrás; la primera es la que está en primer plano",
        })))
    }

    /// Captura y deja el archivo en la carpeta de capturas.
    fn capturar(&self, argumentos: &Value) -> Result<Vec<Value>, String> {
        let que = argumentos.get("que").and_then(Value::as_str).unwrap_or("pantalla");

        let shot = match que {
            "pantalla" => snat_capture::capture::capture_primary(),
            "escritorio" => snat_capture::capture::capture_all_monitors(),
            "monitor" => {
                let id = entero(argumentos, "monitor").ok_or(
                    "con «que»: «monitor» hace falta «monitor»: el id que da listar_monitores",
                )?;
                snat_capture::capture::capture_monitor(id)
            }
            "ventana" => {
                let id = entero(argumentos, "ventana").ok_or(
                    "con «que»: «ventana» hace falta «ventana»: el id que da listar_ventanas",
                )?;
                snat_capture::window::capture_window(id)
            }
            "region" => snat_capture::capture::capture_region(region(argumentos)?),
            otro => {
                return Err(format!(
                    "no sé capturar «{otro}»; vale pantalla, escritorio, monitor, ventana o region"
                ));
            }
        }
        .map_err(|err| err.to_string())?;

        // El nombre y el formato son los que el usuario tiene puestos: sus
        // capturas y las del agente acaban en el mismo sitio y con la misma
        // pinta, que es lo que uno espera al abrir la carpeta.
        let destino =
            self.config.output.resolve_path(shot.captured_at(), Some(shot.source().label()));

        shot.save_to(&destino, self.config.output.format, self.config.output.jpeg_quality)
            .map_err(|err| err.to_string())?;

        let ocupa = std::fs::metadata(&destino).map(|meta| meta.len()).unwrap_or(0);
        tracing::info!(que, ruta = %destino.display(), "captura entregada a un agente");

        let mut contenido = texto(&json!({
            "ruta": destino,
            "ancho": shot.width(),
            "alto": shot.height(),
            "bytes": ocupa,
            "origen": shot.source().label(),
            "cuando": shot.captured_at().to_rfc3339(),
            "indexada": false,
            "nota": "el archivo está en la carpeta de capturas; no se ha tocado la biblioteca",
        }));

        if argumentos.get("devolver_imagen").and_then(Value::as_bool).unwrap_or(false) {
            contenido.push(incrustada(&shot, argumentos)?);
        }

        Ok(contenido)
    }

    /// Busca en la biblioteca, sin tocarla.
    fn buscar(&self, argumentos: &Value) -> Result<Vec<Value>, String> {
        // Se abre y se cierra en cada llamada a propósito: el agente puede
        // estar horas conectado y no hay razón para tener agarrado el índice
        // del usuario mientras tanto.
        let library = Library::open_default_read_only().map_err(|err| {
            format!("no se pudo leer la biblioteca de Snat: {err}; ¿has abierto Snat alguna vez?")
        })?;

        let consulta = Query {
            text: cadena(argumentos, "texto"),
            tag: cadena(argumentos, "etiqueta"),
            album: entero(argumentos, "album").map(i64::from),
            favorites_only: argumentos
                .get("solo_favoritas")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            limit: entero(argumentos, "limite").unwrap_or(20).min(200),
            offset: entero(argumentos, "salto").unwrap_or(0),
        };

        let capturas = library.list(&consulta).map_err(|err| err.to_string())?;
        let total = library.count().map_err(|err| err.to_string())?;

        let lista: Vec<Value> = capturas.iter().map(ficha).collect();

        Ok(texto(&json!({
            "capturas": lista,
            "devueltas": lista.len(),
            "total_en_la_biblioteca": total,
        })))
    }

    /// Lee el texto de una captura con el OCR de Windows.
    fn extraer_texto(&self, argumentos: &Value) -> Result<Vec<Value>, String> {
        if !snat_ocr::is_available() {
            return Err("el reconocimiento de texto de Windows no está disponible en este equipo"
                .to_owned());
        }

        let ruta = self.ruta_de(argumentos)?;
        let shot = Screenshot::from_file(&ruta, CaptureSource::Imported)
            .map_err(|err| format!("no se pudo leer {}: {err}", ruta.display()))?;

        let leido = snat_ocr::recognize(shot.image()).map_err(|err| err.to_string())?;

        Ok(texto(&json!({
            "ruta": ruta,
            "idioma": leido.language,
            "texto": leido.text,
        })))
    }

    /// De dónde sacar la imagen: una ficha de la biblioteca o una ruta suelta.
    fn ruta_de(&self, argumentos: &Value) -> Result<PathBuf, String> {
        if let Some(id) = entero(argumentos, "captura") {
            let library = Library::open_default_read_only().map_err(|err| err.to_string())?;
            let capture = library
                .get(i64::from(id))
                .map_err(|err| format!("la captura {id} no está en la biblioteca: {err}"))?;

            return Ok(capture.path);
        }

        if let Some(ruta) = cadena(argumentos, "ruta") {
            let ruta = PathBuf::from(ruta);
            if !ruta.is_file() {
                return Err(format!("{} no es un archivo", ruta.display()));
            }
            return Ok(ruta);
        }

        Err("hace falta «captura» (id de la biblioteca) o «ruta» (un archivo de imagen)".to_owned())
    }
}

impl Catalogo for Herramientas {
    fn lista(&self) -> Vec<Value> {
        vec![
            json!({
                "name": "listar_monitores",
                "description": "Los monitores conectados, con su identificador, su tamaño y cuál \
                                es el primario. El identificador es lo que pide «capturar».",
                "inputSchema": { "type": "object", "properties": {} },
            }),
            json!({
                "name": "listar_ventanas",
                "description": "Las ventanas visibles, de la de delante a la de detrás, con su \
                                aplicación y su título. El identificador es lo que pide «capturar».",
                "inputSchema": { "type": "object", "properties": {} },
            }),
            json!({
                "name": "capturar",
                "description": "Hace una captura y la guarda en la carpeta de capturas del \
                                usuario. Devuelve la ruta; con «devolver_imagen» también la \
                                imagen, reducida, dentro de la respuesta. No modifica la \
                                biblioteca de Snat.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "que": {
                            "type": "string",
                            "enum": ["pantalla", "escritorio", "monitor", "ventana", "region"],
                            "description": "pantalla: el monitor primario. escritorio: todos los \
                                            monitores en una imagen. monitor y ventana: por su \
                                            identificador. region: por coordenadas.",
                        },
                        "monitor": { "type": "integer", "description": "Identificador del monitor." },
                        "ventana": { "type": "integer", "description": "Identificador de la ventana." },
                        "region": {
                            "type": "object",
                            "description": "Zona del escritorio virtual, en píxeles.",
                            "properties": {
                                "x": { "type": "integer" },
                                "y": { "type": "integer" },
                                "ancho": { "type": "integer" },
                                "alto": { "type": "integer" },
                            },
                            "required": ["x", "y", "ancho", "alto"],
                        },
                        "devolver_imagen": {
                            "type": "boolean",
                            "description": "Devuelve además la imagen en la respuesta, para poder \
                                            mirarla. Pesa; por defecto no.",
                        },
                        "ancho_maximo": {
                            "type": "integer",
                            "description": "Lado mayor de esa imagen incrustada. Por defecto 1280.",
                        },
                    },
                },
            }),
            json!({
                "name": "buscar_capturas",
                "description": "Busca en la biblioteca de Snat: por texto —que mira también lo \
                                reconocido por OCR—, por etiqueta, por álbum o solo las \
                                favoritas. Solo lee.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "texto": { "type": "string", "description": "Busca en la ruta, el origen y el texto reconocido." },
                        "etiqueta": { "type": "string" },
                        "album": { "type": "integer", "description": "Identificador del álbum." },
                        "solo_favoritas": { "type": "boolean" },
                        "limite": { "type": "integer", "description": "Cuántas devolver; 20 por defecto, 200 como máximo." },
                        "salto": { "type": "integer", "description": "Cuántas saltar, para paginar." },
                    },
                },
            }),
            json!({
                "name": "extraer_texto",
                "description": "Lee el texto de una imagen con el reconocimiento de Windows. \
                                Acepta una captura de la biblioteca por su identificador, o \
                                cualquier archivo de imagen por su ruta.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "captura": { "type": "integer", "description": "Identificador en la biblioteca." },
                        "ruta": { "type": "string", "description": "Ruta de un archivo de imagen." },
                    },
                },
            }),
        ]
    }

    fn llama(&self, nombre: &str, argumentos: &Value) -> Result<Vec<Value>, String> {
        match nombre {
            "listar_monitores" => self.monitores(),
            "listar_ventanas" => self.ventanas(),
            "capturar" => self.capturar(argumentos),
            "buscar_capturas" => self.buscar(argumentos),
            "extraer_texto" => self.extraer_texto(argumentos),
            otro => Err(format!("no existe ninguna herramienta llamada «{otro}»")),
        }
    }
}

/// Envuelve un valor como el contenido de texto que espera MCP.
///
/// Va como JSON y no como prosa a propósito: lo lee un programa, y un formato
/// estable le ahorra adivinar. Con sangría, porque también lo lee un modelo.
fn texto(valor: &Value) -> Vec<Value> {
    let texto = serde_json::to_string_pretty(valor).unwrap_or_else(|_| valor.to_string());
    vec![json!({ "type": "text", "text": texto })]
}

/// La imagen de la captura, reducida y en base64, como contenido de MCP.
fn incrustada(shot: &Screenshot, argumentos: &Value) -> Result<Value, String> {
    let lado = entero(argumentos, "ancho_maximo").unwrap_or(LADO_POR_DEFECTO).min(LADO_MAXIMO);

    // PNG siempre, aunque el usuario guarde en JPEG: lo que viaja aquí lo mira
    // un modelo, y en una interfaz lo que importa es que el texto se lea.
    let reducida = shot.thumbnail(lado.max(16));
    let bytes = reducida
        .encode(snat_core::ImageFormat::Png, 100)
        .map_err(|err| format!("no se pudo codificar la imagen: {err}"))?;

    Ok(json!({
        "type": "image",
        "data": base64::codifica(&bytes),
        "mimeType": "image/png",
    }))
}

/// Una ficha de la biblioteca, resumida para el agente.
fn ficha(capture: &snat_library::Capture) -> Value {
    json!({
        "id": capture.id,
        "ruta": capture.path,
        "existe": capture.exists(),
        "cuando": capture.captured_at,
        "origen": capture.source,
        "ancho": capture.width,
        "alto": capture.height,
        "bytes": capture.bytes,
        "favorita": capture.favorite,
        "etiquetas": capture.tags,
        "tiene_texto": capture.text.is_some(),
        "tiene_edicion": capture.edits.is_some(),
        "tiene_codigo": capture.snippet.is_some(),
    })
}

/// Una caja en la forma que se devuelve: nombres en castellano y planos.
fn caja(rect: Rect) -> Value {
    json!({ "x": rect.x, "y": rect.y, "ancho": rect.width, "alto": rect.height })
}

/// La región de `capturar`, comprobada.
fn region(argumentos: &Value) -> Result<Rect, String> {
    let region = argumentos
        .get("region")
        .ok_or("con «que»: «region» hace falta «region»: {x, y, ancho, alto}")?;

    let leer = |nombre: &str| region.get(nombre).and_then(Value::as_i64);
    let (Some(x), Some(y), Some(ancho), Some(alto)) =
        (leer("x"), leer("y"), leer("ancho"), leer("alto"))
    else {
        return Err("la región necesita x, y, ancho y alto, los cuatro números".to_owned());
    };

    if ancho <= 0 || alto <= 0 {
        return Err(format!("una región de {ancho}x{alto} no se puede capturar"));
    }

    Ok(Rect {
        x: i32::try_from(x).map_err(|_| "la x se sale de lo que admite la pantalla")?,
        y: i32::try_from(y).map_err(|_| "la y se sale de lo que admite la pantalla")?,
        width: u32::try_from(ancho).map_err(|_| "el ancho no cabe")?,
        height: u32::try_from(alto).map_err(|_| "el alto no cabe")?,
    })
}

/// Un entero de los argumentos, si está y es un entero que cabe.
fn entero(argumentos: &Value, nombre: &str) -> Option<u32> {
    argumentos.get(nombre).and_then(Value::as_u64).and_then(|valor| u32::try_from(valor).ok())
}

/// Una cadena no vacía de los argumentos.
///
/// Vacía cuenta como ausente: un cliente que rellena los huecos con `""` no
/// debería acabar buscando por la cadena vacía.
fn cadena(argumentos: &Value, nombre: &str) -> Option<String> {
    argumentos
        .get(nombre)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|valor| !valor.is_empty())
        .map(ToOwned::to_owned)
}

/// La ruta tal cual, para los mensajes de error.
#[allow(dead_code)]
fn muestra(ruta: &Path) -> String {
    ruta.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn herramientas() -> Herramientas {
        Herramientas { config: Config::with_defaults() }
    }

    #[test]
    fn el_catalogo_tiene_las_cinco_y_todas_con_esquema() {
        let lista = herramientas().lista();
        let nombres: Vec<&str> = lista.iter().filter_map(|t| t["name"].as_str()).collect();

        assert_eq!(
            nombres,
            vec![
                "listar_monitores",
                "listar_ventanas",
                "capturar",
                "buscar_capturas",
                "extraer_texto",
            ]
        );

        for herramienta in &lista {
            assert!(herramienta["description"].is_string(), "{herramienta} sin descripción");
            assert_eq!(herramienta["inputSchema"]["type"], "object", "{herramienta} sin esquema");
        }
    }

    #[test]
    fn ninguna_herramienta_escribe_en_la_biblioteca() {
        // El acuerdo con el usuario: solo lectura y capturar. Si algún día se
        // añade una que escriba, esto se entera —y hay que cambiar también lo
        // que el servidor dice que hace, que es lo importante—.
        let escriben = ["etiquetar", "borrar", "guardar_edicion", "favorita", "quitar"];
        for herramienta in herramientas().lista() {
            let nombre = herramienta["name"].as_str().unwrap_or_default().to_owned();
            assert!(!escriben.iter().any(|mala| nombre.contains(mala)), "{nombre} escribe");
        }
    }

    #[test]
    fn una_herramienta_que_no_existe_lo_dice_por_su_nombre() {
        let error = herramientas().llama("vuela", &json!({})).unwrap_err();
        assert!(error.contains("vuela"), "{error}");
    }

    #[test]
    fn capturar_sin_identificador_dice_cual_falta() {
        let error = herramientas().llama("capturar", &json!({ "que": "ventana" })).unwrap_err();
        assert!(error.contains("listar_ventanas"), "{error}");

        let error = herramientas().llama("capturar", &json!({ "que": "monitor" })).unwrap_err();
        assert!(error.contains("listar_monitores"), "{error}");
    }

    #[test]
    fn capturar_algo_que_no_existe_ofrece_lo_que_hay() {
        let error = herramientas().llama("capturar", &json!({ "que": "la luna" })).unwrap_err();
        assert!(error.contains("pantalla"), "{error}");
    }

    #[test]
    fn una_region_tiene_que_traer_los_cuatro_numeros() {
        assert!(region(&json!({})).is_err());
        assert!(region(&json!({ "region": { "x": 0, "y": 0, "ancho": 10 } })).is_err());

        let caja =
            region(&json!({ "region": { "x": 5, "y": 6, "ancho": 10, "alto": 20 } })).unwrap();
        assert_eq!((caja.x, caja.y, caja.width, caja.height), (5, 6, 10, 20));
    }

    #[test]
    fn una_region_vacia_se_rechaza_antes_de_capturar() {
        // Capturar cero píxeles no da error en todas las rutas: más vale
        // decirlo aquí que devolver una imagen de nada.
        let error =
            region(&json!({ "region": { "x": 0, "y": 0, "ancho": 0, "alto": 5 } })).unwrap_err();
        assert!(error.contains("0x5"), "{error}");
    }

    #[test]
    fn una_region_en_negativo_se_puede_capturar() {
        // El escritorio virtual tiene coordenadas negativas cuando hay un
        // monitor a la izquierda del primario; es un caso normal, no un error.
        let caja =
            region(&json!({ "region": { "x": -1920, "y": -200, "ancho": 100, "alto": 100 } }))
                .unwrap();
        assert_eq!(caja.x, -1920);
    }

    #[test]
    fn extraer_texto_sin_nada_dice_las_dos_formas() {
        let error = herramientas().llama("extraer_texto", &json!({})).unwrap_err();
        assert!(error.contains("captura") && error.contains("ruta"), "{error}");
    }

    #[test]
    fn una_cadena_vacia_cuenta_como_que_no_viene() {
        assert_eq!(cadena(&json!({ "texto": "  " }), "texto"), None);
        assert_eq!(cadena(&json!({ "texto": " hola " }), "texto"), Some("hola".to_owned()));
    }

    #[test]
    fn los_enteros_raros_no_pasan() {
        assert_eq!(entero(&json!({ "n": -3 }), "n"), None);
        assert_eq!(entero(&json!({ "n": 1.5 }), "n"), None);
        assert_eq!(entero(&json!({ "n": "7" }), "n"), None);
        assert_eq!(entero(&json!({ "n": 7 }), "n"), Some(7));
    }
}
