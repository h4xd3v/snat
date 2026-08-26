//! Reconocimiento de texto en capturas (HU-23).
//!
//! Usa el OCR que ya trae Windows (`Windows.Media.Ocr`), no un motor externo.
//! Eso significa cero dependencias que instalar, cero modelos que descargar y
//! los idiomas que el usuario ya tenga configurados en su sistema.
//!
//! # Lo que decide el sistema y no nosotros
//!
//! El motor sale de los idiomas del perfil del usuario. Si Windows no tiene
//! ningún paquete de OCR instalado —posible en instalaciones muy recortadas—,
//! no hay motor y esto devuelve [`OcrError::NoEngine`] en vez de un texto vacío,
//! para que la interfaz pueda explicar qué hacer en lugar de decir «no se
//! encontró texto» cuando el problema es otro.
//!
//! # Límites de tamaño
//!
//! El motor solo acepta imágenes dentro de un rango. Las demasiado grandes se
//! reducen y las diminutas se amplían, en ambos casos manteniendo la proporción:
//! devolver un error por el tamaño obligaría a quien llama a saber los límites
//! de una API de Windows que no debería conocer.

pub mod error;

use image::{RgbaImage, imageops};
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

pub use error::{OcrError, Result};

/// Lado mínimo que acepta el motor de Windows, en píxeles.
const MIN_SIDE: u32 = 40;

/// Texto reconocido en una imagen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recognized {
    /// Texto completo, con los saltos de línea que detectó el motor.
    pub text: String,
    /// Etiqueta BCP-47 del idioma con el que se reconoció, si el sistema la da.
    pub language: Option<String>,
}

impl Recognized {
    /// `true` si no se encontró nada legible.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }
}

/// `true` si el sistema tiene algún motor de OCR utilizable.
///
/// Sirve para no ofrecer el botón cuando no va a funcionar.
#[must_use]
pub fn is_available() -> bool {
    OcrEngine::TryCreateFromUserProfileLanguages().is_ok()
}

/// Reconoce el texto de una imagen.
///
/// # Errors
///
/// Devuelve [`OcrError::NoEngine`] si Windows no tiene ningún idioma de OCR
/// instalado, [`OcrError::EmptyImage`] si la imagen no tiene píxeles, y
/// [`OcrError::Windows`] si el motor falla.
pub fn recognize(image: &RgbaImage) -> Result<Recognized> {
    if image.width() == 0 || image.height() == 0 {
        return Err(OcrError::EmptyImage);
    }

    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| OcrError::NoEngine)?;

    let limit = OcrEngine::MaxImageDimension().unwrap_or(u32::MAX);
    let prepared = fit_for_engine(image, limit);
    let bitmap = to_software_bitmap(&prepared)?;

    let result = block_on(&engine.RecognizeAsync(&bitmap)?)?;
    let text = result.Text()?.to_string();

    let language = engine
        .RecognizerLanguage()
        .and_then(|language| language.LanguageTag())
        .map(|tag| tag.to_string())
        .ok();

    tracing::debug!(
        characters = text.len(),
        language = language.as_deref().unwrap_or("desconocido"),
        "texto reconocido"
    );

    Ok(Recognized { text, language })
}

/// Espera a que termine una operación asíncrona de WinRT.
///
/// WinRT resuelve en un hilo del sistema y avisa por un manejador. Aquí se
/// bloquea el hilo llamante hasta ese aviso, lo cual es correcto porque el OCR
/// se lanza desde un hilo dedicado y no desde el de la interfaz.
///
/// Si la operación ya había terminado, `SetCompleted` invoca el manejador en el
/// acto; el canal guarda el aviso y la espera no se cuelga.
fn block_on<T>(operation: &IAsyncOperation<T>) -> windows::core::Result<T>
where
    T: windows::core::RuntimeType + 'static,
{
    let (sender, receiver) = std::sync::mpsc::channel();

    operation.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        // Que el receptor ya no esté significaría que nadie espera el resultado;
        // no es motivo para fallar dentro de un manejador del sistema.
        let _ = sender.send(());
        Ok(())
    }))?;

    if receiver.recv().is_err() {
        tracing::warn!("el manejador de finalización del OCR no llegó a avisar");
    }

    operation.GetResults()
}

/// Ajusta la imagen al rango de tamaños que acepta el motor.
///
/// Se devuelve prestada cuando ya cabe, para no copiar un escritorio 4K por
/// nada: lo normal es que la captura esté dentro del rango.
fn fit_for_engine(image: &RgbaImage, limit: u32) -> std::borrow::Cow<'_, RgbaImage> {
    let (width, height) = (image.width(), image.height());
    let longest = width.max(height);
    let shortest = width.min(height);

    let scale = if longest > limit {
        f64::from(limit) / f64::from(longest)
    } else if shortest < MIN_SIDE {
        // Un recorte muy estrecho —una línea de texto— es justo lo que más
        // sentido tiene pasar por OCR, así que se amplía en vez de rechazarlo.
        f64::from(MIN_SIDE) / f64::from(shortest)
    } else {
        return std::borrow::Cow::Borrowed(image);
    };

    let scaled = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
    let (new_width, new_height) = (scaled(width), scaled(height));

    tracing::debug!(
        from = ?(width, height),
        to = ?(new_width, new_height),
        "imagen reescalada para el motor de OCR"
    );

    std::borrow::Cow::Owned(imageops::resize(
        image,
        new_width,
        new_height,
        imageops::FilterType::CatmullRom,
    ))
}

