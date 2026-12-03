//! Las nueve herramientas que el agente puede usar.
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
//! - **dibujar** anotaciones, porque las dibuja el lienzo del WebView. Las
//!   imágenes de código sí se pueden generar con «generar_codigo», que delega
//!   el dibujo al WebView de Snat (tiene que estar abierta).
//!
//! # El archivo que sí se escribe
//!
//! Capturar deja un PNG en la carpeta de capturas del usuario, con su plantilla
//! de nombre y su formato: eso es capturar. Lo que **no** hace es anotarlo en el
//! índice, porque eso sería escribir en la biblioteca. Snat lo recogerá la
//! próxima vez que escanee su carpeta (HU-25).
//!
//! # Los argumentos se comprueban antes de hacer nada
//!
//! Una batería de pruebas externa encontró que `arguments` mal formados se
//! trataban como vacíos y **capturaban la pantalla igual**, y que un filtro
//! ilegible —`desde: "ayer"`, `limite: -5`— se ignoraba en silencio y devolvía
//! la biblioteca entera como si hubiera filtrado. Para una herramienta que ve la
//! pantalla, capturar sin que se haya pedido bien es lo peor que puede pasar; y
//! un filtro que no filtra engaña al modelo, que cree que buscó.
//!
//! Por eso cada herramienta declara qué argumentos admite y de qué tipo, y
//! [`comprueba`] rechaza lo que no encaje **antes** de tocar la pantalla o el
//! índice: una propiedad desconocida, un tipo que no es el suyo, un número fuera
//! de rango. El error vuelve con `isError` y dice qué vale.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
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

/// Cuántas capturas devuelve `buscar_capturas` si no se pide otra cosa.
const LIMITE_POR_DEFECTO: u32 = 20;

/// Cuántas como mucho por llamada: para más, se pagina con `salto`.
const LIMITE_MAXIMO: u32 = 200;

/// Límite de caracteres por campo de texto (codigo, peticion, respuesta).
/// Superar este límite devuelve un error indicando cuántos caracteres hay y cuántos caben.
const LIMITE_CARACTERES: u32 = 12_000;

/// Largo mínimo de una cadena continua para considerarla candidata a redacción.
const UMBRAL_REDACCION: usize = 80;

/// Lo que el agente debería saber antes de usar esto. Va en el `initialize`.
pub const INSTRUCCIONES: &str = "Snat captura la pantalla del usuario y consulta su \
    biblioteca de capturas. Privacidad: «capturar» ve lo que haya en pantalla en ese \
    momento —correo, contraseñas, otras conversaciones—, así que captura solo cuando el \
    usuario lo pida y di qué vas a capturar. Flujo: «listar_monitores» o \
    «listar_ventanas» dan los identificadores que pide «capturar»; «listar_espacios» \
    dice en qué espacio de trabajo está el usuario; «buscar_capturas» busca en la \
    biblioteca (una captura recién hecha desde aquí no aparece hasta que Snat escanee \
    su carpeta); «extraer_texto» lee una imagen con el OCR de Windows; \
    «leer_fragmento» devuelve el código guardado con una imagen de código; \
    «generar_codigo» genera una imagen de código nueva, pero necesita que Snat \
    esté abierta; «generar_http» genera una sola imagen con petición y respuesta \
    HTTP apiladas, ideal para evidencias de seguridad. \
    Ninguna herramienta escribe en la biblioteca.";

/// Qué tipo de valor admite un argumento.
#[derive(Debug, Clone, Copy)]
enum Tipo {
    /// Un entero de cero en adelante que quepa en 32 bits.
    Entero,
    Cadena,
    Logico,
    /// Un objeto con sus propios argumentos, como `region`.
    Objeto,
}

/// Lo que una herramienta admite: nombre y tipo de cada argumento.
type Forma = &'static [(&'static str, Tipo)];

const FORMA_CAPTURAR: Forma = &[
    ("que", Tipo::Cadena),
    ("monitor", Tipo::Entero),
    ("ventana", Tipo::Entero),
    ("region", Tipo::Objeto),
    ("devolver_imagen", Tipo::Logico),
    ("lado_maximo", Tipo::Entero),
    // El nombre antiguo del lado mayor; se admite para no romper a nadie.
    ("ancho_maximo", Tipo::Entero),
];

const FORMA_REGION: Forma =
    &[("x", Tipo::Entero), ("y", Tipo::Entero), ("ancho", Tipo::Entero), ("alto", Tipo::Entero)];

const FORMA_BUSCAR: Forma = &[
    ("texto", Tipo::Cadena),
    ("etiqueta", Tipo::Cadena),
    ("espacio", Tipo::Entero),
    ("sin_espacio", Tipo::Logico),
    ("solo_favoritas", Tipo::Logico),
    ("desde", Tipo::Cadena),
    ("hasta", Tipo::Cadena),
    ("limite", Tipo::Entero),
    ("salto", Tipo::Entero),
];

const FORMA_EXTRAER: Forma = &[("captura", Tipo::Entero), ("ruta", Tipo::Cadena)];

const FORMA_LEER_FRAGMENTO: Forma = &[("captura", Tipo::Entero)];

const FORMA_GENERAR: Forma = &[
    ("codigo", Tipo::Cadena),
    ("lenguaje", Tipo::Cadena),
    ("tema", Tipo::Cadena),
    ("marco", Tipo::Cadena),
    ("titulo", Tipo::Cadena),
    ("numeros", Tipo::Logico),
    ("cuerpo", Tipo::Entero),
    ("margen", Tipo::Entero),
    ("sombra", Tipo::Logico),
    ("ancho_maximo", Tipo::Entero),
    ("devolver_imagen", Tipo::Logico),
    ("lado_maximo", Tipo::Entero),
    ("redactar", Tipo::Logico),
    ("limite_caracteres", Tipo::Entero),
];

const FORMA_HTTP: Forma = &[
    ("peticion", Tipo::Cadena),
    ("respuesta", Tipo::Cadena),
    ("lenguaje", Tipo::Cadena),
    ("tema", Tipo::Cadena),
    ("marco", Tipo::Cadena),
    ("titulo", Tipo::Cadena),
    ("numeros", Tipo::Logico),
    ("cuerpo", Tipo::Entero),
    ("margen", Tipo::Entero),
    ("sombra", Tipo::Logico),
    ("ancho_maximo", Tipo::Entero),
    ("devolver_imagen", Tipo::Logico),
    ("lado_maximo", Tipo::Entero),
    ("redactar", Tipo::Logico),
    ("limite_caracteres", Tipo::Entero),
];

/// Desenvuelve las líneas de continuación indentadas: si una línea empieza con
/// espacio o tabulación, se une a la anterior para aprovechar el ancho del panel.
fn desenvuelve(contenido: &str) -> String {
    let mut resultado: Vec<String> = Vec::new();
    for linea in contenido.lines() {
        if (linea.starts_with(' ') || linea.starts_with('\t')) && !resultado.is_empty() {
            let recortada = linea.trim_start();
            if !recortada.is_empty() {
                let ultima = resultado.last_mut().expect("resultado no está vacío");
                let necesita_espacio = ultima
                    .chars()
                    .last()
                    .map_or(false, |c| !c.is_whitespace() && !"/{(<[=\\".contains(c));
                if necesita_espacio {
                    ultima.push(' ');
                }
                ultima.push_str(recortada);
            }
        } else {
            resultado.push(linea.to_owned());
        }
    }
    resultado.join("\n")
}

/// Redacta automáticamente tokens largos, claves API y cadenas base64 en texto HTTP.
///
/// - Tokens JWT (`Bearer eyJ...`): muestra cabecera y últimos 8 caracteres.
/// - Cadenas base64 o hexadecimales largas (>80 chars sin espacios): se
///   truncan dejando el principio, el final y `(N chars)`.
/// - JSON en una sola línea (>200 chars empezando con `{` o `[`): lo formatea
///   con indentación.
///
/// Las secciones envueltas en `{{keep}}...{{/keep}}` se preservan intactas.
fn redacta(contenido: &str) -> String {
    let mut resultado = String::with_capacity(contenido.len());
    let mut pendiente = contenido;

    while !pendiente.is_empty() {
        // Buscar marcador {{keep}}
        if let Some(inicio) = pendiente.find("{{keep}}") {
            // Redactar lo que hay antes del marcador
            resultado.push_str(&redacta_bloque(&pendiente[..inicio]));
            let despues = &pendiente[inicio + 8..]; // saltar "{{keep}}"
            if let Some(fin) = despues.find("{{/keep}}") {
                // Preservar el contenido protegido tal cual
                resultado.push_str(&despues[..fin]);
                pendiente = &despues[fin + 9..]; // saltar "{{/keep}}"
            } else {
                // Sin cierre: preservar todo lo que queda
                resultado.push_str(despues);
                break;
            }
        } else {
            resultado.push_str(&redacta_bloque(pendiente));
            break;
        }
    }

    resultado
}

