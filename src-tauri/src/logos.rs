//! Almacén de logos para la marca de agua (HU-32).
//!
//! # Qué guarda
//!
//! Copias de los logos que el usuario sube, en [`snat_core::paths::logos_dir`].
//! Se copian y no se referencian donde estaban: un logo referenciado desaparece
//! el día que alguien mueve una carpeta, y entonces la marca deja de salir sin
//! que nadie sepa por qué. Copiándolo, subir un logo es una decisión que dura.
//!
//! # Por qué el nombre es la identidad
//!
//! No hay base de datos ni índice: la carpeta **es** la lista. Un logo se llama
//! como su archivo, y eso es lo que guarda la configuración. Añadir un índice
//! aparte solo traería la posibilidad de que dejara de coincidir con el disco.
//!
//! Como consecuencia, subir dos veces un `logo.png` distinto no puede pisar al
//! primero: ver [`unique_name`].

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{AppError, Result};

/// Extensiones que se aceptan como logo.
///
/// Las mismas que puede decodificar `image` en este proyecto. Ver la nota de
/// `crate::import::EXTENSIONS`: ofrecer más sería prometer lo que no se cumple.
const EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "bmp", "webp"];

/// Un logo guardado, tal como lo ve la interfaz.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Logo {
    /// Nombre del archivo. Es lo que guarda `watermark.logo`.
    pub name: String,
    /// Ruta completa, para poder enseñarlo con el protocolo `asset:`.
    pub path: PathBuf,
    /// Anchura en píxeles.
    pub width: u32,
    /// Altura en píxeles.
    pub height: u32,
}

/// Los logos guardados, por orden alfabético.
///
/// El orden es alfabético y no por fecha para que la lista no se reordene sola
/// entre una visita y la siguiente: el usuario recuerda dónde estaba el suyo.
///
/// # Errors
///
/// Devuelve [`AppError::Io`] si la carpeta existe pero no se puede leer. Que no
/// exista todavía no es un error: significa que no hay ninguno.
pub fn list() -> Result<Vec<Logo>> {
    let dir = snat_core::paths::logos_dir()?;
    if !dir.is_dir() {
        return Ok(Vec::new());
    }

    let entries = std::fs::read_dir(&dir)
        .map_err(|err| AppError::Io { path: dir.display().to_string(), reason: err.to_string() })?;

    let mut logos: Vec<Logo> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && is_supported(path))
        .filter_map(|path| describe(&path))
        .collect();

    logos.sort_by_key(|logo| logo.name.to_lowercase());
    Ok(logos)
}

/// Copia un archivo a la carpeta de logos y devuelve el que quedó guardado.
///
/// # Errors
///
/// Devuelve [`AppError::Capture`] si el archivo no es una imagen que se pueda
/// decodificar, y [`AppError::Io`] si no se puede copiar.
pub fn add(source: &Path) -> Result<Logo> {
    // Se decodifica antes de copiar. Guardar un archivo roto y descubrirlo en la
    // captura siguiente convertiría un error claro —«esto no es una imagen»— en
    // una marca de agua que un día deja de salir.
    let image = snat_capture::Screenshot::from_file(source, snat_capture::CaptureSource::Imported)?;

    let dir = snat_core::paths::logos_dir()?;
    snat_core::paths::ensure_dir(&dir)?;

    let name = unique_name(&dir, source);
    let destination = dir.join(&name);

    std::fs::copy(source, &destination).map_err(|err| AppError::Io {
        path: destination.display().to_string(),
        reason: err.to_string(),
    })?;

    tracing::info!(%name, "logo guardado");
    Ok(Logo { name, path: destination, width: image.width(), height: image.height() })
}

