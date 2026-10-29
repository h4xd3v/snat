//! Imágenes fabricadas a partir de código (HU-39).
//!
//! # Qué hace falta aquí, y qué no
//!
//! El dibujo no está aquí: lo hace el lienzo de la pantalla «Código», igual que
//! el editor dibuja lo anotado (ver [`crate::export`] para por qué no hay un
//! segundo motor de dibujo en Rust). Lo que llega es el PNG ya compuesto, y lo
//! que se hace con él es lo que Snat sabe hacer y el WebView no: escribirlo en
//! la carpeta de capturas, darle miniatura y anotarlo en la biblioteca.
//!
//! # Guardar una imagen nueva y actualizar una existente
//!
//! Son el mismo camino con una diferencia: la ruta. Una imagen nueva estrena
//! archivo con el nombre que diga la plantilla del usuario; actualizar una
//! existente **reescribe su mismo archivo**, y eso es lo que mantiene la ficha,
//! las etiquetas, los álbumes y el favorito, porque `record` reconoce la ruta y
//! actualiza la fila en vez de crear otra.
//!
//! Si en vez de reescribir se escribiera un archivo nuevo, cada arreglo de una
//! línea dejaría un PNG huérfano en la carpeta del usuario y una ficha más en
//! la galería.
//!
//! # Siempre PNG
//!
//! Aunque el usuario tenga la salida en JPEG. Un bloque de código es texto fino
//! sobre fondo plano: es el caso exacto en el que el JPEG ensucia los bordes de
//! las letras, y aquí no hay fotografía que comprimir.

use std::path::PathBuf;

use serde::Serialize;
use snat_capture::{CaptureSource, Screenshot};
use snat_core::{Config, ImageFormat};
use snat_library::NewCapture;
use tauri::http::HeaderMap;
use tauri::{AppHandle, Manager as _};

use crate::error::{AppError, Result};
use crate::state::AppState;

/// Lo que queda después de guardar una imagen de código.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImagenDeCodigo {
    /// Ficha de la biblioteca a la que pertenece la imagen.
    pub id: i64,
    /// Archivo escrito.
    pub path: PathBuf,
    /// Tamaño de la imagen en píxeles.
    pub width: u32,
    pub height: u32,
    /// Lo que ocupa el archivo.
    pub bytes: u64,
}

/// Lee el identificador de la cabecera, que solo viene al actualizar.
///
/// Sin cabecera es una imagen nueva, y eso no es un error: es el caso normal la
/// primera vez. Con una cabecera que no es un número sí se falla, porque
/// entonces alguien quiso actualizar algo y no se sabe qué.
///
/// # Errors
///
/// Devuelve [`AppError::Export`] si la cabecera está pero no es un número.
pub fn id_opcional(headers: &HeaderMap) -> Result<Option<i64>> {
    let Some(valor) = headers.get(crate::edited::HEADER_ID) else {
        return Ok(None);
    };

    // Una cabecera ilegible no se puede tomar por «imagen nueva»: alguien quiso
    // actualizar algo, y guardarlo aparte dejaría dos imágenes donde iba una.
    let texto = valor
        .to_str()
        .map_err(|_| AppError::Export {
            reason: "el identificador de la imagen de código no es legible".to_owned(),
        })?
        .trim();

    if texto.is_empty() {
        return Ok(None);
    }

    texto.parse::<i64>().map(Some).map_err(|_| AppError::Export {
        reason: format!("«{texto}» no es el identificador de ninguna imagen"),
    })
}