/// Redacta un bloque de texto sin marcadores de protección.
///
/// Se parte por `\n` y no con `lines()`: así el salto final del bloque se
/// conserva y lo que va antes de un `{{keep}}` no se pega a lo protegido.
fn redacta_bloque(texto: &str) -> String {
    texto.split('\n').map(redacta_linea).collect::<Vec<String>>().join("\n")
}

/// Redacta una sola línea: busca JWT, base64, hex y JSON inline.
fn redacta_linea(linea: &str) -> String {
    // JWT: Bearer eyJ<header>.<payload>.<signature>
    if let Some(pos) = linea.find("Bearer ") {
        let resto = &linea[pos + 7..];
        if resto.starts_with("eyJ") {
            let token_fin = resto
                .find(|c: char| c.is_whitespace() || c == '"' || c == '\'')
                .unwrap_or(resto.len());
            let token = &resto[..token_fin];
            // Solo ASCII: así cortar los últimos 8 bytes nunca parte un carácter.
            if token.len() > UMBRAL_REDACCION && token.contains('.') && token.is_ascii() {
                let ultimos = &token[token.len() - 8..];
                let truncado = format!("eyJ…{} (JWT, {} chars)", ultimos, token.len());
                return format!("{}Bearer {}{}", &linea[..pos], truncado, &resto[token_fin..]);
            }
        }
    }

    // JSON inline largo: una línea que empieza con { o [ y tiene >200 chars
    let recortada = linea.trim();
    if (recortada.starts_with('{') || recortada.starts_with('[')) && recortada.len() > 200 {
        if let Ok(valor) = serde_json::from_str::<Value>(recortada) {
            if let Ok(formateado) = serde_json::to_string_pretty(&valor) {
                return formateado;
            }
        }
    }

    // Buscar cadenas base64 o hex largas dentro de la línea
    let es_base64_o_hex = |b: u8| -> bool {
        b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=' || b == b'-' || b == b'_'
    };
    let mut resultado = String::with_capacity(linea.len());
    let mut i = 0;
    let bytes = linea.as_bytes();

    while i < bytes.len() {
        if es_base64_o_hex(bytes[i]) {
            // Detectar secuencia larga de caracteres base64/hex
            let inicio = i;
            while i < bytes.len() && es_base64_o_hex(bytes[i]) {
                i += 1;
            }
            // El fragmento es ASCII puro, así que bytes y caracteres coinciden.
            let fragmento = &linea[inicio..i];
            let letras = fragmento.bytes().filter(u8::is_ascii_alphabetic).count();
            if fragmento.len() > UMBRAL_REDACCION && letras > fragmento.len() / 3 {
                let primeros = &fragmento[..16];
                let ultimos = &fragmento[fragmento.len() - 8..];
                resultado.push_str(&format!(
                    "{}…{} ({} chars)",
                    primeros,
                    ultimos,
                    fragmento.len()
                ));
            } else {
                resultado.push_str(fragmento);
            }
        } else {
            // Se copia el carácter entero, no el byte: una tilde o una «ñ»
            // ocupan varios bytes y copiarlos de uno en uno las rompería.
            let Some(caracter) = linea[i..].chars().next() else { break };
            resultado.push(caracter);
            i += caracter.len_utf8();
        }
    }

    resultado
}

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
    ///
    /// Todo lo que se comprueba se comprueba **antes** de capturar: una vez
    /// tomada la pantalla ya está tomada, y un error después de eso llegaría
    /// con la imagen hecha.
    fn capturar(&self, argumentos: &Value) -> Result<Vec<Value>, String> {
        let argumentos = comprueba("capturar", argumentos, FORMA_CAPTURAR)?;
        let que = cadena(argumentos, "que")?.unwrap_or_else(|| "pantalla".to_owned());
        let devolver = logico(argumentos, "devolver_imagen")?;
        let lado = lado_pedido(argumentos)?;

        let shot = match que.as_str() {
            "pantalla" => snat_capture::capture::capture_primary(),
            "escritorio" => snat_capture::capture::capture_all_monitors(),
            "monitor" => {
                let id = entero(argumentos, "monitor")?.ok_or(
                    "con «que»: «monitor» hace falta «monitor»: el id que da listar_monitores",
                )?;
                snat_capture::capture::capture_monitor(id)
            }
            "ventana" => {
                let id = entero(argumentos, "ventana")?.ok_or(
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
        //
        // `free_path` y no `resolve_path`: la plantilla de fábrica va al
        // segundo, y dos capturas en el mismo segundo —que un agente hace sin
        // despeinarse— pisaban la primera sin aviso. Ver la incidencia 0009.
        let destino = self.config.output.free_path(shot.captured_at(), Some(shot.source().label()));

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
            "nota": "el archivo está en la carpeta de capturas; no se ha tocado la biblioteca. \
                     Snat lo indexará la próxima vez que escanee la carpeta, así que todavía no \
                     sale en buscar_capturas",
        }));

        if devolver {
            contenido.push(incrustada(&shot, lado)?);
        }

        Ok(contenido)
    }

    /// Los espacios de trabajo de la biblioteca, sin tocarla.
    fn espacios(&self) -> Result<Vec<Value>, String> {
        let library = abre_biblioteca()?;

        let espacios = library.workspaces().map_err(|err| err.to_string())?;
        let sin_espacio = library.count_without_workspace().map_err(|err| err.to_string())?;

        let lista: Vec<Value> = espacios
            .iter()
            .map(|espacio| {
                json!({
                    "id": espacio.id,
                    "nombre": espacio.name,
                    "creado": espacio.created_at,
                    "capturas": espacio.total,
                    "activo": espacio.active,
                })
            })
            .collect();

        Ok(texto(&json!({
            "espacios": lista,
            "activo": espacios.iter().find(|e| e.active).map(|e| e.id),
            "capturas_sin_espacio": sin_espacio,
        })))
    }

    /// Busca en la biblioteca, sin tocarla.
    fn buscar(&self, argumentos: &Value) -> Result<Vec<Value>, String> {
        let argumentos = comprueba("buscar_capturas", argumentos, FORMA_BUSCAR)?;

        let limite = match entero(argumentos, "limite")? {
            None => LIMITE_POR_DEFECTO,
            Some(valor) if (1..=LIMITE_MAXIMO).contains(&valor) => valor,
            Some(valor) => {
                return Err(format!(
                    "«limite» tiene que estar entre 1 y {LIMITE_MAXIMO}, y vale {valor}; sin \
                     él se devuelven {LIMITE_POR_DEFECTO}"
                ));
            }
        };
        let salto = entero(argumentos, "salto")?.unwrap_or(0);

        let consulta = Query {
            text: cadena(argumentos, "texto")?,
            tag: cadena(argumentos, "etiqueta")?,
            workspace: entero(argumentos, "espacio")?.map(i64::from),
            without_workspace: logico(argumentos, "sin_espacio")?,
            favorites_only: logico(argumentos, "solo_favoritas")?,
            from: instante(argumentos, "desde")?,
            to: instante(argumentos, "hasta")?,
            limit: limite,
            offset: salto,
        };

        // Se abre y se cierra en cada llamada a propósito: el agente puede
        // estar horas conectado y no hay razón para tener agarrado el índice
        // del usuario mientras tanto.
        let library = abre_biblioteca()?;
        let capturas = library.list(&consulta).map_err(|err| err.to_string())?;
        let coincidencias = library.count_matching(&consulta).map_err(|err| err.to_string())?;
        let total = library.count().map_err(|err| err.to_string())?;

        let lista: Vec<Value> = capturas.iter().map(ficha).collect();
        let devueltas = u32::try_from(lista.len()).unwrap_or(u32::MAX);

        Ok(texto(&json!({
            "capturas": lista,
            "devueltas": devueltas,
            // Cuántas cumplen el filtro, que es lo que hace falta para paginar.
            // `total_en_la_biblioteca` es otra cosa —todo el índice— y antes
            // era lo único que se daba, con lo que una búsqueda sin resultados
            // seguía diciendo 887 y el modelo pasaba página sobre la nada.
            "coincidencias": coincidencias,
            "hay_mas": salto.saturating_add(devueltas) < coincidencias,
            "total_en_la_biblioteca": total,
        })))
    }

    /// Lee el texto de una captura con el OCR de Windows.
    fn extraer_texto(&self, argumentos: &Value) -> Result<Vec<Value>, String> {
        let argumentos = comprueba("extraer_texto", argumentos, FORMA_EXTRAER)?;

        if !snat_ocr::is_available() {
            return Err("el reconocimiento de texto de Windows no está disponible en este equipo"
                .to_owned());
        }

        let ruta = self.ruta_de(argumentos)?;
        let shot = Screenshot::from_file(&ruta, CaptureSource::Imported)
            .map_err(|_| no_se_pudo_leer(&ruta))?;

        let leido = snat_ocr::recognize(shot.image()).map_err(|err| err.to_string())?;

        Ok(texto(&json!({
            "ruta": ruta,
            "idioma": leido.language,
            "texto": leido.text,
        })))
    }

    /// El fragmento de código guardado con una imagen, si lo tiene.
    fn leer_fragmento(&self, argumentos: &Value) -> Result<Vec<Value>, String> {
        let argumentos = comprueba("leer_fragmento", argumentos, FORMA_LEER_FRAGMENTO)?;
        let id = entero(argumentos, "captura")?
            .ok_or("hace falta «captura»: el identificador de la imagen en la biblioteca")?;

        let library = abre_biblioteca()?;
        let capture = library
            .get(i64::from(id))
            .map_err(|err| format!("la captura {id} no está en la biblioteca: {err}"))?;

        let snippet = capture
            .snippet
            .ok_or_else(|| format!("la captura {id} no tiene fragmento de código"))?;

        let fragmento: Value = serde_json::from_str(&snippet)
            .map_err(|err| format!("el fragmento guardado no es JSON válido: {err}"))?;

        Ok(texto(&json!({
            "id": capture.id,
            "ruta": capture.path,
            "fragmento": fragmento,
        })))
    }

    /// Genera una imagen de código delegando el dibujo al WebView de Snat.
    fn generar_codigo(&self, argumentos: &Value) -> Result<Vec<Value>, String> {
        let argumentos = comprueba("generar_codigo", argumentos, FORMA_GENERAR)?;

        let codigo = cadena_literal(argumentos, "codigo")?
            .ok_or("hace falta «codigo»: el texto del bloque de código")?;

        let limite = entero(argumentos, "limite_caracteres")?
            .map(|v| v as usize)
            .unwrap_or(LIMITE_CARACTERES as usize);
        let largo = codigo.chars().count();
        if limite > 0 && largo > limite {
            return Err(format!(
                "el código tiene {largo} caracteres y el límite es {limite}; \
                 reduce el contenido o sube «limite_caracteres» (0 = sin límite)",
            ));
        }

        // `logico` da `false` si falta, y aquí el valor por defecto es `true`;
        // el tipo ya lo comprobó `comprueba`.
        let redactar_auto = argumentos.get("redactar").and_then(Value::as_bool).unwrap_or(true);
        let codigo = if redactar_auto { redacta(&codigo) } else { codigo };

        // Se pasa al WebView solo lo que el agente proporcionó; `leeFragmento`
        // en TypeScript aplica los valores por defecto y el acotado.
        let mut fragmento = serde_json::Map::new();
        fragmento.insert("codigo".to_owned(), Value::String(desenvuelve(&codigo)));
        if let Some(v) = cadena(argumentos, "lenguaje")? {
            fragmento.insert("lenguaje".to_owned(), Value::String(v));
        }
        if let Some(v) = cadena(argumentos, "tema")? {
            fragmento.insert("tema".to_owned(), Value::String(v));
        }
        if let Some(v) = cadena(argumentos, "marco")? {
            fragmento.insert("marco".to_owned(), Value::String(v));
        }
        if let Some(v) = cadena(argumentos, "titulo")? {
            fragmento.insert("titulo".to_owned(), Value::String(v));
        }
        if let Some(v) = argumentos.get("numeros") {
            fragmento.insert("numeros".to_owned(), v.clone());
        }
        let cuerpo = entero(argumentos, "cuerpo")?.unwrap_or(11);
        fragmento.insert("cuerpo".to_owned(), Value::Number(cuerpo.into()));
        // Margen y sombra van siempre: si se omiten, el lector de la interfaz
        // aplicaría sus propios valores (32 y con sombra), pensados para la
        // pestaña Código y no para incrustar la imagen en un documento.
        let margen = entero(argumentos, "margen")?.unwrap_or(0);
        fragmento.insert("margen".to_owned(), Value::Number(margen.into()));
        let sombra = argumentos.get("sombra").cloned().unwrap_or(Value::Bool(false));
        fragmento.insert("sombra".to_owned(), sombra);
        let ancho_maximo = entero(argumentos, "ancho_maximo")?.unwrap_or(720);
        fragmento.insert("ancho_maximo".to_owned(), Value::Number(ancho_maximo.into()));

        let fragmento = Value::Object(fragmento);
        let devolver = logico(argumentos, "devolver_imagen")?;
        let lado = entero(argumentos, "lado_maximo")?.unwrap_or(LADO_POR_DEFECTO);
        let lado = if (16..=LADO_MAXIMO).contains(&lado) { lado } else {
            return Err(format!("«lado_maximo» tiene que estar entre 16 y {LADO_MAXIMO}, y vale {lado}"));
        };

        let puerto = lee_puerto_del_puente()?;

        let mut stream = std::net::TcpStream::connect(format!("127.0.0.1:{puerto}"))
            .map_err(|err| format!(
                "no se pudo conectar al puente de Snat en el puerto {puerto}: {err}; \
                 ¿está Snat abierta?"
            ))?;

        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(60)))
            .map_err(|err| err.to_string())?;
        stream
            .set_write_timeout(Some(std::time::Duration::from_secs(10)))
            .map_err(|err| err.to_string())?;

        let peticion = json!({"fragmento": fragmento});
        use std::io::Write as _;
        writeln!(
            stream,
            "{}",
            serde_json::to_string(&peticion).map_err(|e| e.to_string())?
        )
        .map_err(|err| format!("no se pudo enviar la petición: {err}"))?;
        stream.flush().map_err(|err| err.to_string())?;

        use std::io::BufRead;
        let mut reader = std::io::BufReader::new(stream);
        let mut respuesta_linea = String::new();
        reader
            .read_line(&mut respuesta_linea)
            .map_err(|err| format!("no se recibió respuesta del puente: {err}"))?;

        let resultado: Value = serde_json::from_str(respuesta_linea.trim())
            .map_err(|err| format!("respuesta inválida del puente: {err}"))?;

        if resultado.get("ok") != Some(&Value::Bool(true)) {
            let error = resultado
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("error desconocido del puente");
            return Err(error.to_owned());
        }

        tracing::info!("imagen de código generada por el puente MCP");

        let mut contenido = texto(&resultado);

        if devolver {
            if let Some(ruta) = resultado.get("ruta").and_then(Value::as_str) {
                let ruta = PathBuf::from(ruta);
                if ruta.is_file() {
                    let shot = Screenshot::from_file(&ruta, CaptureSource::Code)
                        .map_err(|err| format!("no se pudo leer la imagen guardada: {err}"))?;
                    contenido.push(incrustada(&shot, lado)?);
                }
            }
        }

        Ok(contenido)
    }

    /// Genera una imagen con petición y respuesta HTTP en un panel unificado.
    fn generar_http(&self, argumentos: &Value) -> Result<Vec<Value>, String> {
        let argumentos = comprueba("generar_http", argumentos, FORMA_HTTP)?;

        let peticion = cadena_literal(argumentos, "peticion")?
            .ok_or("hace falta «peticion»: el texto de la petición HTTP")?;
        let respuesta = cadena_literal(argumentos, "respuesta")?
            .ok_or("hace falta «respuesta»: el texto de la respuesta HTTP")?;

        let limite = entero(argumentos, "limite_caracteres")?
            .map(|v| v as usize)
            .unwrap_or(LIMITE_CARACTERES as usize);
        let largo_peticion = peticion.chars().count();
        let largo_respuesta = respuesta.chars().count();
        let total = largo_peticion + largo_respuesta;
        if limite > 0 && total > limite {
            return Err(format!(
                "petición ({largo_peticion} chars) + respuesta ({largo_respuesta} chars) = \
                 {total} total; el límite es {limite}. Reduce el contenido, usa \
                 {{{{keep}}}}…{{{{/keep}}}} para proteger secciones, o sube \
                 «limite_caracteres» (0 = sin límite)",
            ));
        }

        // `logico` da `false` si falta, y aquí el valor por defecto es `true`;
        // el tipo ya lo comprobó `comprueba`.
        let redactar_auto = argumentos.get("redactar").and_then(Value::as_bool).unwrap_or(true);
        let peticion = if redactar_auto { redacta(&peticion) } else { peticion };
        let respuesta = if redactar_auto { redacta(&respuesta) } else { respuesta };

        let mut vista = serde_json::Map::new();
        vista.insert("peticion".to_owned(), Value::String(desenvuelve(&peticion)));
        vista.insert("respuesta".to_owned(), Value::String(desenvuelve(&respuesta)));
        if let Some(v) = cadena(argumentos, "lenguaje")? {
            vista.insert("lenguaje".to_owned(), Value::String(v));
        }
        if let Some(v) = cadena(argumentos, "tema")? {
            vista.insert("tema".to_owned(), Value::String(v));
        }
        if let Some(v) = cadena(argumentos, "marco")? {
            vista.insert("marco".to_owned(), Value::String(v));
        }
        if let Some(v) = cadena(argumentos, "titulo")? {
            vista.insert("titulo".to_owned(), Value::String(v));
        }
        if let Some(v) = argumentos.get("numeros") {
            vista.insert("numeros".to_owned(), v.clone());
        }
        let cuerpo = entero(argumentos, "cuerpo")?.unwrap_or(11);
        vista.insert("cuerpo".to_owned(), Value::Number(cuerpo.into()));
        let margen = entero(argumentos, "margen")?.unwrap_or(0);
        vista.insert("margen".to_owned(), Value::Number(margen.into()));
        let sombra = argumentos.get("sombra").cloned().unwrap_or(Value::Bool(false));
        vista.insert("sombra".to_owned(), sombra);
        let ancho_maximo = entero(argumentos, "ancho_maximo")?.unwrap_or(1200);
        vista.insert("ancho_maximo".to_owned(), Value::Number(ancho_maximo.into()));

        let vista = Value::Object(vista);
        let devolver = logico(argumentos, "devolver_imagen")?;
        let lado = entero(argumentos, "lado_maximo")?.unwrap_or(LADO_POR_DEFECTO);
        let lado = if (16..=LADO_MAXIMO).contains(&lado) { lado } else {
            return Err(format!("«lado_maximo» tiene que estar entre 16 y {LADO_MAXIMO}, y vale {lado}"));
        };

        let puerto = lee_puerto_del_puente()?;

        let mut stream = std::net::TcpStream::connect(format!("127.0.0.1:{puerto}"))
            .map_err(|err| format!(
                "no se pudo conectar al puente de Snat en el puerto {puerto}: {err}; \
                 ¿está Snat abierta?"
            ))?;

        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(60)))
            .map_err(|err| err.to_string())?;
        stream
            .set_write_timeout(Some(std::time::Duration::from_secs(10)))
            .map_err(|err| err.to_string())?;

        let peticion_tcp = json!({"http": vista});
        use std::io::Write as _;
        writeln!(
            stream,
            "{}",
            serde_json::to_string(&peticion_tcp).map_err(|e| e.to_string())?
        )
        .map_err(|err| format!("no se pudo enviar la petición: {err}"))?;
        stream.flush().map_err(|err| err.to_string())?;

        use std::io::BufRead;
        let mut reader = std::io::BufReader::new(stream);
        let mut respuesta_linea = String::new();
        reader
            .read_line(&mut respuesta_linea)
            .map_err(|err| format!("no se recibió respuesta del puente: {err}"))?;

        let resultado: Value = serde_json::from_str(respuesta_linea.trim())
            .map_err(|err| format!("respuesta inválida del puente: {err}"))?;

        if resultado.get("ok") != Some(&Value::Bool(true)) {
            let error = resultado
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("error desconocido del puente");
            return Err(error.to_owned());
        }

        tracing::info!("imagen HTTP generada por el puente MCP");

        let mut contenido = texto(&resultado);

        if devolver {
            if let Some(ruta) = resultado.get("ruta").and_then(Value::as_str) {
                let ruta = PathBuf::from(ruta);
                if ruta.is_file() {
                    let shot = Screenshot::from_file(&ruta, CaptureSource::Code)
                        .map_err(|err| format!("no se pudo leer la imagen guardada: {err}"))?;
                    contenido.push(incrustada(&shot, lado)?);
                }
            }
        }

        Ok(contenido)
    }

    /// De dónde sacar la imagen: una ficha de la biblioteca o una ruta suelta.
    ///
    /// La ruta suelta se acota: tiene que ser **local** —una ruta UNC haría
    /// que este proceso fuera a buscar a un servidor que elige quien llama— y
    /// de un archivo de imagen. Y el error es el mismo tanto si el archivo no
    /// existe como si existe y no es una imagen, para que la herramienta no
    /// sirva para preguntar qué archivos hay en el disco.
    fn ruta_de(&self, argumentos: &Map<String, Value>) -> Result<PathBuf, String> {
        if let Some(id) = entero(argumentos, "captura")? {
            let library = abre_biblioteca()?;
            let capture = library
                .get(i64::from(id))
                .map_err(|err| format!("la captura {id} no está en la biblioteca: {err}"))?;

            return Ok(capture.path);
        }

        if let Some(ruta) = cadena(argumentos, "ruta")? {
            let ruta = PathBuf::from(ruta);
            if es_unc(&ruta) {
                return Err(
                    "«ruta» tiene que ser una ruta local; no se leen rutas de red".to_owned()
                );
            }
            if !es_imagen(&ruta) || !ruta.is_file() {
                return Err(no_se_pudo_leer(&ruta));
            }
            return Ok(ruta);
        }

        Err("hace falta «captura» (id de la biblioteca) o «ruta» (un archivo de imagen)".to_owned())
    }
}

