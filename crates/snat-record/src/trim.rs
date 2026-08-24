//! Recortar una grabación y quitarle tramos (HU-12).
//!
//! # Sin recodificar
//!
//! Las dos operaciones copian los flujos tal cual (`-c copy`) en vez de
//! decodificar y volver a codificar. Un recorte pasa de tardar lo que dure el
//! vídeo a tardar lo que tarde el disco, y —más importante— **no pierde
//! calidad**: recodificar un H.264 ya comprimido siempre añade una capa más de
//! pérdida.
//!
//! El precio es que copiar solo puede cortar en un **fotograma clave**. Por eso
//! Snat graba con uno cada dos segundos ([`crate::encoder`]): con el intervalo de
//! fábrica de x264 —uno cada doscientos cincuenta— pedir un corte en el segundo
//! 5 podía dar el 0 o el 8.
//!
//! # Quitar un tramo de en medio
//!
//! No hay una opción de FFmpeg para «quita del 5 al 9». Se saca el trozo de
//! antes, el trozo de después y se pegan con el demuxer `concat`, que junta
//! archivos sin recodificar siempre que compartan códec y parámetros —y aquí los
//! comparten, porque salen del mismo vídeo—.
//!
//! Si el tramo llega a un extremo no hay nada que pegar y basta con quedarse con
//! el otro lado; ver [`remove`].

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::error::{RecordError, Result};

/// Un tramo del vídeo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    /// Dónde empieza.
    pub start: Duration,
    /// Dónde acaba, sin incluirlo.
    pub end: Duration,
}

impl Span {
    /// Crea un tramo comprobando que tiene sentido.
    ///
    /// # Errors
    ///
    /// Devuelve [`RecordError::Core`] si el final no va después del principio.
    pub fn new(start: Duration, end: Duration) -> Result<Self> {
        if end <= start {
            return Err(snat_core::CoreError::invalid(
                "trim.span",
                format!("el final ({end:?}) no va después del principio ({start:?})"),
            )
            .into());
        }

        Ok(Self { start, end })
    }

    /// Cuánto dura.
    #[must_use]
    pub fn duration(&self) -> Duration {
        self.end.saturating_sub(self.start)
    }
}

/// Argumentos para quedarse con un tramo, copiando los flujos.
///
/// `-ss` va **antes** de `-i` para que FFmpeg salte al punto en vez de
/// decodificar y tirar lo anterior, y `-t` después, para que la duración se mida
/// desde el punto de corte y no desde el principio del archivo.
#[must_use]
pub fn keep_args(source: &Path, span: Span, output: &Path) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let mut push = |value: &str| args.push(value.to_owned());

    for flag in ["-y", "-hide_banner", "-loglevel", "error"] {
        push(flag);
    }

    push("-ss");
    push(&seconds(span.start));
    push("-i");
    push(&source.display().to_string());
    push("-t");
    push(&seconds(span.duration()));

    copy_streams(&mut push);
    push(&output.display().to_string());
    args
}

/// Argumentos para quedarse con todo lo que hay a partir de un punto.
#[must_use]
pub fn tail_args(source: &Path, from: Duration, output: &Path) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let mut push = |value: &str| args.push(value.to_owned());

    for flag in ["-y", "-hide_banner", "-loglevel", "error"] {
        push(flag);
    }

    push("-ss");
    push(&seconds(from));
    push("-i");
    push(&source.display().to_string());

    copy_streams(&mut push);
    push(&output.display().to_string());
    args
}

/// Argumentos para pegar varios trozos en uno.
///
/// `-safe 0` hace falta porque la lista lleva rutas absolutas, que el demuxer
/// rechaza por omisión para no dejar que un archivo de lista apunte a cualquier
/// sitio del disco. Aquí la lista la escribe Snat, no viene de fuera.
#[must_use]
pub fn concat_args(list: &Path, output: &Path) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let mut push = |value: &str| args.push(value.to_owned());

    for flag in ["-y", "-hide_banner", "-loglevel", "error"] {
        push(flag);
    }

    push("-f");
    push("concat");
    push("-safe");
    push("0");
    push("-i");
    push(&list.display().to_string());

    copy_streams(&mut push);
    push(&output.display().to_string());
    args
}

/// Copiar los flujos tal cual, sin tocar los píxeles.
fn copy_streams(push: &mut impl FnMut(&str)) {
    push("-c");
    push("copy");
    // El índice al principio, igual que al grabar: si no, el recorte tarda en
    // empezar a verse en un navegador.
    push("-movflags");
    push("+faststart");
}