/// Escribe la imagen de código y la deja anotada en la biblioteca.
///
/// # Errors
///
/// Devuelve [`AppError::Export`] si el PNG no se puede decodificar o escribir,
/// [`AppError::NoLibrary`] si no hay biblioteca —sin ella no hay ficha, y sin
/// ficha no se podría volver a editar el código— y el error de la biblioteca si
/// la imagen que se quería actualizar ya no está indexada.
pub fn guarda(
    app: &AppHandle,
    bytes: &[u8],
    id: Option<i64>,
    config: &Config,
) -> Result<ImagenDeCodigo> {
    let shot = Screenshot::from_png(bytes, CaptureSource::Code)?;

    let state = app.state::<AppState>();
    if !state.has_library() {
        return Err(AppError::NoLibrary);
    }

    let destino = match id {
        // Actualizar: el mismo archivo. Ver la cabecera del módulo.
        Some(existente) => {
            crate::commands::with_library(app, |library| library.get(existente))?.path
        }
        None => ruta_nueva(config, shot.captured_at()),
    };

    shot.save_to(&destino, ImageFormat::Png, 100)?;
    let ocupa = std::fs::metadata(&destino).map(|meta| meta.len()).unwrap_or(0);

    let ficha = NewCapture {
        thumbnail: crate::library::write_thumbnail(&shot, &destino),
        path: destino.clone(),
        captured_at: shot.captured_at(),
        source: shot.source().label().to_owned(),
        width: shot.width(),
        height: shot.height(),
        bytes: ocupa,
    };

    let indexada = crate::commands::with_library(app, |library| library.record(&ficha))?;
    tracing::info!(id = indexada, path = %destino.display(), "imagen de código guardada");

    Ok(ImagenDeCodigo {
        id: indexada,
        path: destino,
        width: shot.width(),
        height: shot.height(),
        bytes: ocupa,
    })
}

/// Ruta de una imagen de código nueva: la plantilla del usuario, pero en PNG.
fn ruta_nueva(config: &Config, cuando: chrono::DateTime<chrono::Local>) -> PathBuf {
    let mut salida = config.output.clone();
    salida.format = ImageFormat::Png;
    salida.resolve_path(cuando, Some(CaptureSource::Code.label()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::http::HeaderValue;

    fn cabeceras(valor: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(crate::edited::HEADER_ID, HeaderValue::from_str(valor).unwrap());
        headers
    }

    #[test]
    fn sin_cabecera_es_una_imagen_nueva() {
        assert_eq!(id_opcional(&HeaderMap::new()).unwrap(), None);
    }

    #[test]
    fn con_cabecera_vacia_tambien() {
        // Es lo que manda la pantalla cuando no está editando nada.
        assert_eq!(id_opcional(&cabeceras("")).unwrap(), None);
        assert_eq!(id_opcional(&cabeceras("  ")).unwrap(), None);
    }

    #[test]
    fn el_identificador_se_lee_con_espacios_alrededor() {
        assert_eq!(id_opcional(&cabeceras(" 42 ")).unwrap(), Some(42));
    }

    #[test]
    fn una_cabecera_que_no_es_un_numero_se_rechaza() {
        // No se puede tratar como «imagen nueva»: alguien quiso actualizar algo
        // y guardarlo aparte dejaría dos imágenes donde debía haber una.
        let err = id_opcional(&cabeceras("la ultima")).unwrap_err();
        assert!(matches!(err, AppError::Export { .. }));
    }

    #[test]
    fn una_cabecera_ilegible_tambien() {
        // Lo mismo, por otro camino: una cabecera con bytes que no son ASCII no
        // llega a ser texto. Se probó con `unwrap_or("")` y resultó peor que
        // inútil —se leía como «imagen nueva»—, que es lo que esto vigila.
        let mut headers = HeaderMap::new();
        headers.insert(crate::edited::HEADER_ID, HeaderValue::from_bytes(b"la \xFAltima").unwrap());

        let err = id_opcional(&headers).unwrap_err();
        assert!(matches!(err, AppError::Export { .. }));
    }

    #[test]
    fn una_imagen_de_codigo_sigue_la_plantilla_del_usuario() {
        // La plantilla por defecto no lleva `{app}`, así que se prueba con una
        // que sí: lo que se comprueba es que el origen que viaja es «Código» y
        // no «Editada», que es lo que diría si se hubiera reutilizado el camino
        // del editor.
        let mut config = Config::with_defaults();
        config.output.filename_template = "{app}_{HH}{mm}".to_owned();

        let ruta = ruta_nueva(&config, chrono::Local::now());
        let nombre = ruta.file_name().unwrap().to_string_lossy().into_owned();

        assert!(nombre.starts_with("Código_"), "esperaba el origen en el nombre: {nombre}");
        assert!(nombre.ends_with(".png"), "una imagen de código siempre es PNG: {nombre}");
    }

    #[test]
    fn el_png_se_fuerza_aunque_la_salida_sea_jpeg() {
        let mut config = Config::with_defaults();
        config.output.format = ImageFormat::Jpeg;

        let ruta = ruta_nueva(&config, chrono::Local::now());
        assert!(ruta.to_string_lossy().ends_with(".png"));
    }
}
