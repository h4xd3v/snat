//! Subida de una captura para obtener un enlace (HU-28).
//!
//! # Lo que hay aquí y lo que hay en el núcleo
//!
//! Los ajustes —a dónde, con qué cabeceras, dónde queda el enlace— viven en
//! [`snat_core::UploadConfig`], porque son configuración que se guarda. Aquí está
//! lo que hace falta para hablar por HTTP: armar el formulario y sacar el enlace
//! de lo que conteste el servidor.
//!
//! Las dos piezas que de verdad pueden fallar —[`multipart`] y [`pluck`]— son
//! puras y se comprueban con datos inventados. Lo que queda es una petición.
//!
//! # Esto saca datos del equipo
//!
//! Es la única función de Snat que lo hace. De ahí que:
//!
//! - No haya ningún servicio de fábrica; hasta que el usuario configure uno, no
//!   se ofrece siquiera.
//! - La interfaz enseñe **a qué servidor** va antes de mandarlo.
//! - Las cabeceras no se escriban en el registro: ahí suele ir la clave.

use std::path::Path;

use snat_core::UploadConfig;

use crate::error::{AppError, Result};

/// Cuánto se espera al servidor antes de rendirse.
///
/// Una captura son unos megas; medio minuto es de sobra en cualquier conexión
/// que funcione, y no deja la interfaz colgada si el servidor no contesta.
const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// Separador de las partes del formulario.
///
/// Tiene que ser una cadena que no aparezca dentro del archivo. Se construye con
/// una marca larga y poco probable en lugar de con un número al azar, para que
/// la petición sea la misma cada vez y se pueda comprobar en una prueba.
const BOUNDARY: &str = "----SnatSubidaLimiteDeParte";

/// Arma el cuerpo `multipart/form-data` con la imagen dentro.
///
/// Es lo que entiende prácticamente cualquier servicio de imágenes, y lo que
/// mandaría un formulario de una página web.
#[must_use]
pub fn multipart(field: &str, filename: &str, mime: &str, bytes: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(bytes.len() + 256);

    // El nombre del archivo va entre comillas, así que unas comillas dentro
    // romperían la cabecera; se quitan en vez de escaparlas, porque ningún
    // nombre que genere Snat las lleva y un archivo elegido a mano tampoco las
    // necesita para identificarse.
    let safe = filename.replace(['"', '\r', '\n'], "");

    body.extend_from_slice(format!("--{BOUNDARY}\r\n").as_bytes());
    body.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"{field}\"; filename=\"{safe}\"\r\n")
            .as_bytes(),
    );
    body.extend_from_slice(format!("Content-Type: {mime}\r\n\r\n").as_bytes());
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());

    body
}

/// Saca el enlace de la respuesta del servidor.
///
/// `path` es una ruta de claves separadas por puntos, con índices para las
/// listas: `data.link`, `files.0.url`. Vacía si el servicio devuelve el enlace a
/// secas, sin JSON alrededor.
///
/// Devuelve `None` si la ruta no lleva a ningún sitio o lo que hay allí no es
/// texto, que es lo que pasa cuando el servicio contesta un error con forma de
/// éxito.
#[must_use]
pub fn pluck(body: &str, path: &str) -> Option<String> {
    if path.trim().is_empty() {
        // Sin ruta, la respuesta **es** el enlace. Se recorta porque muchos
        // servicios devuelven un salto de línea al final.
        let bare = body.trim();
        return (!bare.is_empty()).then(|| bare.to_owned());
    }

    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    let mut here = &json;

    for step in path.split('.').filter(|step| !step.is_empty()) {
        here = match step.parse::<usize>() {
            Ok(index) => here.get(index)?,
            Err(_) => here.get(step)?,
        };
    }

    match here {
        serde_json::Value::String(link) => Some(link.clone()),
        // Un número o un booleano donde debería haber un enlace es un error de
        // configuración, y decirlo vale más que devolver «true» al portapapeles.
        _ => None,
    }
}

/// Tipo de contenido según la extensión del archivo.
///
/// El servidor puede rechazar la subida si no cuadra con lo que espera, y
/// mandarlo todo como `application/octet-stream` hace que algunos servicios se
/// nieguen a tratarlo como imagen.
#[must_use]
pub fn mime_of(path: &Path) -> &'static str {
    match path.extension().and_then(|ext| ext.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("bmp") => "image/bmp",
        Some("gif") => "image/gif",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        Some("pdf") => "application/pdf",
        _ => "application/octet-stream",
    }
}