impl Catalogo for Herramientas {
    fn lista(&self) -> Vec<Value> {
        // `readOnlyHint` dice si la herramienta cambia algo del entorno. Todas
        // son de lectura menos `capturar`, que deja un archivo; ninguna borra
        // ni sustituye nada, por eso `destructiveHint` va en falso en todas.
        let solo_lectura = json!({
            "readOnlyHint": true,
            "destructiveHint": false,
            "idempotentHint": true,
            "openWorldHint": false,
        });

        vec![
            json!({
                "name": "listar_monitores",
                "title": "Listar monitores",
                "description": "Los monitores conectados, con su identificador, su tamaño y cuál \
                                es el primario. El identificador es lo que pide «capturar» con \
                                «que»: «monitor».",
                "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
                "annotations": solo_lectura,
            }),
            json!({
                "name": "listar_ventanas",
                "title": "Listar ventanas",
                "description": "Las ventanas visibles, de la de delante a la de detrás, con su \
                                aplicación y su título. El identificador es lo que pide \
                                «capturar» con «que»: «ventana».",
                "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
                "annotations": solo_lectura,
            }),
            json!({
                "name": "capturar",
                "title": "Capturar la pantalla",
                "description": "Hace una captura y la guarda en la carpeta de capturas del \
                                usuario, con su plantilla de nombre y su formato. Devuelve la \
                                ruta del archivo; con «devolver_imagen» también la imagen, \
                                reducida y en PNG, dentro de la respuesta. No modifica la \
                                biblioteca de Snat: la captura no sale en «buscar_capturas» \
                                hasta que Snat escanee la carpeta. Ve lo que haya en pantalla: \
                                captura solo cuando el usuario lo pida.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "que": {
                            "type": "string",
                            "enum": ["pantalla", "escritorio", "monitor", "ventana", "region"],
                            "default": "pantalla",
                            "description": "pantalla: el monitor primario. escritorio: todos los \
                                            monitores en una imagen. monitor: el que diga \
                                            «monitor». ventana: la que diga «ventana». region: \
                                            la zona que diga «region».",
                        },
                        "monitor": {
                            "type": "integer", "minimum": 0,
                            "description": "Identificador del monitor, de «listar_monitores». \
                                            Obligatorio con «que»: «monitor».",
                        },
                        "ventana": {
                            "type": "integer", "minimum": 0,
                            "description": "Identificador de la ventana, de «listar_ventanas». \
                                            Obligatorio con «que»: «ventana».",
                        },
                        "region": {
                            "type": "object",
                            "description": "Zona del escritorio virtual, en píxeles físicos. \
                                            Obligatoria con «que»: «region». Las coordenadas \
                                            pueden ser negativas si hay un monitor a la \
                                            izquierda o encima del primario.",
                            "properties": {
                                "x": { "type": "integer", "description": "Borde izquierdo." },
                                "y": { "type": "integer", "description": "Borde superior." },
                                "ancho": { "type": "integer", "minimum": 1, "description": "Anchura en píxeles." },
                                "alto": { "type": "integer", "minimum": 1, "description": "Altura en píxeles." },
                            },
                            "required": ["x", "y", "ancho", "alto"],
                            "additionalProperties": false,
                        },
                        "devolver_imagen": {
                            "type": "boolean",
                            "default": false,
                            "description": "Devuelve además la imagen en la respuesta, para poder \
                                            mirarla. Pesa; por defecto no.",
                        },
                        "lado_maximo": {
                            "type": "integer", "minimum": 16, "maximum": LADO_MAXIMO,
                            "default": LADO_POR_DEFECTO,
                            "description": "Lado mayor, en píxeles, de la imagen incrustada; el \
                                            archivo en disco va siempre a tamaño real.",
                        },
                        "ancho_maximo": {
                            "type": "integer", "minimum": 16, "maximum": LADO_MAXIMO,
                            "description": "Nombre antiguo de «lado_maximo»; vale lo mismo.",
                        },
                    },
                    "additionalProperties": false,
                },
                "annotations": {
                    "readOnlyHint": false,
                    "destructiveHint": false,
                    "idempotentHint": false,
                    "openWorldHint": false,
                },
            }),
            json!({
                "name": "listar_espacios",
                "title": "Listar espacios de trabajo",
                "description": "Los espacios de trabajo de la biblioteca de Snat, con cuántas \
                                capturas tiene cada uno y cuál está activo: en el activo es \
                                donde caen las capturas que haga el usuario ahora. Solo lee.",
                "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
                "annotations": solo_lectura,
            }),
            json!({
                "name": "buscar_capturas",
                "title": "Buscar en la biblioteca",
                "description": "Busca en la biblioteca de Snat: por texto —que mira también lo \
                                reconocido por OCR—, por etiqueta, por espacio de trabajo, \
                                por rango de fechas o solo las favoritas. Devuelve las más \
                                recientes primero, con «coincidencias» (cuántas cumplen el \
                                filtro) y «hay_mas» para paginar con «salto». Solo lee. Los \
                                espacios y cuál está activo los da «listar_espacios».",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "texto": {
                            "type": "string",
                            "description": "Subcadena, sin distinguir mayúsculas, que se busca en \
                                            la ruta, el origen y el texto reconocido.",
                        },
                        "etiqueta": {
                            "type": "string",
                            "description": "Solo las capturas con esta etiqueta, por su nombre exacto.",
                        },
                        "espacio": {
                            "type": "integer", "minimum": 0,
                            "description": "Identificador del espacio de trabajo, de \
                                            «listar_espacios»; solo sus capturas.",
                        },
                        "sin_espacio": {
                            "type": "boolean", "default": false,
                            "description": "Solo las capturas que no están en ningún espacio. \
                                            Manda sobre «espacio».",
                        },
                        "solo_favoritas": {
                            "type": "boolean", "default": false,
                            "description": "Solo las marcadas como favoritas.",
                        },
                        "desde": {
                            "type": "string", "format": "date-time",
                            "description": "Solo capturas tomadas desde este instante, incluido. \
                                            RFC 3339, por ejemplo 2026-11-21T00:00:00-05:00.",
                        },
                        "hasta": {
                            "type": "string", "format": "date-time",
                            "description": "Solo capturas tomadas antes de este instante, \
                                            excluido. RFC 3339.",
                        },
                        "limite": {
                            "type": "integer", "minimum": 1, "maximum": LIMITE_MAXIMO,
                            "default": LIMITE_POR_DEFECTO,
                            "description": "Cuántas devolver como mucho.",
                        },
                        "salto": {
                            "type": "integer", "minimum": 0, "default": 0,
                            "description": "Cuántas saltar, para paginar: la página siguiente \
                                            es «salto» + «devueltas».",
                        },
                    },
                    "additionalProperties": false,
                },
                "annotations": solo_lectura,
            }),
            json!({
                "name": "extraer_texto",
                "title": "Extraer texto",
                "description": "Lee el texto de una imagen con el reconocimiento de Windows. \
                                Acepta una captura de la biblioteca por su identificador, o \
                                un archivo de imagen local (png, jpg, bmp, webp) por su ruta. \
                                Hace falta uno de los dos.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "captura": {
                            "type": "integer", "minimum": 0,
                            "description": "Identificador en la biblioteca, de «buscar_capturas».",
                        },
                        "ruta": {
                            "type": "string",
                            "description": "Ruta local de un archivo de imagen. No se leen rutas de red.",
                        },
                    },
                    "additionalProperties": false,
                },
                "annotations": solo_lectura,
            }),
            json!({
                "name": "leer_fragmento",
                "title": "Leer el código de una imagen",
                "description": "Devuelve el fragmento de código guardado con una imagen de \
                                código: el texto, el lenguaje, el tema y los ajustes. Sirve \
                                para saber qué tiene una imagen existente. Solo lee.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "captura": {
                            "type": "integer", "minimum": 0,
                            "description": "Identificador en la biblioteca, de «buscar_capturas». \
                                            La captura tiene que ser una imagen de código \
                                            (tiene_codigo: true).",
                        },
                    },
                    "required": ["captura"],
                    "additionalProperties": false,
                },
                "annotations": solo_lectura,
            }),
            json!({
                "name": "generar_codigo",
                "title": "Generar una imagen de código",
                "description": "Genera una imagen PNG a partir de un bloque de código, con \
                                resaltado de sintaxis, marco y tema. Requiere que Snat esté \
                                abierta: el renderizado lo hace el WebView de la aplicación. \
                                La imagen se guarda en la carpeta de capturas y se anota en la \
                                biblioteca con el fragmento, así que se puede volver a editar \
                                desde Snat.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "codigo": {
                            "type": "string",
                            "description": "El código fuente a renderizar. Escribir líneas de \
                                            hasta 100 caracteres; no envolver las líneas \
                                            manualmente. Las líneas indentadas que continúen \
                                            la anterior se unen automáticamente.",
                        },
                        "lenguaje": {
                            "type": "string",
                            "enum": ["texto", "ts", "js", "rust", "python", "sql", "json",
                                     "yaml", "bash", "powershell", "html", "css", "java",
                                     "csharp", "go"],
                            "default": "ts",
                            "description": "Lenguaje para el resaltado de sintaxis.",
                        },
                        "tema": {
                            "type": "string",
                            "enum": ["noche", "dia", "tinta", "papel"],
                            "default": "noche",
                            "description": "Tema de color.",
                        },
                        "marco": {
                            "type": "string",
                            "enum": ["mac", "barra", "ninguno"],
                            "default": "mac",
                            "description": "Marco alrededor del código: botones de macOS, barra \
                                            con título, o sin marco.",
                        },
                        "titulo": {
                            "type": "string", "default": "",
                            "description": "Texto de la barra de título; vacío la deja sin texto. \
                                            Solo se ve con marco «mac» o «barra».",
                        },
                        "numeros": {
                            "type": "boolean", "default": true,
                            "description": "Numerar las líneas.",
                        },
                        "cuerpo": {
                            "type": "integer", "minimum": 11, "maximum": 32, "default": 11,
                            "description": "Tamaño de letra en píxeles. 11 es ideal para \
                                            incrustar en documentos y diapositivas; 16 para \
                                            lucirla en pantalla.",
                        },
                        "margen": {
                            "type": "integer", "minimum": 0, "maximum": 128, "default": 0,
                            "description": "Relleno alrededor del panel, en píxeles. Por \
                                            defecto 0, sin margen: lo ideal para incrustar la \
                                            imagen en diapositivas o documentos.",
                        },
                        "sombra": {
                            "type": "boolean", "default": false,
                            "description": "Sombra bajo el panel; solo se ve si el margen es \
                                            al menos 8.",
                        },
                        "ancho_maximo": {
                            "type": "integer", "minimum": 0, "maximum": 4096,
                            "default": 720,
                            "description": "Ancho máximo en píxeles lógicos. 720 produce imágenes \
                                            de 1440 px a escala HiDPI, ideales para diapositivas. \
                                            Con 0 la imagen crece con la línea más larga; \
                                            el panel limita a 60 líneas.",
                        },
                        "devolver_imagen": {
                            "type": "boolean", "default": false,
                            "description": "Devuelve además la imagen en la respuesta. Pesa; \
                                            por defecto no.",
                        },
                        "lado_maximo": {
                            "type": "integer", "minimum": 16, "maximum": LADO_MAXIMO,
                            "default": LADO_POR_DEFECTO,
                            "description": "Lado mayor de la imagen incrustada, en píxeles.",
                        },
                        "redactar": {
                            "type": "boolean", "default": true,
                            "description": "Redacta automáticamente tokens JWT, cadenas base64 y \
                                            claves API largas. Para proteger secciones que no se \
                                            deben redactar, envuélvelas en {{keep}}…{{/keep}} en \
                                            el texto. Con false se desactiva toda redacción.",
                        },
                        "limite_caracteres": {
                            "type": "integer", "minimum": 0, "maximum": 100000,
                            "default": LIMITE_CARACTERES,
                            "description": "Máximo de caracteres del código. Si se supera, la \
                                            herramienta devuelve un error con el conteo exacto en \
                                            vez de generar una imagen ilegible. Con 0 no hay límite.",
                        },
                    },
                    "required": ["codigo"],
                    "additionalProperties": false,
                },
                "annotations": {
                    "readOnlyHint": false,
                    "destructiveHint": false,
                    "idempotentHint": false,
                    "openWorldHint": false,
                },
            }),
            json!({
                "name": "generar_http",
                "title": "Generar imagen HTTP (request + response)",
                "description": "Genera una sola imagen PNG con un panel unificado al estilo \
                                Burp Suite Repeater: petición a la izquierda y respuesta a \
                                la derecha, con barra compartida y divisor vertical. Ideal \
                                para evidencias de auditorías de seguridad. Requiere que \
                                Snat esté abierta.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "peticion": {
                            "type": "string",
                            "description": "El texto de la petición HTTP (método, headers, body). \
                                            No envolver las líneas manualmente: cada header en \
                                            una sola línea, sin saltos artificiales.",
                        },
                        "respuesta": {
                            "type": "string",
                            "description": "El texto de la respuesta HTTP (status, headers, body). \
                                            No envolver las líneas manualmente: cada header en \
                                            una sola línea, sin saltos artificiales.",
                        },
                        "lenguaje": {
                            "type": "string",
                            "enum": ["http", "texto", "ts", "js", "rust", "python", "sql",
                                     "json", "yaml", "bash", "powershell", "html", "css",
                                     "java", "csharp", "go"],
                            "default": "http",
                            "description": "Lenguaje para el resaltado de sintaxis.",
                        },
                        "tema": {
                            "type": "string",
                            "enum": ["noche", "dia", "tinta", "papel"],
                            "default": "noche",
                            "description": "Tema de color.",
                        },
                        "marco": {
                            "type": "string",
                            "enum": ["mac", "barra", "ninguno"],
                            "default": "barra",
                            "description": "Marco del panel unificado.",
                        },
                        "titulo": {
                            "type": "string", "default": "",
                            "description": "Título de la barra compartida; las etiquetas \
                                            «Request» y «Response» van debajo.",
                        },
                        "numeros": {
                            "type": "boolean", "default": true,
                            "description": "Numerar las líneas.",
                        },
                        "cuerpo": {
                            "type": "integer", "minimum": 11, "maximum": 32, "default": 11,
                            "description": "Tamaño de letra en píxeles. 11 es ideal para \
                                            incrustar en documentos y diapositivas; 16 para \
                                            lucirla en pantalla.",
                        },
                        "margen": {
                            "type": "integer", "minimum": 0, "maximum": 128, "default": 0,
                            "description": "Relleno alrededor del panel unificado, en píxeles.",
                        },
                        "sombra": {
                            "type": "boolean", "default": false,
                            "description": "Sombra bajo el panel.",
                        },
                        "ancho_maximo": {
                            "type": "integer", "minimum": 0, "maximum": 4096,
                            "default": 1200,
                            "description": "Ancho máximo en píxeles lógicos. 1200 produce dos \
                                            mitades de ~600 px con ~90 columnas cada una, \
                                            ideal para cabeceras HTTP en diapositivas. \
                                            Con 0 la imagen crece con la línea más larga; \
                                            el panel limita a 40 líneas por mitad.",
                        },
                        "devolver_imagen": {
                            "type": "boolean", "default": false,
                            "description": "Devuelve además la imagen en la respuesta.",
                        },
                        "lado_maximo": {
                            "type": "integer", "minimum": 16, "maximum": LADO_MAXIMO,
                            "default": LADO_POR_DEFECTO,
                            "description": "Lado mayor de la imagen incrustada, en píxeles.",
                        },
                        "redactar": {
                            "type": "boolean", "default": true,
                            "description": "Redacta automáticamente tokens JWT, cadenas base64 y \
                                            claves API largas. Para proteger secciones que no se \
                                            deben redactar, envuélvelas en {{keep}}…{{/keep}} en \
                                            el texto. Con false se desactiva toda redacción.",
                        },
                        "limite_caracteres": {
                            "type": "integer", "minimum": 0, "maximum": 100000,
                            "default": LIMITE_CARACTERES,
                            "description": "Máximo de caracteres de petición + respuesta sumadas. \
                                            Si se supera, la herramienta devuelve un error con el \
                                            conteo exacto en vez de generar una imagen ilegible. \
                                            Con 0 no hay límite.",
                        },
                    },
                    "required": ["peticion", "respuesta"],
                    "additionalProperties": false,
                },
                "annotations": {
                    "readOnlyHint": false,
                    "destructiveHint": false,
                    "idempotentHint": false,
                    "openWorldHint": false,
                },
            }),
        ]
    }

    fn llama(&self, nombre: &str, argumentos: &Value) -> Result<Vec<Value>, String> {
        match nombre {
            "listar_monitores" => self.monitores(),
            "listar_ventanas" => self.ventanas(),
            "capturar" => self.capturar(argumentos),
            "listar_espacios" => self.espacios(),
            "buscar_capturas" => self.buscar(argumentos),
            "extraer_texto" => self.extraer_texto(argumentos),
            "leer_fragmento" => self.leer_fragmento(argumentos),
            "generar_codigo" => self.generar_codigo(argumentos),
            "generar_http" => self.generar_http(argumentos),
            otro => Err(format!("no existe ninguna herramienta llamada «{otro}»")),
        }
    }
}