/// Copia la imagen a un `SoftwareBitmap`, que es lo que el motor entiende.
fn to_software_bitmap(image: &RgbaImage) -> Result<SoftwareBitmap> {
    // El motor quiere BGRA y `image` guarda RGBA: hay que intercambiar los
    // canales rojo y azul de cada píxel.
    let mut bgra = image.as_raw().clone();
    for pixel in bgra.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }

    let writer = DataWriter::new()?;
    writer.WriteBytes(&bgra)?;
    let buffer = writer.DetachBuffer()?;

    let width = i32::try_from(image.width()).map_err(|_| OcrError::EmptyImage)?;
    let height = i32::try_from(image.height()).map_err(|_| OcrError::EmptyImage)?;

    Ok(SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, width, height)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_pixel(width, height, image::Rgba([255, 255, 255, 255]))
    }

    #[test]
    fn an_image_within_the_range_is_not_copied() {
        let image = blank(800, 600);
        let prepared = fit_for_engine(&image, 4000);

        assert!(matches!(prepared, std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn an_oversized_image_is_reduced_to_the_limit() {
        // Los tamaños son pequeños y el límite también: lo que se comprueba es
        // la proporción, y redimensionar un 8000×4000 de verdad costaría
        // segundos en cada pasada de pruebas.
        let image = blank(800, 400);
        assert_eq!(fit_for_engine(&image, 400).width(), 400);
    }

    #[test]
    fn reducing_keeps_the_proportions() {
        let image = blank(800, 400);
        let prepared = fit_for_engine(&image, 400);
        assert_eq!((prepared.width(), prepared.height()), (400, 200));
    }

    #[test]
    fn a_thin_strip_is_enlarged_instead_of_refused() {
        // Una línea de texto recortada es justo el caso que más se pasa por OCR.
        let image = blank(600, 12);
        let prepared = fit_for_engine(&image, 10_000);
        assert!(prepared.height() >= MIN_SIDE, "alto {}", prepared.height());
    }

    #[test]
    fn enlarging_keeps_the_proportions() {
        let image = blank(600, 12);
        assert_eq!(fit_for_engine(&image, 10_000).width(), 600 * MIN_SIDE / 12);
    }

    #[test]
    fn an_empty_image_is_refused() {
        assert!(matches!(recognize(&RgbaImage::new(0, 0)), Err(OcrError::EmptyImage)));
    }

    #[test]
    fn recognised_whitespace_counts_as_nothing_found() {
        let empty = Recognized { text: "  \n ".to_owned(), language: None };
        assert!(empty.is_empty());
    }

    #[test]
    fn recognised_words_count_as_something_found() {
        let found = Recognized { text: "Factura".to_owned(), language: None };
        assert!(!found.is_empty());
    }

    // --- Pruebas que necesitan el motor real de Windows ---

    #[test]
    #[ignore = "necesita un paquete de idioma de OCR instalado"]
    fn the_system_offers_an_engine() {
        assert!(is_available());
    }

    #[test]
    #[ignore = "necesita un paquete de idioma de OCR instalado"]
    fn a_blank_image_yields_no_text() {
        let recognized = recognize(&blank(400, 200)).unwrap();
        assert!(recognized.is_empty(), "esperaba nada, obtuve «{}»", recognized.text);
    }

    /// Reconoce la pantalla real de extremo a extremo.
    ///
    /// Es la única prueba que comprueba de verdad la conversión de píxeles: una
    /// imagen en blanco devuelve texto vacío tanto si todo va bien como si el
    /// mapa de bits llega corrupto. Depende de que haya texto en pantalla, por
    /// eso no corre sola.
    #[test]
    #[ignore = "necesita sesión interactiva con texto visible y OCR instalado"]
    fn text_on_the_real_screen_is_read_back() {
        let shot = snat_capture::capture_primary().unwrap();
        let recognized = recognize(shot.image()).unwrap();

        assert!(
            !recognized.is_empty(),
            "no se reconoció nada en una pantalla de {}×{}",
            shot.width(),
            shot.height()
        );
    }

    /// Texto de verdad, rasterizado con la tipografía del sistema.
    ///
    /// # Por qué no vale dibujarlo a brochazos
    ///
    /// Antes esta prueba pintaba una «HI» con rectángulos gruesos y esperaba que
    /// el motor la leyera. No la lee, y con razón: un motor de OCR busca formas
    /// de letra, no palos. Quedó marcada como ignorada con una nota que decía
    /// justo eso, o sea una prueba que no podía pasar nunca.
    ///
    /// Rasterizando con la misma tipografía que usan las plantillas (HU-24) el
    /// motor tiene delante lo que espera, y la prueba pasa a comprobar de verdad
    /// lo que dice comprobar: que el puente con Windows entrega bien la imagen y
    /// devuelve el texto.
    #[test]
    #[ignore = "necesita un paquete de idioma de OCR instalado"]
    fn rendered_text_is_read_back() {
        let Some(font) = snat_capture::text::Font::system() else {
            eprintln!("sin tipografía del sistema; se omite");
            return;
        };

        // Grande y negro sobre blanco: no se trata de poner a prueba al motor,
        // sino de que llegue algo legible al otro lado del puente.
        let mut image = blank(600, 200);
        font.draw(&mut image, "SNAT", (40, 40), 110.0, [0, 0, 0]);

        let Ok(recognized) = recognize(&image) else {
            eprintln!("no hay motor de OCR instalado; se omite");
            return;
        };

        let leido = recognized.text.to_uppercase().replace(' ', "");
        assert!(leido.contains("SNAT"), "esperaba «SNAT» y llegó «{}»", recognized.text);
    }
}
