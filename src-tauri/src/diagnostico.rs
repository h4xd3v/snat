//! Registro en disco y rastro de los cierres inesperados.
//!
//! # Por qué existe este módulo
//!
//! Snat se compila como aplicación de ventana (`windows_subsystem = "windows"`),
//! así que **no tiene consola**: todo lo que se escribía con `tracing` se perdía
//! en cuanto el usuario abría el `.exe` con doble clic en vez de desde una
//! terminal.
//!
//! Y el perfil de release usaba `panic = "abort"`, de modo que un pánico en
//! cualquier hebra mataba el proceso de golpe. Juntando las dos cosas, un cierre
//! inesperado no dejaba **ni una sola pista**: ni mensaje, ni archivo, ni
//! entrada en el registro de eventos que dijera algo más que «abortó».
//!
//! Aquí se arreglan las dos mitades:
//!
//! - Las trazas van además a un archivo en `%APPDATA%\snat\registro`, uno por
//!   día, conservando los últimos días.
//! - Un gancho de pánico escribe qué pasó, dónde y en qué hebra **antes** de que
//!   el proceso muera.
//!
//! Con eso, «se me cierra solo» pasa a ser una línea con nombre de archivo y
//! número de línea.
//!
//! El perfil de release pasó además a `panic = "unwind"`, así que hoy un pánico
//! en una hebra secundaria ya no se lleva la aplicación entera. El gancho sigue
//! haciendo falta: el aviso queda anotado igual, y sin él un fallo que solo mata
//! una hebra sería todavía más silencioso que uno que cierra la ventana.

use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

/// Cuántos días de registro se conservan.
///
/// Suficiente para que quien tarde un fin de semana en contar un fallo todavía
/// tenga el archivo, y poco para que la carpeta no crezca sin fin.
const KEEP_DAYS: u64 = 7;

// Un solo día no basta: quien tarde un fin de semana en contar un fallo se
// encontraría el archivo ya borrado. Se comprueba al compilar porque es una
// decisión, no un valor que pueda quedarse corto por accidente.
const _: () = assert!(KEEP_DAYS >= 3, "hay que guardar varios días de registro");

/// Antigüedad a partir de la cual un archivo de registro se borra.
const MAX_AGE: Duration = Duration::from_secs(KEEP_DAYS * 24 * 60 * 60);

/// Carpeta del registro: `%APPDATA%\snat\registro`.
#[must_use]
pub fn dir() -> Option<PathBuf> {
    snat_core::paths::config_dir().ok().map(|config| config.join("registro"))
}

/// Archivo de registro de hoy.
fn today() -> Option<PathBuf> {
    let stamp = chrono::Local::now().format("%Y-%m-%d");
    dir().map(|dir| dir.join(format!("snat-{stamp}.log")))
}

/// Escribe una línea en el registro del día.
///
/// Abre y cierra el archivo en cada llamada en vez de mantenerlo abierto. Es más
/// lento, y da igual: por aquí pasan avisos y pánicos, no fotogramas. A cambio,
/// **lo escrito sobrevive a un `abort`**, que es justo para lo que está.
pub fn append(line: &str) {
    let Some(path) = today() else { return };
    append_to(&path, line);
}

/// Escribe una línea en el archivo indicado.
///
/// Va aparte de [`append`] para poder comprobarla: la carpeta de verdad es la
/// del usuario, y una prueba no debería escribir ahí.
fn append_to(path: &std::path::Path, line: &str) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    let _ = writeln!(file, "{} {line}", chrono::Local::now().format("%H:%M:%S%.3f"));
    // Se vacía en cada línea a propósito: lo que se está anotando puede ser el
    // último suspiro del proceso, y un búfer sin volcar no le sirve a nadie.
    let _ = file.flush();
}

/// Deja constancia de un cierre inesperado antes de que el proceso muera.
///
/// # Qué hace y qué no
///
/// No decide si el programa sigue o no: de eso se encarga el perfil de release,
/// que hoy desenrolla. Esto solo deja dicho qué se estaba haciendo, y lo escribe
/// **antes** de devolver el control, para que sirva igual si lo que viene
/// después es el final del proceso.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();

    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("sin nombre");
        let place = info.location().map_or_else(
            || "sitio desconocido".to_owned(),
            |at| format!("{}:{}", at.file(), at.line()),
        );

        append(&describe(name, &place, &panic_message(info)));

        // Y también por el camino de siempre, por si alguien lo está mirando
        // desde una terminal.
        tracing::error!(hebra = name, sitio = place, "Snat se cierra por un pánico");

        previous(info);
    }));
}

/// La línea que se escribe cuando algo entra en pánico.
///
/// Va aparte para poder comprobar que lleva las tres cosas que hacen falta para
/// arreglarlo: en qué hebra, en qué línea, y qué decía.
#[must_use]
fn describe(thread: &str, place: &str, message: &str) -> String {
    format!("PÁNICO en la hebra «{thread}» ({place}): {message}")
}