/// Lee el puerto del puente TCP de Snat desde el archivo de descubrimiento.
fn lee_puerto_del_puente() -> Result<u16, String> {
    let archivo = snat_core::paths::config_dir()
        .map_err(|err| format!("no se encontró la configuración de Snat: {err}"))?
        .join("puente.json");

    let contenido = std::fs::read_to_string(&archivo).map_err(|_| {
        "Snat no está abierta o no tiene el puente activo; abre Snat para generar imágenes \
         de código"
            .to_owned()
    })?;

    let puente: Value =
        serde_json::from_str(&contenido).map_err(|_| "el archivo del puente no es válido")?;

    puente
        .get("puerto")
        .and_then(Value::as_u64)
        .and_then(|n| u16::try_from(n).ok())
        .ok_or_else(|| "el archivo del puente no tiene un puerto válido".to_owned())
}

/// Abre la biblioteca en solo lectura, o dice por qué no.
fn abre_biblioteca() -> Result<Library, String> {
    Library::open_default_read_only().map_err(|err| {
        format!("no se pudo leer la biblioteca de Snat: {err}; ¿has abierto Snat alguna vez?")
    })
}

/// Comprueba que los argumentos sean un objeto con solo lo que la herramienta admite.
///
/// Devuelve el objeto para que lo demás no tenga que volver a preguntar qué es.
/// Lo que se rechaza, y por qué cada cosa:
///
/// - **No es un objeto.** Era lo que dejaba capturar con `"arguments": "cadena"`:
///   se tomaba como `{}` y `que` caía a «pantalla».
/// - **Una propiedad que no existe.** Casi siempre es un nombre mal escrito
///   —`limit` por `limite`— y aceptarla en silencio es hacer lo contrario de
///   lo que se pidió sin decirlo.
/// - **Un tipo que no es el suyo.** `"limite": "20"` o `"que": 123`.
fn comprueba<'a>(
    herramienta: &str,
    argumentos: &'a Value,
    forma: Forma,
) -> Result<&'a Map<String, Value>, String> {
    let Some(objeto) = argumentos.as_object() else {
        return Err(format!(
            "los argumentos de «{herramienta}» tienen que ser un objeto JSON, no {}",
            nombre_del_tipo(argumentos)
        ));
    };

    for (clave, valor) in objeto {
        let Some((_, tipo)) = forma.iter().find(|(nombre, _)| nombre == clave) else {
            let validos: Vec<&str> = forma.iter().map(|(nombre, _)| *nombre).collect();
            return Err(format!(
                "«{clave}» no es un argumento de «{herramienta}»; valen: {}",
                validos.join(", ")
            ));
        };

        let encaja = match tipo {
            Tipo::Entero => valor.as_u64().is_some_and(|n| u32::try_from(n).is_ok()),
            Tipo::Cadena => valor.is_string(),
            Tipo::Logico => valor.is_boolean(),
            Tipo::Objeto => valor.is_object(),
        };
        if !encaja {
            return Err(format!(
                "«{clave}» tiene que ser {}, y llegó {}",
                describe(*tipo),
                nombre_del_tipo(valor)
            ));
        }
    }

    Ok(objeto)
}

