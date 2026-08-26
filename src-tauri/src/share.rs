//! Destinos a los que se puede enviar una captura (HU-27).
//!
//! # Por qué una tabla y no un `match`
//!
//! El criterio de la historia es que **añadir un destino no obligue a tocar el
//! resto**. Con un `match` por identificador, cada destino queda repartido entre
//! la lista que ve la interfaz, la rama que lo ejecuta y el texto que lo
//! describe, y añadir uno significa acordarse de los tres sitios.
//!
//! Aquí cada destino es una entrada de [`CATALOG`] con todo lo suyo dentro,
//! incluida la función que lo lleva a cabo. Añadir uno es escribir una entrada
//! más; quitar uno es borrarla. La interfaz se dibuja a partir de la tabla, así
//! que aparece y desaparece sola.
//!
//! # Casi todos son locales
//!
//! Todos menos uno funcionan sin cuenta ni credenciales, que es la otra mitad
//! del criterio de HU-27. La excepción es el enlace (HU-28), que **saca la
//! captura del equipo** y por eso:
//!
//! - No aparece en la lista mientras no haya un servicio configurado. Ver
//!   [`offered`].
//! - La interfaz dice a qué servidor va antes de mandarlo.
//!
//! Los destinos con API de terceros —Slack, Drive— siguen fuera: cada uno trae
//! su propio flujo de autorización, y eso es más que una entrada en una tabla.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};

use crate::state::AppState;

use crate::error::{AppError, Result};

/// Lo que un destino necesita para hacer su trabajo.
pub struct Errand<'a> {
    pub app: &'a AppHandle,
    /// Imagen que se envía. Siempre existe en disco.
    pub image: &'a Path,
    /// Carpeta elegida por el usuario, para los destinos que la piden.
    pub folder: Option<&'a Path>,
}

/// Un sitio al que se puede mandar una captura.
pub struct Destination {
    /// Identificador estable; es lo que viaja por IPC.
    pub id: &'static str,
    /// Nombre del botón.
    pub label: &'static str,
    /// Qué va a pasar exactamente, para el título del botón.
    pub hint: &'static str,
    /// `true` si la interfaz tiene que pedir una carpeta antes de llamar.
    ///
    /// El diálogo lo abre el frontend, que es donde ya viven los demás.
    pub needs_folder: bool,
    /// Qué hace. Devuelve lo que se le cuenta al usuario al terminar.
    send: fn(&Errand) -> Result<String>,
}

/// Los destinos disponibles, en el orden en que se ofrecen.
///
/// No todos valen siempre; ver [`offered`].
pub static CATALOG: &[Destination] = &[
    Destination {
        id: "clipboard",
        label: "Portapapeles",
        hint: "Copia la imagen para pegarla en cualquier sitio",
        needs_folder: false,
        send: to_clipboard,
    },
    Destination {
        id: "folder",
        label: "Carpeta…",
        hint: "Guarda una copia donde elijas",
        needs_folder: true,
        send: to_folder,
    },
    Destination {
        id: "open",
        label: "Abrir con…",
        hint: "Abre la imagen en la aplicación asociada",
        needs_folder: false,
        send: to_default_app,
    },
    Destination {
        id: "explorer",
        label: "Explorador",
        hint: "Muestra el archivo en su carpeta",
        needs_folder: false,
        send: to_explorer,
    },
    Destination {
        id: "mail",
        label: "Correo",
        hint: "Abre un mensaje nuevo con la imagen ya copiada, lista para pegar",
        needs_folder: false,
        send: to_mail,
    },
    Destination {
        id: "link",
        label: "Enlace",
        hint: "Sube la captura al servicio que hayas configurado y copia el enlace",
        needs_folder: false,
        send: to_link,
    },
];

/// Busca un destino por su identificador.
#[must_use]
pub fn find(id: &str) -> Option<&'static Destination> {
    CATALOG.iter().find(|destination| destination.id == id)
}

/// Manda la captura al destino indicado.
///
/// # Errors
///
/// Devuelve [`AppError::UnknownDestination`] si el identificador no existe, y lo
/// que falle el destino en otro caso.
pub fn send(id: &str, errand: &Errand) -> Result<String> {
    let destination = find(id).ok_or_else(|| AppError::UnknownDestination { id: id.to_owned() })?;

    if destination.needs_folder && errand.folder.is_none() {
        return Err(AppError::UnknownDestination {
            id: format!("{id} (falta la carpeta de destino)"),
        });
    }

    let message = (destination.send)(errand)?;
    tracing::info!(destination = id, "captura enviada");
    Ok(message)
}

// --- Los destinos ---