/// Sube el archivo y devuelve el enlace que conteste el servidor.
///
/// # Errors
///
/// Devuelve [`AppError::Upload`] si no hay servicio configurado, si el archivo
/// no se puede leer, si el servidor rechaza la subida o si su respuesta no lleva
/// el enlace donde dicen los ajustes.
pub fn send(config: &UploadConfig, file: &Path) -> Result<String> {
    if !config.is_configured() {
        return Err(AppError::Upload {
            reason: "no hay ningún servicio de subida configurado".to_owned(),
        });
    }
    config.validate()?;

    let bytes = std::fs::read(file)
        .map_err(|source| AppError::Preview { path: file.display().to_string(), source })?;

    let filename = file.file_name().map_or_else(|| "captura".into(), |name| name.to_string_lossy());
    let body = multipart(config.field.trim(), &filename, mime_of(file), &bytes);

    let agent = ureq::Agent::config_builder().timeout_global(Some(TIMEOUT)).build().new_agent();

    let mut request = agent
        .post(config.endpoint.trim())
        .header("Content-Type", &format!("multipart/form-data; boundary={BOUNDARY}"));

    for header in &config.headers {
        request = request.header(header.name.trim(), header.value.trim());
    }

    // Se anota el servidor, nunca las cabeceras: ahí va la clave del usuario.
    tracing::info!(
        servidor = config.host().unwrap_or_default(),
        bytes = bytes.len(),
        "subiendo una captura"
    );

    let mut response = request.send(&body).map_err(|err| AppError::Upload {
        reason: format!("el servidor no aceptó la subida: {err}"),
    })?;

    let text = response.body_mut().read_to_string().map_err(|err| AppError::Upload {
        reason: format!("no se pudo leer la respuesta: {err}"),
    })?;

    pluck(&text, &config.link_path)
        .ok_or_else(|| AppError::Upload { reason: link_not_found(&config.link_path, &text) })
}