/// Cómo se llama un tipo en un mensaje para el agente.
fn describe(tipo: Tipo) -> &'static str {
    match tipo {
        Tipo::Entero => "un entero de 0 en adelante",
        Tipo::Cadena => "una cadena",
        Tipo::Logico => "true o false",
        Tipo::Objeto => "un objeto",
    }
}

/// Qué es un valor JSON, dicho en una palabra.
fn nombre_del_tipo(valor: &Value) -> &'static str {
    match valor {
        Value::Null => "null",
        Value::Bool(_) => "un booleano",
        Value::Number(n) if n.is_u64() => "un entero",
        Value::Number(_) => "un número que no es un entero de 0 en adelante",
        Value::String(_) => "una cadena",
        Value::Array(_) => "una lista",
        Value::Object(_) => "un objeto",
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

/// El lado mayor pedido para la imagen incrustada, o el de fábrica.
///
/// `lado_maximo` es el nombre bueno; `ancho_maximo` se admite porque fue el
/// primero y está en configuraciones ajenas. Si vienen los dos, manda el bueno.
fn lado_pedido(argumentos: &Map<String, Value>) -> Result<u32, String> {
    let lado = match entero(argumentos, "lado_maximo")? {
        Some(lado) => Some(lado),
        None => entero(argumentos, "ancho_maximo")?,
    };
    match lado {
        None => Ok(LADO_POR_DEFECTO),
        Some(lado) if (16..=LADO_MAXIMO).contains(&lado) => Ok(lado),
        Some(lado) => {
            Err(format!("«lado_maximo» tiene que estar entre 16 y {LADO_MAXIMO}, y vale {lado}"))
        }
    }
}

/// La imagen de la captura, reducida y en base64, como contenido de MCP.
fn incrustada(shot: &Screenshot, lado: u32) -> Result<Value, String> {
    // PNG siempre, aunque el usuario guarde en JPEG: lo que viaja aquí lo mira
    // un modelo, y en una interfaz lo que importa es que el texto se lea.
    let reducida = shot.thumbnail(lado);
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
        "espacio": capture.workspace,
    })
}