/// Borra un logo guardado.
///
/// # Errors
///
/// Devuelve [`AppError::Io`] si el archivo no se puede borrar. Que ya no esté
/// no es un error: el resultado que se pedía —que no esté— se cumple.
pub fn remove(name: &str) -> Result<()> {
    let path = resolve(name)?;

    match std::fs::remove_file(&path) {
        Ok(()) => {
            tracing::info!(%name, "logo borrado");
            Ok(())
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(AppError::Io { path: path.display().to_string(), reason: err.to_string() }),
    }
}

/// Carga un logo guardado, listo para estamparlo.
///
/// Devuelve la captura y no sus píxeles sueltos porque este módulo no manipula
/// imágenes: de eso sabe `snat-capture`, y aquí solo se sabe de archivos.
///
/// # Errors
///
/// Devuelve [`AppError::Capture`] si el archivo ya no está o no se decodifica.
pub fn load(name: &str) -> Result<snat_capture::Screenshot> {
    let path = resolve(name)?;

    Ok(snat_capture::Screenshot::from_file(&path, snat_capture::CaptureSource::Imported)?)
}

/// Ruta de un logo por su nombre, comprobando que el nombre es un nombre.
///
/// # Por qué se comprueba aquí además de en la configuración
///
/// La configuración ya rechaza un nombre con separadores, pero este módulo lo
/// vuelve a mirar porque es quien toca el disco: si mañana alguien llama a
/// [`remove`] desde otro sitio, el paso de directorio no puede depender de que
/// ese otro sitio se acordara de validar.
fn resolve(name: &str) -> Result<PathBuf> {
    let simple =
        !name.trim().is_empty() && Path::new(name).file_name().is_some_and(|only| only == name);

    if !simple {
        return Err(AppError::Io {
            path: name.to_owned(),
            reason: "no es un nombre de archivo simple".to_owned(),
        });
    }

    Ok(snat_core::paths::logos_dir()?.join(name))
}

/// Un nombre que no pise a ninguno de los que ya hay.
///
/// Subir un `logo.png` cuando ya existe otro `logo.png` distinto no puede
/// borrar el primero sin avisar: el usuario tendría dos logos en la cabeza y
/// uno solo en el disco. Se numeran, como hace el Explorador.
fn unique_name(dir: &Path, source: &Path) -> String {
    let stem = source.file_stem().map_or_else(|| "logo".into(), |s| s.to_string_lossy());
    let extension =
        source.extension().map_or_else(|| "png".into(), |e| e.to_string_lossy().to_lowercase());

    let first = format!("{stem}.{extension}");
    if !dir.join(&first).exists() {
        return first;
    }

    // Un tope por si acaso: sin él, una carpeta rara podría dar una vuelta
    // infinita, y colgar el programa por no poder nombrar un archivo sería
    // absurdo.
    for index in 2..=999 {
        let candidate = format!("{stem} ({index}).{extension}");
        if !dir.join(&candidate).exists() {
            return candidate;
        }
    }

    format!("{stem} (nuevo).{extension}")
}

/// `true` si la extensión es una de las que se saben leer.
fn is_supported(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}

/// Lee las medidas de un logo. Devuelve `None` si ya no se puede abrir.
fn describe(path: &Path) -> Option<Logo> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    // Solo la cabecera: leer entero un logo grande para listar la carpeta sería
    // pagar la decodificación completa por cada visita a los ajustes.
    let (width, height) = snat_capture::Screenshot::dimensions_of(path).ok()?;

    Some(Logo { name, path: path.to_path_buf(), width, height })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_extensiones_de_imagen_se_reconocen() {
        assert!(is_supported(Path::new(r"C:\x\logo.png")));
        assert!(is_supported(Path::new(r"C:\x\LOGO.PNG")));
        assert!(is_supported(Path::new(r"C:\x\logo.webp")));
    }

    #[test]
    fn lo_que_no_es_imagen_no_es_un_logo() {
        assert!(!is_supported(Path::new(r"C:\x\notas.txt")));
        assert!(!is_supported(Path::new(r"C:\x\logo.svg")), "SVG no se decodifica aquí");
        assert!(!is_supported(Path::new(r"C:\x\sin_extension")));
    }

    #[test]
    fn un_nombre_con_separadores_se_rechaza() {
        for intento in [r"..\..\config.json", r"C:\Windows\notepad.exe", "sub/logo.png", " "] {
            assert!(resolve(intento).is_err(), "debería rechazar «{intento}»");
        }
    }

    #[test]
    fn el_primer_logo_conserva_su_nombre() {
        let dir = tempfile::tempdir().unwrap();

        assert_eq!(unique_name(dir.path(), Path::new(r"C:\x\mi-logo.png")), "mi-logo.png");
    }

    #[test]
    fn un_segundo_logo_con_el_mismo_nombre_no_pisa_al_primero() {
        // El caso que pidió el usuario: sube el logo A, luego el B, y los dos
        // tienen que persistir. Si además se llaman igual, sigue habiendo dos.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("logo.png"), b"primero").unwrap();

        let segundo = unique_name(dir.path(), Path::new(r"C:\otra\logo.png"));

        assert_eq!(segundo, "logo (2).png");
        assert!(dir.path().join("logo.png").is_file(), "el primero sigue ahí");
    }

    #[test]
    fn el_tercero_tampoco_pisa_a_los_anteriores() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("logo.png"), b"a").unwrap();
        std::fs::write(dir.path().join("logo (2).png"), b"b").unwrap();

        assert_eq!(unique_name(dir.path(), Path::new(r"C:\x\logo.png")), "logo (3).png");
    }

    #[test]
    fn la_extension_se_guarda_en_minusculas() {
        // Windows escribe `.PNG` a veces; que el nombre guardado dependa de eso
        // haría que la configuración apuntara a algo que parece otro archivo.
        let dir = tempfile::tempdir().unwrap();

        assert_eq!(unique_name(dir.path(), Path::new(r"C:\x\Marca.PNG")), "Marca.png");
    }
}