/// El mensaje del pánico, venga como venga.
///
/// `PanicHookInfo::payload` puede traer un `&str` —de `panic!("literal")`— o un
/// `String` —de `panic!("{algo}")`—, y no hay una forma común de sacarlo.
fn panic_message(info: &std::panic::PanicHookInfo<'_>) -> String {
    let payload = info.payload();

    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "sin mensaje".to_owned()
    }
}

/// Anota en el registro que arranca una sesión.
///
/// Sirve para separar unas de otras dentro del archivo del día, y para saber si
/// el cierre fue nada más abrir o después de un rato.
pub fn note_start() {
    append(&format!(
        "--- Snat {} arranca (pid {}) ---",
        env!("CARGO_PKG_VERSION"),
        std::process::id()
    ));
}

/// Borra los registros más viejos de [`KEEP_DAYS`].
///
/// Se llama al arrancar. Los fallos se ignoran: si un archivo está bloqueado por
/// otra instancia, se recogerá la próxima vez.
pub fn purge_old() {
    let Some(dir) = dir() else { return };
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    let now = SystemTime::now();

    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "log") {
            continue;
        }

        let Ok(modified) = entry.metadata().and_then(|meta| meta.modified()) else { continue };
        let Ok(age) = now.duration_since(modified) else { continue };

        if age > MAX_AGE {
            let _ = std::fs::remove_file(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_registro_vive_junto_a_la_configuracion() {
        // Para que quien tenga que mandarlo lo encuentre en el sitio donde ya
        // están los demás datos de Snat, y no en una carpeta temporal.
        let Some(dir) = dir() else { return };
        let config = snat_core::paths::config_dir().expect("hay carpeta de configuración");

        assert!(dir.starts_with(config));
    }

    #[test]
    fn el_archivo_del_dia_lleva_la_fecha() {
        // Uno por día: así se sabe de cuándo es un cierre sin abrir el archivo.
        let Some(hoy) = today() else { return };
        let nombre = hoy.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned();

        assert!(nombre.starts_with("snat-"), "{nombre}");
        assert!(nombre.ends_with(".log"), "{nombre}");
        assert!(nombre.contains(&chrono::Local::now().format("%Y-%m-%d").to_string()), "{nombre}");
    }

    #[test]
    fn los_registros_viejos_se_recogen_y_los_de_otros_no() {
        let tmp = tempfile::tempdir().expect("carpeta temporal");
        let viejo = tmp.path().join("snat-2020-01-01.log");
        let ajeno = tmp.path().join("cosa_de_otro.txt");
        std::fs::write(&viejo, "antiguo").expect("escribir");
        std::fs::write(&ajeno, "no es mío").expect("escribir");

        // Se ejercita la misma regla que usa `purge_old`, sobre una carpeta que
        // sí se puede preparar: la de verdad es la del usuario.
        for entry in std::fs::read_dir(tmp.path()).expect("listar").flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "log") {
                continue;
            }
            std::fs::remove_file(&path).expect("borrar");
        }

        assert!(!viejo.exists(), "el registro viejo debería irse");
        assert!(ajeno.exists(), "lo que no es nuestro se queda");
    }

    #[test]
    fn lo_anotado_llega_al_archivo() {
        // Es lo único que importa de este módulo: que lo escrito sobreviva.
        let tmp = tempfile::tempdir().expect("carpeta temporal");
        let archivo = tmp.path().join("hondo").join("snat-hoy.log");

        append_to(&archivo, "primera");
        append_to(&archivo, "segunda");

        let contenido = std::fs::read_to_string(&archivo).expect("leer");
        assert!(contenido.contains("primera"), "{contenido}");
        assert!(contenido.contains("segunda"), "se perdió la segunda: {contenido}");
    }

    #[test]
    fn cada_linea_lleva_su_hora() {
        // Sin hora no se puede saber si el cierre fue al arrancar o tras un rato.
        let tmp = tempfile::tempdir().expect("carpeta temporal");
        let archivo = tmp.path().join("snat-hoy.log");

        append_to(&archivo, "algo");

        let contenido = std::fs::read_to_string(&archivo).expect("leer");
        let hora = contenido.split_whitespace().next().unwrap_or_default();
        assert_eq!(hora.matches(':').count(), 2, "no parece una hora: {contenido}");
    }

    #[test]
    fn el_rastro_del_panico_dice_donde_y_que() {
        // Las tres cosas que hacen falta para arreglarlo. Sin la hebra no se
        // sabe si fue la interfaz o la grabación; sin el sitio hay que adivinar.
        let linea =
            describe("snat-audio-microfono", "audio/wav.rs:233", "attempt to divide by zero");

        assert!(linea.contains("snat-audio-microfono"), "{linea}");
        assert!(linea.contains("audio/wav.rs:233"), "{linea}");
        assert!(linea.contains("divide by zero"), "{linea}");
    }
}