/// Una caja en la forma que se devuelve: nombres en castellano y planos.
fn caja(rect: Rect) -> Value {
    json!({ "x": rect.x, "y": rect.y, "ancho": rect.width, "alto": rect.height })
}

/// La región de `capturar`, comprobada.
fn region(argumentos: &Map<String, Value>) -> Result<Rect, String> {
    let region = argumentos
        .get("region")
        .ok_or("con «que»: «region» hace falta «region»: {x, y, ancho, alto}")?;

    // `x` e `y` pueden ser negativos: la forma solo fija los nombres, y los
    // signos se miran aquí.
    let Some(objeto) = region.as_object() else {
        return Err("«region» tiene que ser un objeto {x, y, ancho, alto}".to_owned());
    };
    for clave in objeto.keys() {
        if !FORMA_REGION.iter().any(|(nombre, _)| nombre == clave) {
            return Err(format!("«{clave}» no va en «region»; valen x, y, ancho y alto"));
        }
    }

    let leer = |nombre: &str| objeto.get(nombre).and_then(Value::as_i64);
    let (Some(x), Some(y), Some(ancho), Some(alto)) =
        (leer("x"), leer("y"), leer("ancho"), leer("alto"))
    else {
        return Err("la región necesita x, y, ancho y alto, los cuatro enteros".to_owned());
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

/// Un entero de los argumentos, si está.
///
/// El tipo ya lo comprobó [`comprueba`]; esto solo lo lee. Aun así devuelve un
/// error y no un `None` si algo no encaja, para que un uso fuera de ese orden
/// no vuelva a tragarse un valor malo.
fn entero(argumentos: &Map<String, Value>, nombre: &str) -> Result<Option<u32>, String> {
    match argumentos.get(nombre) {
        None => Ok(None),
        Some(valor) => valor
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| format!("«{nombre}» tiene que ser un entero de 0 en adelante")),
    }
}

/// Una cadena no vacía de los argumentos.
///
/// Vacía cuenta como ausente: un cliente que rellena los huecos con `""` no
/// debería acabar buscando por la cadena vacía.
fn cadena(argumentos: &Map<String, Value>, nombre: &str) -> Result<Option<String>, String> {
    match argumentos.get(nombre) {
        None => Ok(None),
        Some(Value::String(texto)) => {
            let texto = texto.trim();
            Ok(if texto.is_empty() { None } else { Some(texto.to_owned()) })
        }
        Some(_) => Err(format!("«{nombre}» tiene que ser una cadena")),
    }
}

/// Una cadena tal cual de los argumentos, sin recortar.
///
/// Para el código fuente, donde los espacios del principio son la sangría.
fn cadena_literal(argumentos: &Map<String, Value>, nombre: &str) -> Result<Option<String>, String> {
    match argumentos.get(nombre) {
        None => Ok(None),
        Some(Value::String(texto)) => Ok(if texto.is_empty() { None } else { Some(texto.clone()) }),
        Some(_) => Err(format!("«{nombre}» tiene que ser una cadena")),
    }
}

/// Un booleano de los argumentos; ausente es `false`.
fn logico(argumentos: &Map<String, Value>, nombre: &str) -> Result<bool, String> {
    match argumentos.get(nombre) {
        None => Ok(false),
        Some(Value::Bool(valor)) => Ok(*valor),
        Some(_) => Err(format!("«{nombre}» tiene que ser true o false")),
    }
}

/// Un instante en RFC 3339, comprobado aquí y no dejado pasar.
///
/// La biblioteca ignora una fecha ilegible —ahí es lo correcto: un filtro roto
/// de la interfaz no debe vaciar la galería—, pero aquí quien escribe la fecha
/// es un programa, y que «ayer» devuelva la biblioteca entera sin avisar es
/// justo lo que un agente no puede detectar.
fn instante(argumentos: &Map<String, Value>, nombre: &str) -> Result<Option<String>, String> {
    let Some(texto) = cadena(argumentos, nombre)? else { return Ok(None) };
    chrono::DateTime::parse_from_rfc3339(&texto).map_err(|err| {
        format!(
            "«{nombre}» tiene que ser un instante RFC 3339, como 2026-11-21T00:00:00-05:00; \
             «{texto}» no lo es ({err})"
        )
    })?;
    Ok(Some(texto))
}

/// `true` si la ruta apunta a un recurso de red (`\\servidor\...` o `//servidor/...`).
fn es_unc(ruta: &Path) -> bool {
    let texto = ruta.to_string_lossy();
    texto.starts_with(r"\\") || texto.starts_with("//")
}

/// `true` si la extensión es de una imagen que sabemos leer.
fn es_imagen(ruta: &Path) -> bool {
    ruta.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .is_some_and(|ext| matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "webp"))
}