/// Contenido del archivo de lista que espera el demuxer `concat`.
///
/// Las comillas simples se escapan porque el formato las usa para delimitar la
/// ruta; una carpeta con un apóstrofo rompería la lista.
#[must_use]
pub fn concat_list(parts: &[PathBuf]) -> String {
    parts
        .iter()
        .map(|part| format!("file '{}'\n", part.display().to_string().replace('\'', r"'\''")))
        .collect()
}

/// Segundos con milisegundos, que es lo que entiende FFmpeg.
fn seconds(value: Duration) -> String {
    format!("{:.3}", value.as_secs_f64())
}

/// Ruta del archivo recortado que corresponde a una grabación.
///
/// Se queda al lado y con un sufijo: el original **no se toca**, porque un
/// recorte mal hecho sin poder volver atrás es peor que no tener recorte.
#[must_use]
pub fn output_for(source: &Path, suffix: &str) -> PathBuf {
    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
    let extension = source
        .extension()
        .map_or_else(|| "mp4".to_owned(), |value| value.to_string_lossy().into_owned());

    source.with_file_name(format!("{stem}_{suffix}.{extension}"))
}

/// Se queda con un tramo del vídeo y descarta el resto (HU-12).
///
/// # Errors
///
/// Devuelve [`RecordError::NoFfmpeg`] si no hay codificador y
/// [`RecordError::Encoding`] si FFmpeg termina con error.
pub fn keep(source: &Path, span: Span) -> Result<PathBuf> {
    let binary = existing(source)?;
    let output = output_for(source, "recorte");

    run(&binary, &keep_args(source, span, &output))?;

    tracing::info!(path = %output.display(), ?span, "grabación recortada");
    Ok(output)
}

/// Quita un tramo de en medio y deja el resto continuo (HU-12).
///
/// # Errors
///
/// Igual que [`keep`], más [`RecordError::Io`] si los trozos intermedios no se
/// pueden escribir.
pub fn remove(source: &Path, span: Span) -> Result<PathBuf> {
    let binary = existing(source)?;
    let output = output_for(source, "cortado");

    // Quitar desde el principio no deja nada delante que pegar: es quedarse con
    // la cola, que es más rápido y no necesita archivos intermedios.
    if span.start.is_zero() {
        run(&binary, &tail_args(source, span.end, &output))?;
        tracing::info!(path = %output.display(), ?span, "tramo inicial quitado");
        return Ok(output);
    }

    let scratch = tempfile::tempdir().map_err(|err| RecordError::io(source, err))?;
    let head = scratch.path().join("inicio.mp4");
    let tail = scratch.path().join("final.mp4");

    run(&binary, &keep_args(source, Span { start: Duration::ZERO, end: span.start }, &head))?;
    run(&binary, &tail_args(source, span.end, &tail))?;

    // Si detrás del tramo no quedaba nada, el segundo trozo sale vacío y pegarlo
    // solo puede estropear el resultado.
    let parts: Vec<PathBuf> = if tail.metadata().map(|meta| meta.len()).unwrap_or(0) > 0 {
        vec![head, tail]
    } else {
        vec![head]
    };

    let list = scratch.path().join("trozos.txt");
    std::fs::write(&list, concat_list(&parts)).map_err(|err| RecordError::io(&list, err))?;

    run(&binary, &concat_args(&list, &output))?;

    tracing::info!(path = %output.display(), ?span, parts = parts.len(), "tramo quitado");
    Ok(output)
}

/// Comprueba que la grabación está donde dice y localiza FFmpeg.
fn existing(source: &Path) -> Result<PathBuf> {
    if !source.is_file() {
        return Err(RecordError::io(
            source,
            std::io::Error::new(std::io::ErrorKind::NotFound, "no existe la grabación"),
        ));
    }

    crate::ffmpeg::resolve()
}