/// Los destinos que tienen sentido ofrecer ahora mismo.
///
/// El enlace (HU-28) solo aparece si hay un servicio configurado. Es la
/// salvaguarda que hace que una captura no pueda salir del equipo por un clic
/// distraído: si no hay a dónde subirla, el botón no existe.
#[must_use]
pub fn offered(app: &AppHandle) -> Vec<&'static Destination> {
    let configured = app.state::<AppState>().config().upload.is_configured();

    CATALOG.iter().filter(|destination| is_offered(destination, configured)).collect()
}

/// Si un destino se ofrece, dado si hay servicio de subida configurado.
///
/// La decisión va aparte para poder comprobarla: es lo que impide que una
/// captura salga del equipo por un clic distraído, y eso merece una prueba que
/// no dependa de levantar media aplicación.
#[must_use]
fn is_offered(destination: &Destination, upload_configured: bool) -> bool {
    destination.id != "link" || upload_configured
}

fn to_link(errand: &Errand) -> Result<String> {
    let config = errand.app.state::<AppState>().config().upload;
    let link = crate::upload::send(&config, errand.image)?;

    // Copiarlo es el objeto de la historia: lo que se quiere de un enlace es
    // pegarlo en algún sitio, no leerlo en un aviso.
    snat_capture::copy_text(&link)?;

    Ok(format!("Enlace copiado: {link}"))
}

fn to_clipboard(errand: &Errand) -> Result<String> {
    let shot =
        snat_capture::Screenshot::from_file(errand.image, snat_capture::CaptureSource::Region)?;
    snat_capture::copy_image(&shot)?;

    Ok("Copiada al portapapeles.".to_owned())
}

fn to_folder(errand: &Errand) -> Result<String> {
    let folder = errand.folder.ok_or_else(|| AppError::UnknownDestination {
        id: "folder (falta la carpeta de destino)".to_owned(),
    })?;

    let name = errand.image.file_name().unwrap_or_else(|| "captura.png".as_ref());
    let target = free_name(&folder.join(name));

    std::fs::copy(errand.image, &target)
        .map_err(|source| AppError::Preview { path: target.display().to_string(), source })?;

    Ok(format!("Guardada en {}.", target.display()))
}

fn to_default_app(errand: &Errand) -> Result<String> {
    use tauri_plugin_opener::OpenerExt as _;

    errand.app.opener().open_path(errand.image.to_string_lossy(), None::<&str>).map_err(|err| {
        AppError::Opener { path: errand.image.display().to_string(), reason: err.to_string() }
    })?;

    Ok("Abierta en la aplicación asociada.".to_owned())
}

fn to_explorer(errand: &Errand) -> Result<String> {
    use tauri_plugin_opener::OpenerExt as _;

    errand.app.opener().reveal_item_in_dir(errand.image).map_err(|err| AppError::Opener {
        path: errand.image.display().to_string(),
        reason: err.to_string(),
    })?;

    Ok("Mostrada en el Explorador.".to_owned())
}

/// Abre un mensaje nuevo y deja la imagen en el portapapeles.
///
/// `mailto:` **no puede adjuntar archivos**: el esquema no lo contempla y los
/// clientes que lo aceptaban dejaron de hacerlo porque era un agujero de
/// seguridad. Así que se hace lo único honesto: se copia la imagen para que el
/// usuario la pegue en el mensaje, y se le dice.
fn to_mail(errand: &Errand) -> Result<String> {
    use tauri_plugin_opener::OpenerExt as _;

    let copied = to_clipboard(errand).is_ok();

    let asunto = "Captura de pantalla";
    let cuerpo = if copied {
        "La imagen está en el portapapeles: pégala aquí con Ctrl+V."
    } else {
        "No se pudo copiar la imagen al portapapeles; adjúntala desde su carpeta."
    };

    let url = format!("mailto:?subject={}&body={}", encode(asunto), encode(cuerpo));
    errand
        .app
        .opener()
        .open_url(&url, None::<&str>)
        .map_err(|err| AppError::Opener { path: url, reason: err.to_string() })?;

    Ok(if copied {
        "Mensaje abierto; la imagen está en el portapapeles, pégala con Ctrl+V.".to_owned()
    } else {
        "Mensaje abierto, pero la imagen no se pudo copiar: adjúntala a mano.".to_owned()
    })
}

// --- Ayudas ---