/// El error único para una ruta que no se puede usar, exista o no.
fn no_se_pudo_leer(ruta: &Path) -> String {
    format!("no se pudo leer {} como imagen", ruta.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn herramientas() -> Herramientas {
        Herramientas { config: Config::with_defaults() }
    }

    #[test]
    fn el_catalogo_tiene_las_nueve_y_todas_con_esquema() {
        let lista = herramientas().lista();
        let nombres: Vec<&str> = lista.iter().filter_map(|t| t["name"].as_str()).collect();

        assert_eq!(
            nombres,
            vec![
                "listar_monitores",
                "listar_ventanas",
                "capturar",
                "listar_espacios",
                "buscar_capturas",
                "extraer_texto",
                "leer_fragmento",
                "generar_codigo",
                "generar_http",
            ]
        );

        for herramienta in &lista {
            assert!(herramienta["description"].is_string(), "{herramienta} sin descripción");
            assert!(herramienta["title"].is_string(), "{herramienta} sin título");
            assert_eq!(herramienta["inputSchema"]["type"], "object", "{herramienta} sin esquema");
            assert_eq!(
                herramienta["inputSchema"]["additionalProperties"], false,
                "{herramienta} no cierra sus propiedades"
            );
            assert!(
                herramienta["annotations"]["readOnlyHint"].is_boolean(),
                "{herramienta} sin annotations"
            );
        }
    }

    #[test]
    fn solo_capturar_y_generar_dejan_de_ser_de_lectura() {
        let escribe = ["capturar", "generar_codigo", "generar_http"];
        for herramienta in herramientas().lista() {
            let nombre = herramienta["name"].as_str().unwrap();
            let lectura = herramienta["annotations"]["readOnlyHint"].as_bool().unwrap();
            assert_eq!(lectura, !escribe.contains(&nombre), "{nombre}");
            assert_eq!(herramienta["annotations"]["destructiveHint"], false, "{nombre}");
        }
    }

    #[test]
    fn cada_parametro_del_esquema_lleva_descripcion() {
        for herramienta in herramientas().lista() {
            let nombre = herramienta["name"].as_str().unwrap();
            let propiedades = herramienta["inputSchema"]["properties"].as_object().unwrap();
            for (clave, esquema) in propiedades {
                assert!(esquema["description"].is_string(), "{nombre}.{clave} sin descripción");
            }
        }
    }

    #[test]
    fn la_forma_y_el_esquema_dicen_lo_mismo() {
        // Si se añade un argumento a la forma y no al esquema, el agente no lo
        // ve; al revés, lo ve y se lo rechazamos. Las dos listas van juntas.
        let lista = herramientas().lista();
        let esquema_de = |nombre: &str| -> Vec<String> {
            lista
                .iter()
                .find(|t| t["name"] == nombre)
                .and_then(|t| t["inputSchema"]["properties"].as_object())
                .map(|p| p.keys().cloned().collect())
                .unwrap_or_default()
        };
        for (nombre, forma) in [
            ("capturar", FORMA_CAPTURAR),
            ("buscar_capturas", FORMA_BUSCAR),
            ("extraer_texto", FORMA_EXTRAER),
            ("leer_fragmento", FORMA_LEER_FRAGMENTO),
            ("generar_codigo", FORMA_GENERAR),
            ("generar_http", FORMA_HTTP),
        ] {
            let mut en_forma: Vec<String> = forma.iter().map(|(n, _)| (*n).to_owned()).collect();
            let mut en_esquema = esquema_de(nombre);
            en_forma.sort();
            en_esquema.sort();
            assert_eq!(en_forma, en_esquema, "{nombre}");
        }
    }

    #[test]
    fn redacta_lo_largo_y_respeta_lo_protegido() {
        let secreto = "Ab1".repeat(40);

        // Una cadena larga se trunca y dice cuánto medía.
        let redactado = redacta(&format!("X-Api-Key: {secreto}"));
        assert!(redactado.contains("(120 chars)"), "{redactado}");
        assert!(!redactado.contains(&secreto), "{redactado}");

        // Un JWT conserva solo el final.
        let jwt = format!("eyJ{secreto}.{secreto}.{secreto}");
        let redactado = redacta(&format!("Authorization: Bearer {jwt}"));
        assert!(redactado.contains("(JWT, "), "{redactado}");
        assert!(!redactado.contains(&jwt), "{redactado}");

        // Lo protegido pasa intacto y no se pega a la línea anterior.
        let redactado = redacta(&format!("GET / HTTP/1.1\n{{{{keep}}}}{secreto}{{{{/keep}}}}\nfin"));
        assert_eq!(redactado, format!("GET / HTTP/1.1\n{secreto}\nfin"));

        // El texto corriente, con tildes, no se toca.
        let texto = "Petición de autenticación: ¿año? ñandú\nsegunda línea\n";
        assert_eq!(redacta(texto), texto);
    }

    #[test]
    fn ninguna_herramienta_escribe_en_la_biblioteca() {
        // El acuerdo con el usuario: solo lectura y capturar. Si algún día se
        // añade una que escriba, esto se entera —y hay que cambiar también lo
        // que el servidor dice que hace, que es lo importante—.
        let escriben = [
            "etiquetar",
            "borrar",
            "guardar_edicion",
            "favorita",
            "quitar",
            "crear",
            "mover",
            "activar",
        ];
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
    fn unos_argumentos_que_no_son_un_objeto_no_capturan_nada() {
        // El hallazgo P0 de la batería externa: `"arguments": "cadena"` se
        // tomaba como `{}` y capturaba el monitor primario. Ahora es un error
        // **antes** de tocar la pantalla; se nota en que el mensaje habla del
        // tipo y no de ninguna captura.
        for malo in [json!("cadena"), json!(7), json!([1, 2]), Value::Null] {
            let error = herramientas().llama("capturar", &malo).unwrap_err();
            assert!(error.contains("objeto JSON"), "{malo}: {error}");
        }
    }

    #[test]
    fn un_argumento_desconocido_se_rechaza_diciendo_cuales_valen() {
        let error = herramientas().llama("buscar_capturas", &json!({ "limit": 5 })).unwrap_err();
        assert!(error.contains("«limit»") && error.contains("limite"), "{error}");
    }

    #[test]
    fn un_tipo_equivocado_se_rechaza_antes_de_capturar() {
        let error = herramientas().llama("capturar", &json!({ "que": 123 })).unwrap_err();
        assert!(error.contains("«que»") && error.contains("cadena"), "{error}");

        let error = herramientas().llama("capturar", &json!({ "monitor": "abc" })).unwrap_err();
        assert!(error.contains("«monitor»"), "{error}");

        let error =
            herramientas().llama("capturar", &json!({ "devolver_imagen": "sí" })).unwrap_err();
        assert!(error.contains("«devolver_imagen»"), "{error}");
    }

    #[test]
    fn los_filtros_ilegibles_de_la_busqueda_son_un_error_y_no_un_silencio() {
        // El hallazgo P1: `{"desde":"ayer","limite":-5,"espacio":"x"}` devolvía
        // veinte capturas sin filtrar. Cada uno por separado tiene que fallar,
        // y fallar antes de abrir la biblioteca —por eso vale aunque no haya
        // ninguna en la máquina de pruebas—.
        let h = herramientas();

        let error = h.llama("buscar_capturas", &json!({ "desde": "ayer" })).unwrap_err();
        assert!(error.contains("RFC 3339") && error.contains("ayer"), "{error}");

        let error = h.llama("buscar_capturas", &json!({ "limite": -5 })).unwrap_err();
        assert!(error.contains("«limite»"), "{error}");

        let error = h.llama("buscar_capturas", &json!({ "limite": 0 })).unwrap_err();
        assert!(error.contains("entre 1 y 200"), "{error}");

        let error = h.llama("buscar_capturas", &json!({ "limite": 201 })).unwrap_err();
        assert!(error.contains("entre 1 y 200"), "{error}");

        let error = h.llama("buscar_capturas", &json!({ "espacio": "x" })).unwrap_err();
        assert!(error.contains("«espacio»"), "{error}");

        let error = h.llama("buscar_capturas", &json!({ "salto": -1 })).unwrap_err();
        assert!(error.contains("«salto»"), "{error}");
    }

    #[test]
    fn una_fecha_bien_escrita_pasa_la_comprobacion() {
        let argumentos = json!({ "desde": "2026-11-21T00:00:00-05:00" });
        let valor = instante(argumentos.as_object().unwrap(), "desde").unwrap();
        assert_eq!(valor.as_deref(), Some("2026-11-21T00:00:00-05:00"));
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
    fn el_lado_de_la_imagen_incrustada_acepta_los_dos_nombres_y_acota() {
        let lado = |args: Value| lado_pedido(args.as_object().unwrap());
        assert_eq!(lado(json!({})).unwrap(), LADO_POR_DEFECTO);
        assert_eq!(lado(json!({ "lado_maximo": 800 })).unwrap(), 800);
        assert_eq!(lado(json!({ "ancho_maximo": 640 })).unwrap(), 640);
        assert_eq!(lado(json!({ "lado_maximo": 800, "ancho_maximo": 640 })).unwrap(), 800);
        assert!(lado(json!({ "lado_maximo": 8 })).is_err());
        assert!(lado(json!({ "lado_maximo": 10_000 })).is_err());
    }

    fn region_de(valor: Value) -> Result<Rect, String> {
        region(valor.as_object().unwrap())
    }

    #[test]
    fn una_region_tiene_que_traer_los_cuatro_numeros() {
        assert!(region_de(json!({})).is_err());
        assert!(region_de(json!({ "region": { "x": 0, "y": 0, "ancho": 10 } })).is_err());

        let caja =
            region_de(json!({ "region": { "x": 5, "y": 6, "ancho": 10, "alto": 20 } })).unwrap();
        assert_eq!((caja.x, caja.y, caja.width, caja.height), (5, 6, 10, 20));
    }

    #[test]
    fn una_region_con_una_clave_de_mas_se_rechaza() {
        let error =
            region_de(json!({ "region": { "x": 0, "y": 0, "ancho": 1, "alto": 1, "w": 3 } }))
                .unwrap_err();
        assert!(error.contains("«w»"), "{error}");
    }

    #[test]
    fn una_region_vacia_se_rechaza_antes_de_capturar() {
        // Capturar cero píxeles no da error en todas las rutas: más vale
        // decirlo aquí que devolver una imagen de nada.
        let error =
            region_de(json!({ "region": { "x": 0, "y": 0, "ancho": 0, "alto": 5 } })).unwrap_err();
        assert!(error.contains("0x5"), "{error}");
    }

    #[test]
    fn una_region_en_negativo_se_puede_capturar() {
        // El escritorio virtual tiene coordenadas negativas cuando hay un
        // monitor a la izquierda del primario; es un caso normal, no un error.
        let caja =
            region_de(json!({ "region": { "x": -1920, "y": -200, "ancho": 100, "alto": 100 } }))
                .unwrap();
        assert_eq!(caja.x, -1920);
    }

    #[test]
    fn extraer_texto_sin_nada_dice_las_dos_formas() {
        let error = herramientas().ruta_de(json!({}).as_object().unwrap()).unwrap_err();
        assert!(error.contains("captura") && error.contains("ruta"), "{error}");
    }

    #[test]
    fn extraer_texto_no_lee_rutas_de_red() {
        for unc in [r"\\servidor\compartida\a.png", "//servidor/compartida/a.png"] {
            let error =
                herramientas().ruta_de(json!({ "ruta": unc }).as_object().unwrap()).unwrap_err();
            assert!(error.contains("red"), "{unc}: {error}");
        }
    }

    #[test]
    fn extraer_texto_da_el_mismo_error_exista_o_no_el_archivo() {
        // Que no sirva para preguntar qué hay en el disco: un archivo que no
        // existe y uno que existe pero no es imagen suenan igual.
        let dir = tempfile::tempdir().unwrap();
        let existe = dir.path().join("notas.txt");
        std::fs::write(&existe, "hola").unwrap();
        let no_existe = dir.path().join("no-existe.txt");

        let de = |ruta: &Path| {
            herramientas()
                .ruta_de(json!({ "ruta": ruta.to_string_lossy() }).as_object().unwrap())
                .unwrap_err()
                .replace(&ruta.display().to_string(), "<ruta>")
        };
        assert_eq!(de(&existe), de(&no_existe));
    }

    #[test]
    fn una_cadena_vacia_cuenta_como_que_no_viene() {
        let de = |valor: Value| cadena(valor.as_object().unwrap(), "texto").unwrap();
        assert_eq!(de(json!({ "texto": "  " })), None);
        assert_eq!(de(json!({ "texto": " hola " })), Some("hola".to_owned()));
    }

    #[test]
    fn los_enteros_raros_no_pasan() {
        let de = |valor: Value| entero(valor.as_object().unwrap(), "n");
        assert!(de(json!({ "n": -3 })).is_err());
        assert!(de(json!({ "n": 1.5 })).is_err());
        assert!(de(json!({ "n": "7" })).is_err());
        assert_eq!(de(json!({ "n": 7 })).unwrap(), Some(7));
        assert_eq!(de(json!({})).unwrap(), None);
    }

    #[test]
    fn las_instrucciones_avisan_de_la_privacidad() {
        assert!(INSTRUCCIONES.contains("rivacidad") && INSTRUCCIONES.contains("capturar"));
    }
}