/// Lanza FFmpeg y traduce su fallo.
fn run(binary: &Path, args: &[String]) -> Result<()> {
    let result = Command::new(binary)
        .args(args)
        .output()
        .map_err(|err| RecordError::Spawn { path: binary.to_path_buf(), source: err })?;

    if !result.status.success() {
        return Err(RecordError::Encoding {
            details: String::from_utf8_lossy(&result.stderr).trim().to_owned(),
        });
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source() -> PathBuf {
        PathBuf::from(r"C:\Vídeos\grabacion.mp4")
    }

    fn value_after(args: &[String], flag: &str) -> Option<String> {
        let index = args.iter().position(|item| item == flag)?;
        args.get(index + 1).cloned()
    }

    fn span(from: u64, to: u64) -> Span {
        Span::new(Duration::from_secs(from), Duration::from_secs(to)).unwrap()
    }

    #[test]
    fn a_span_that_ends_before_it_starts_is_rejected() {
        assert!(Span::new(Duration::from_secs(5), Duration::from_secs(2)).is_err());
    }

    #[test]
    fn a_span_of_no_length_is_rejected() {
        // Recortar cero segundos daría un archivo vacío en vez de un error.
        assert!(Span::new(Duration::from_secs(3), Duration::from_secs(3)).is_err());
    }

    #[test]
    fn keeping_a_span_copies_the_streams() {
        // Es la mitad de la historia: recortar por los extremos no recodifica.
        let args = keep_args(&source(), span(2, 6), Path::new("out.mp4"));

        assert_eq!(value_after(&args, "-c").as_deref(), Some("copy"));
    }

    #[test]
    fn the_seek_goes_before_the_input_and_the_length_after() {
        // Detrás de `-i`, FFmpeg decodificaría todo lo anterior para tirarlo; y
        // `-t` delante mediría desde el principio del archivo, no desde el corte.
        let args = keep_args(&source(), span(2, 6), Path::new("out.mp4"));

        let ss = args.iter().position(|item| item == "-ss").unwrap();
        let input = args.iter().position(|item| item == "-i").unwrap();
        let length = args.iter().position(|item| item == "-t").unwrap();

        assert!(ss < input, "-ss debería ir antes de -i");
        assert!(length > input, "-t debería ir después de -i");
    }

    #[test]
    fn the_length_is_the_span_not_its_end() {
        // Confundirlos daría un recorte que llega hasta el segundo 8 en vez de
        // durar 4.
        let args = keep_args(&source(), span(2, 6), Path::new("out.mp4"));

        assert_eq!(value_after(&args, "-t").as_deref(), Some("4.000"));
        assert_eq!(value_after(&args, "-ss").as_deref(), Some("2.000"));
    }

    #[test]
    fn the_tail_has_no_length_limit() {
        // «De aquí al final» no sabe cuánto dura, y ponerle un `-t` inventado
        // cortaría el vídeo antes de tiempo.
        let args = tail_args(&source(), Duration::from_secs(9), Path::new("out.mp4"));

        assert_eq!(value_after(&args, "-ss").as_deref(), Some("9.000"));
        assert!(!args.contains(&"-t".to_owned()));
    }

    #[test]
    fn concatenating_needs_the_unsafe_flag_for_absolute_paths() {
        // Sin `-safe 0` el demuxer rechaza las rutas absolutas de la lista.
        let args = concat_args(Path::new("lista.txt"), Path::new("out.mp4"));

        assert_eq!(value_after(&args, "-f").as_deref(), Some("concat"));
        assert_eq!(value_after(&args, "-safe").as_deref(), Some("0"));
        assert_eq!(value_after(&args, "-c").as_deref(), Some("copy"));
    }

    #[test]
    fn the_list_names_one_file_per_line() {
        let list = concat_list(&[PathBuf::from("a.mp4"), PathBuf::from("b.mp4")]);

        assert_eq!(list, "file 'a.mp4'\nfile 'b.mp4'\n");
    }

    #[test]
    fn an_apostrophe_in_the_path_does_not_break_the_list() {
        // El formato delimita con comillas simples; una carpeta con apóstrofo
        // partiría la línea en dos.
        let list = concat_list(&[PathBuf::from("C:/O'Brien/a.mp4")]);

        assert_eq!(list, "file 'C:/O'\\''Brien/a.mp4'\n");
    }

    #[test]
    fn the_result_lands_next_to_the_recording() {
        // El original no se toca: un recorte mal hecho sin vuelta atrás es peor
        // que no tener recorte.
        assert_eq!(
            output_for(&source(), "recorte"),
            PathBuf::from(r"C:\Vídeos\grabacion_recorte.mp4")
        );
        assert_eq!(
            output_for(&source(), "cortado"),
            PathBuf::from(r"C:\Vídeos\grabacion_cortado.mp4")
        );
    }

    #[test]
    fn a_file_without_extension_still_gets_one() {
        assert_eq!(
            output_for(Path::new("grabacion"), "recorte"),
            PathBuf::from("grabacion_recorte.mp4")
        );
    }

    #[test]
    fn a_span_knows_how_long_it_is() {
        assert_eq!(span(2, 6).duration(), Duration::from_secs(4));
    }

    #[test]
    fn trimming_something_that_is_not_there_fails_before_launching_ffmpeg() {
        let missing = std::env::temp_dir().join("snat-no-existe-esta-grabacion.mp4");

        assert!(keep(&missing, span(0, 1)).is_err());
        assert!(remove(&missing, span(0, 1)).is_err());
    }
}