/// Explica por qué no se encontró el enlace, con lo que llegó a mano.
///
/// Un «no se encontró el enlace» a secas deja al usuario sin saber si se
/// equivocó en la ruta o si el servicio contestó otra cosa; con un trozo de la
/// respuesta delante suele verse enseguida.
fn link_not_found(path: &str, body: &str) -> String {
    /// Cuánto de la respuesta se enseña.
    const PEEK: usize = 200;

    let peek: String = body.trim().chars().take(PEEK).collect();
    let ellipsis = if body.trim().chars().count() > PEEK { "…" } else { "" };

    if path.trim().is_empty() {
        format!("el servidor contestó algo que no es un enlace: «{peek}{ellipsis}»")
    } else {
        format!("no hay ningún enlace en «{path}»; el servidor contestó: «{peek}{ellipsis}»")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_formulario_lleva_el_archivo_dentro() {
        let body = multipart("image", "captura.png", "image/png", &[1, 2, 3, 4]);

        assert!(body.windows(4).any(|chunk| chunk == [1, 2, 3, 4]), "no está el archivo");
    }

    #[test]
    fn el_formulario_nombra_el_campo_que_pide_el_servicio() {
        // Cambia de un servicio a otro; mandarlo con el nombre de otro es un
        // rechazo garantizado.
        let body =
            String::from_utf8_lossy(&multipart("foto", "c.png", "image/png", &[])).to_string();

        assert!(body.contains("name=\"foto\""), "{body}");
    }

    #[test]
    fn el_formulario_abre_y_cierra_con_el_mismo_limite() {
        // Sin el cierre, el servidor se queda esperando más partes.
        let body = String::from_utf8_lossy(&multipart("f", "c.png", "image/png", &[])).to_string();

        assert!(body.starts_with(&format!("--{BOUNDARY}\r\n")));
        assert!(body.ends_with(&format!("\r\n--{BOUNDARY}--\r\n")));
    }

    #[test]
    fn unas_comillas_en_el_nombre_no_rompen_la_cabecera() {
        // Cerrarían el `filename=""` antes de tiempo y el resto del nombre se
        // leería como atributos.
        let body = String::from_utf8_lossy(&multipart("f", "mi \"captura\".png", "image/png", &[]))
            .to_string();

        assert!(body.contains("filename=\"mi captura.png\""), "{body}");
    }

    #[test]
    fn un_salto_de_linea_en_el_nombre_tampoco() {
        // Sería inyectar una cabecera entera.
        let body = String::from_utf8_lossy(&multipart("f", "a\r\nX-Malo: 1", "image/png", &[]))
            .to_string();

        assert!(!body.contains("X-Malo: 1\r\n"), "se coló una cabecera: {body}");
    }

    #[test]
    fn el_tipo_sale_de_la_extension() {
        assert_eq!(mime_of(Path::new("a.png")), "image/png");
        assert_eq!(mime_of(Path::new("a.JPG")), "image/jpeg", "la extensión en mayúsculas");
        assert_eq!(mime_of(Path::new("a.mp4")), "video/mp4");
    }

    #[test]
    fn una_extension_desconocida_no_miente() {
        assert_eq!(mime_of(Path::new("a.xyz")), "application/octet-stream");
        assert_eq!(mime_of(Path::new("sin_extension")), "application/octet-stream");
    }

    #[test]
    fn el_enlace_se_saca_de_donde_digan_los_ajustes() {
        let body = r#"{"status":200,"data":{"link":"https://i.ejemplo.com/abc.png"}}"#;

        assert_eq!(pluck(body, "data.link").as_deref(), Some("https://i.ejemplo.com/abc.png"));
    }

    #[test]
    fn una_ruta_puede_atravesar_una_lista() {
        // Hay servicios que devuelven un array aunque se suba un solo archivo.
        let body = r#"{"files":[{"url":"https://ejemplo.com/1.png"}]}"#;

        assert_eq!(pluck(body, "files.0.url").as_deref(), Some("https://ejemplo.com/1.png"));
    }

    #[test]
    fn sin_ruta_la_respuesta_es_el_enlace() {
        // Muchos servicios sencillos devuelven la URL a secas.
        assert_eq!(
            pluck("https://ejemplo.com/abc.png\n", "").as_deref(),
            Some("https://ejemplo.com/abc.png")
        );
    }

    #[test]
    fn una_ruta_que_no_lleva_a_ningun_sitio_se_nota() {
        let body = r#"{"data":{"link":"https://ejemplo.com/a.png"}}"#;

        assert!(pluck(body, "data.enlace").is_none());
        assert!(pluck(body, "otro.sitio").is_none());
    }

    #[test]
    fn lo_que_no_es_texto_no_es_un_enlace() {
        // Devolver «true» al portapapeles sería peor que decir que falló.
        let body = r#"{"ok":true,"code":200}"#;

        assert!(pluck(body, "ok").is_none());
        assert!(pluck(body, "code").is_none());
    }

    #[test]
    fn una_respuesta_que_no_es_json_con_ruta_falla_limpiamente() {
        assert!(pluck("<html>Error 500</html>", "data.link").is_none());
    }

    #[test]
    fn una_respuesta_vacia_no_es_un_enlace() {
        assert!(pluck("   ", "").is_none());
    }

    #[test]
    fn el_fallo_lleva_lo_que_contesto_el_servidor() {
        // Un «no se encontró el enlace» a secas deja al usuario sin saber si se
        // equivocó de ruta o si el servicio contestó otra cosa.
        let mensaje = link_not_found("data.link", r#"{"error":"cuota agotada"}"#);

        assert!(mensaje.contains("data.link"), "{mensaje}");
        assert!(mensaje.contains("cuota agotada"), "{mensaje}");
    }

    #[test]
    fn una_respuesta_enorme_no_se_vuelca_entera_en_el_error() {
        let mensaje = link_not_found("data.link", &"x".repeat(10_000));

        assert!(mensaje.len() < 400, "el mensaje mide {}", mensaje.len());
        assert!(mensaje.contains('…'));
    }

    #[test]
    fn sin_configurar_no_se_sube_nada() {
        // Ni se intenta la petición: es la salvaguarda de que una captura no
        // salga del equipo sin que nadie lo haya pedido.
        let fallo =
            send(&UploadConfig::default(), Path::new("no importa")).expect_err("no hay servicio");

        assert!(matches!(fallo, AppError::Upload { .. }), "salió {fallo:?}");
    }

    // --- Contra un servidor de verdad ---
    //
    // Lo que hay que comprobar es que Snat **manda lo que dice mandar** y **saca
    // el enlace de lo que le contesten**. Contra un servicio real no se puede:
    // haría falta una cuenta, dejaría basura en el servidor de alguien, y
    // fallaría el día que ese servicio cambiara.
    //
    // Así que la prueba levanta un servidor mínimo en `localhost`, mira la
    // petición que llega y contesta lo que le apetece. No sale nada del equipo y
    // no depende de la red. Son cuarenta líneas de `TcpListener` en vez de una
    // dependencia.

    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc;

    use snat_core::Header;

    /// Lo que el servidor de prueba vio llegar.
    #[derive(Debug)]
    struct Seen {
        body: Vec<u8>,
        headers: String,
    }

    impl Seen {
        /// `true` si la petición trae esa cabecera con ese valor.
        fn has_header(&self, name: &str, value: &str) -> bool {
            self.headers.lines().any(|line| {
                line.to_ascii_lowercase().starts_with(&name.to_ascii_lowercase())
                    && line.contains(value)
            })
        }

        /// El cuerpo como texto, para buscar trozos del formulario.
        fn text(&self) -> String {
            String::from_utf8_lossy(&self.body).into_owned()
        }
    }

    /// Levanta un servidor que atiende **una** petición y contesta lo indicado.
    ///
    /// Devuelve la dirección donde escucha y un canal por el que llega lo que vio.
    fn serve(status: &'static str, body: &'static str) -> (String, mpsc::Receiver<Seen>) {
        // El puerto lo elige el sistema: fijarlo haría que dos pruebas a la vez
        // chocaran, y correr las pruebas de una en una para esto sería absurdo.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tell, listen) = mpsc::channel();

        std::thread::spawn(move || {
            let Ok((stream, _)) = listener.accept() else { return };
            if let Some(seen) = handle(stream, status, body) {
                let _ = tell.send(seen);
            }
        });

        (format!("http://127.0.0.1:{port}/subir"), listen)
    }

    /// Lee una petición entera y contesta.
    fn handle(mut stream: TcpStream, status: &str, body: &str) -> Option<Seen> {
        let mut raw = Vec::new();
        let mut buffer = [0_u8; 8192];

        // Se lee hasta tener el cuerpo entero, que se sabe por `Content-Length`.
        let (headers, wanted) = loop {
            let read = stream.read(&mut buffer).ok()?;
            if read == 0 {
                return None;
            }
            raw.extend_from_slice(&buffer[..read]);

            if let Some(at) = find(&raw, b"\r\n\r\n") {
                let headers = String::from_utf8_lossy(&raw[..at]).into_owned();
                let length = headers
                    .lines()
                    .find(|line| line.to_ascii_lowercase().starts_with("content-length:"))
                    .and_then(|line| line.split(':').nth(1))
                    .and_then(|value| value.trim().parse::<usize>().ok())
                    .unwrap_or(0);

                if raw.len() >= at + 4 + length {
                    break (headers, at + 4);
                }
            }
        };

        let seen = Seen { body: raw[wanted..].to_vec(), headers };

        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).ok()?;
        stream.flush().ok()?;

        Some(seen)
    }

    /// Dónde empieza `needle` dentro de `haystack`.
    fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack.windows(needle.len()).position(|window| window == needle)
    }

    /// Escribe un archivo de prueba y devuelve su ruta.
    fn a_file(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn remote(endpoint: String, link_path: &str) -> UploadConfig {
        UploadConfig {
            endpoint,
            field: "image".to_owned(),
            headers: Vec::new(),
            link_path: link_path.to_owned(),
        }
    }

    #[test]
    fn el_enlace_llega_desde_la_respuesta() {
        let dir = tempfile::tempdir().unwrap();
        let file = a_file(&dir, "captura.png", b"\x89PNG\r\n\x1a\nfingido");
        let (endpoint, seen) =
            serve("200 OK", r#"{"status":200,"data":{"link":"http://127.0.0.1/i/abc.png"}}"#);

        let link = send(&remote(endpoint, "data.link"), &file).unwrap();

        assert_eq!(link, "http://127.0.0.1/i/abc.png");
        let seen = seen.recv().unwrap();
        assert!(seen.has_header("content-type", "multipart/form-data"), "{}", seen.headers);
    }

    #[test]
    fn el_archivo_viaja_entero_y_con_su_nombre() {
        // Si llegara truncado, el servicio guardaría una imagen rota y el enlace
        // apuntaría a ella: un fallo que no se ve hasta que alguien abre el enlace.
        let dir = tempfile::tempdir().unwrap();
        let contenido: Vec<u8> = (0..5000).map(|index| (index % 251) as u8).collect();
        let file = a_file(&dir, "grande.png", &contenido);
        let (endpoint, seen) = serve("200 OK", r#"{"url":"http://127.0.0.1/i/x.png"}"#);

        send(&remote(endpoint, "url"), &file).unwrap();

        let seen = seen.recv().unwrap();
        assert!(find(&seen.body, &contenido).is_some(), "el archivo no llegó entero");
        assert!(seen.text().contains("filename=\"grande.png\""), "{}", seen.text());
        assert!(seen.text().contains("name=\"image\""), "el campo no es el configurado");
        assert!(seen.text().contains("Content-Type: image/png"), "el tipo no es el del archivo");
    }

    #[test]
    fn las_cabeceras_del_usuario_llegan() {
        // Es lo que autentica: sin ellas, cualquier servicio con cuenta responde 401.
        let dir = tempfile::tempdir().unwrap();
        let file = a_file(&dir, "c.png", b"x");
        let (endpoint, seen) = serve("200 OK", r#"{"url":"http://127.0.0.1/i/x.png"}"#);

        let mut settings = remote(endpoint, "url");
        settings.headers =
            vec![Header { name: "Authorization".to_owned(), value: "Client-ID abc123".to_owned() }];
        send(&settings, &file).unwrap();

        let seen = seen.recv().unwrap();
        assert!(seen.has_header("authorization", "Client-ID abc123"), "{}", seen.headers);
    }

    #[test]
    fn un_servicio_que_devuelve_la_url_a_secas_tambien_vale() {
        let dir = tempfile::tempdir().unwrap();
        let file = a_file(&dir, "c.png", b"x");
        let (endpoint, _seen) = serve("200 OK", "http://127.0.0.1/i/plano.png\n");

        let link = send(&remote(endpoint, ""), &file).unwrap();

        assert_eq!(link, "http://127.0.0.1/i/plano.png", "el salto de línea se recorta");
    }

    #[test]
    fn un_error_del_servidor_se_cuenta() {
        let dir = tempfile::tempdir().unwrap();
        let file = a_file(&dir, "c.png", b"x");
        let (endpoint, _seen) = serve("401 Unauthorized", r#"{"error":"falta la clave"}"#);

        let fallo = send(&remote(endpoint, "data.link"), &file).unwrap_err();

        assert!(fallo.to_string().contains("subir"), "salió: {fallo}");
    }

    #[test]
    fn una_respuesta_sin_enlace_dice_lo_que_contesto_el_servidor() {
        // Es lo que permite arreglar la configuración sin adivinar.
        let dir = tempfile::tempdir().unwrap();
        let file = a_file(&dir, "c.png", b"x");
        let (endpoint, _seen) = serve("200 OK", r#"{"error":"cuota agotada"}"#);

        let fallo = send(&remote(endpoint, "data.link"), &file).unwrap_err();
        let mensaje = fallo.to_string();

        assert!(mensaje.contains("data.link"), "{mensaje}");
        assert!(mensaje.contains("cuota agotada"), "{mensaje}");
    }

    #[test]
    fn sin_servicio_configurado_no_se_abre_ni_una_conexion() {
        // La salvaguarda de la historia: nada sale del equipo hasta que alguien
        // configure a dónde.
        let dir = tempfile::tempdir().unwrap();
        let file = a_file(&dir, "c.png", b"x");

        let fallo = send(&UploadConfig::default(), &file).unwrap_err();

        assert!(fallo.to_string().contains("configurado"), "salió: {fallo}");
    }

    #[test]
    fn un_archivo_que_no_esta_falla_antes_de_conectar() {
        let dir = tempfile::tempdir().unwrap();
        let settings = remote("http://127.0.0.1:9/subir".to_owned(), "url");

        let fallo = send(&settings, &dir.path().join("no-existe.png")).unwrap_err();

        assert!(
            !fallo.to_string().contains("servidor"),
            "no debería haber llegado a la red: {fallo}"
        );
    }
}