/// Una ruta libre a partir de la pedida, añadiendo un número si hace falta.
///
/// Copiar encima de un archivo que ya estaba sería destruir algo que el usuario
/// no ha dicho de tirar.
fn free_name(wanted: &Path) -> PathBuf {
    if !wanted.exists() {
        return wanted.to_path_buf();
    }

    let stem = wanted.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let extension = wanted.extension().map(|value| value.to_string_lossy().into_owned());
    let folder = wanted.parent().unwrap_or_else(|| Path::new("."));

    for number in 2..1000 {
        let name = match &extension {
            Some(extension) => format!("{stem} ({number}).{extension}"),
            None => format!("{stem} ({number})"),
        };

        let candidate = folder.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }

    wanted.to_path_buf()
}

/// Codifica un texto para meterlo en una URL `mailto:`.
///
/// No se usa una dependencia para esto: son dos reglas y traerse un crate por
/// ellas es más código que escribirlas.
fn encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());

    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }

    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_destination_has_a_distinct_identifier() {
        // El identificador es lo que viaja por IPC; repetirlo haría que un botón
        // ejecutara otro destino.
        let mut ids: Vec<&str> = CATALOG.iter().map(|destination| destination.id).collect();
        ids.sort_unstable();
        let total = ids.len();
        ids.dedup();

        assert_eq!(ids.len(), total);
    }

    #[test]
    fn every_destination_explains_itself() {
        // La tabla es también lo que se enseña; una entrada sin texto saldría
        // como un botón en blanco.
        for destination in CATALOG {
            assert!(!destination.label.is_empty(), "{} sin etiqueta", destination.id);
            assert!(!destination.hint.is_empty(), "{} sin descripción", destination.id);
        }
    }

    #[test]
    fn only_the_folder_destination_asks_for_a_folder() {
        let piden: Vec<&str> = CATALOG
            .iter()
            .filter(|destination| destination.needs_folder)
            .map(|destination| destination.id)
            .collect();

        assert_eq!(piden, vec!["folder"]);
    }

    #[test]
    fn an_unknown_destination_is_not_found() {
        assert!(find("dropbox").is_none());
    }

    #[test]
    fn a_free_name_is_left_alone() {
        let libre = std::env::temp_dir().join("snat-esta-ruta-no-existe-12345.png");

        assert_eq!(free_name(&libre), libre);
    }

    #[test]
    fn an_existing_name_gets_a_number() {
        // Copiar encima destruiría algo que el usuario no ha dicho de tirar.
        let dir = tempfile::tempdir().unwrap();
        let ocupado = dir.path().join("captura.png");
        std::fs::write(&ocupado, b"x").unwrap();

        assert_eq!(free_name(&ocupado), dir.path().join("captura (2).png"));
    }

    #[test]
    fn a_name_without_extension_still_gets_a_number() {
        let dir = tempfile::tempdir().unwrap();
        let ocupado = dir.path().join("captura");
        std::fs::write(&ocupado, b"x").unwrap();

        assert_eq!(free_name(&ocupado), dir.path().join("captura (2)"));
    }

    #[test]
    fn the_mail_body_escapes_what_would_break_the_url() {
        // Un espacio o un `&` sin escapar cortan el cuerpo del mensaje por ahí.
        assert_eq!(encode("hola mundo"), "hola%20mundo");
        assert_eq!(encode("a&b=c"), "a%26b%3Dc");
    }

    #[test]
    fn accents_survive_the_escaping() {
        // El texto va en español; si se pierden las tildes se nota enseguida.
        assert_eq!(encode("á"), "%C3%A1");
    }

    #[test]
    fn what_is_safe_is_left_readable() {
        assert_eq!(encode("Captura-de_pantalla.2026~"), "Captura-de_pantalla.2026~");
    }

    #[test]
    fn sin_servicio_configurado_no_se_ofrece_el_enlace() {
        // Es la salvaguarda de HU-28: si no hay a dónde subir, el botón no
        // existe y no se puede pulsar por descuido.
        let enlace = CATALOG.iter().find(|d| d.id == "link").expect("está en el catálogo");

        assert!(!is_offered(enlace, false));
        assert!(is_offered(enlace, true));
    }

    #[test]
    fn los_destinos_locales_se_ofrecen_siempre() {
        // No sacan nada del equipo, así que no dependen de ninguna configuración.
        for destination in CATALOG.iter().filter(|d| d.id != "link") {
            assert!(is_offered(destination, false), "{} debería ofrecerse", destination.id);
        }
    }

    #[test]
    fn el_enlace_no_pide_carpeta() {
        // Si la pidiera, la interfaz abriría un diálogo de carpetas antes de
        // subir, que no tiene ningún sentido.
        let enlace = CATALOG.iter().find(|d| d.id == "link").expect("está en el catálogo");

        assert!(!enlace.needs_folder);
    }
}
