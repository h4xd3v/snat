//! Comandos expuestos al frontend.
//!
//! Cada historia de usuario entra por aquí: el WebView no accede a la pantalla,
//! ni al disco, ni a la configuración salvo a través de estos comandos.

use std::path::PathBuf;

use snat_core::{CaptureKind, Config, Rect};
use tauri::{AppHandle, Emitter as _, Manager as _, State};

use crate::actions::Action;
use crate::error::{AppError, Result};
use crate::events;
use crate::flow::{self, CaptureOutcome, Delivery, Target};
use crate::import::ImportSummary;
use crate::state::AppState;
use crate::{actions, export, hotkeys, overlay};

/// Enumera los monitores conectados (HU-01, multi-monitor).
///
/// # Errors
///
/// Falla si el sistema no reporta monitores activos.
#[tauri::command]
pub fn list_monitors() -> Result<Vec<snat_capture::MonitorInfo>> {
    Ok(snat_capture::list_monitors()?)
}

/// Captura una pantalla completa (HU-01) con los ajustes globales.
///
/// Con `monitor_id` a `None` captura el monitor primario. Devuelve `None` si el
/// usuario canceló durante la cuenta regresiva.
///
/// # Errors
///
/// Falla si la captura, la codificación o el guardado no se pueden completar.
#[tauri::command]
pub async fn capture_screen(
    monitor_id: Option<u32>,
    app: AppHandle,
) -> Result<Option<CaptureOutcome>> {
    let delivery = Delivery::from_config(&app.state::<AppState>().config());
    flow::run(&app, Target::Monitor(monitor_id), delivery).await
}

/// Captura todos los monitores como una sola imagen.
///
/// # Errors
///
/// Igual que [`capture_screen`].
#[tauri::command]
pub async fn capture_desktop(app: AppHandle) -> Result<Option<CaptureOutcome>> {
    let delivery = Delivery::from_config(&app.state::<AppState>().config());
    flow::run(&app, Target::VirtualDesktop, delivery).await
}

/// Abre el overlay para elegir una región (HU-02).
///
/// # Errors
///
/// Falla si el escritorio no se puede congelar o el overlay no se puede abrir.
#[tauri::command]
pub async fn start_region_capture(app: AppHandle) -> Result<()> {
    // Desde el botón de la ventana se entrega según los ajustes; el atajo es
    // el que pide el editor. Ver [`crate::actions::Action::Annotate`].
    overlay::open(&app, overlay::Mode::Region, false).await
}

/// Abre el overlay para elegir una ventana (HU-03).
///
/// # Errors
///
/// Igual que [`start_region_capture`].
#[tauri::command]
pub async fn start_window_capture(app: AppHandle) -> Result<()> {
    overlay::open(&app, overlay::Mode::Window, false).await
}

/// Recorta la región elegida en el overlay y la entrega (HU-02).
///
/// El recorte sale del escritorio ya congelado, no de una captura nueva: por eso
/// el overlay nunca aparece en el resultado.
///
/// # Errors
///
/// Devuelve [`AppError::NoPendingCapture`] si el overlay ya se había cerrado.
#[tauri::command]
pub async fn finish_region_capture(region: Rect, app: AppHandle) -> Result<CaptureOutcome> {
    let state = app.state::<AppState>();
    let pending = state.take_pending().ok_or(AppError::NoPendingCapture)?;
    let config = state.config();

    close_overlay(&app);

    let open_editor = pending.open_editor;
    let indexer = app.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let mut cropped = snat_capture::crop_to(&pending.desktop, region)?;
        if let Some(cursor) = &pending.cursor {
            cursor.blend_into(&mut cropped);
        }
        flow::deliver_and_index(&indexer, &cropped, &config, Delivery::from_config(&config))
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })??;

    announce_capture(&app, &outcome, open_editor);
    Ok(outcome)
}

/// Cuenta a la interfaz que hay una captura nueva, y de qué manera.
///
/// Con `open_editor` se pide el editor y se trae la ventana al frente: es lo
/// que espera quien pulsó un atajo para anotar (HU-33), igual que con «abrir
/// del portapapeles». Sin él, se anuncia como cualquier captura y la interfaz
/// decide según el ajuste «abrir el editor tras capturar».
fn announce_capture(app: &AppHandle, outcome: &CaptureOutcome, open_editor: bool) {
    if open_editor {
        let _ = app.emit(events::OPEN_EDITOR, outcome.clone());
        crate::tray::show_main_window(app);
    } else {
        let _ = app.emit(events::CAPTURE_DONE, outcome.clone());
    }
}

/// Recorta la ventana elegida en el overlay y la entrega (HU-03).
///
/// La imagen sale del escritorio congelado en vez de recapturar la ventana: así
/// el resultado coincide exactamente con lo que el usuario vio resaltado, aunque
/// la ventana se haya movido o cerrado mientras tanto. El puntero, si la
/// configuración lo pide, es el que había al abrir el overlay.
///
/// # Errors
///
/// Devuelve [`AppError::NoPendingCapture`] si el overlay ya se había cerrado.
#[tauri::command]
pub async fn finish_window_capture(window_id: u32, app: AppHandle) -> Result<CaptureOutcome> {
    let state = app.state::<AppState>();
    let pending = state.take_pending().ok_or(AppError::NoPendingCapture)?;
    let config = state.config();

    close_overlay(&app);

    let bounds = pending
        .windows
        .iter()
        .find(|window| window.id == window_id)
        .map(|window| window.bounds)
        .ok_or(snat_capture::CaptureError::WindowNotFound { id: window_id })?;

    let open_editor = pending.open_editor;
    let indexer = app.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let mut cropped = snat_capture::crop_to(&pending.desktop, bounds)?;
        if let Some(cursor) = &pending.cursor {
            cursor.blend_into(&mut cropped);
        }
        flow::deliver_and_index(&indexer, &cropped, &config, Delivery::from_config(&config))
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })??;

    announce_capture(&app, &outcome, open_editor);
    Ok(outcome)
}

/// Cierra el overlay sin capturar nada (Esc).
#[tauri::command]
pub fn cancel_overlay(app: AppHandle) {
    close_overlay(&app);
}

/// Cierra el overlay y devuelve el foco a quien lo tenía.
fn close_overlay(app: &AppHandle) {
    overlay::close(app);
}

/// Cancela la cuenta regresiva en curso (HU-06).
#[tauri::command]
pub fn cancel_countdown(state: State<'_, AppState>) {
    state.cancel_countdown();
}

/// Ejecuta un preset guardado (HU-07).
///
/// No devuelve el resultado: un preset puede abrir el overlay, en cuyo caso la
/// captura llega más tarde por evento.
#[tauri::command]
pub fn run_preset(id: String, app: AppHandle) {
    actions::dispatch(&app, Action::RunPreset(id));
}

/// Lanza una captura del tipo indicado con los ajustes globales.
#[tauri::command]
pub fn run_capture(kind: CaptureKind, app: AppHandle) {
    actions::dispatch(&app, Action::Capture(kind));
}

/// Enumera las ventanas visibles, de la más al frente a la más al fondo.
///
/// # Errors
///
/// Falla si el sistema rechaza la enumeración.
#[tauri::command]
pub fn list_windows() -> Result<Vec<snat_capture::WindowInfo>> {
    Ok(snat_capture::list_windows()?)
}

/// Devuelve la configuración actual.
#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> Config {
    state.config()
}

/// Valida, persiste y adopta una configuración nueva.
///
/// Vuelve a registrar los atajos globales, porque la configuración es donde
/// viven, y avisa al resto de ventanas del cambio.
///
/// # Errors
///
/// Falla si algún valor está fuera de rango o si el archivo no se puede escribir.
#[tauri::command]
pub fn save_config(config: Config, app: AppHandle) -> Result<()> {
    app.state::<AppState>().replace_config(config.clone())?;

    // Atajos y menú de bandeja se derivan de la configuración; si uno de los dos
    // no se puede rehacer, el resto del guardado sigue siendo válido.
    if let Err(err) = hotkeys::reload(&app) {
        tracing::warn!(?err, "no se pudieron recargar los atajos");
    }
    if let Err(err) = crate::tray::refresh(&app) {
        tracing::warn!(?err, "no se pudo refrescar el menú de la bandeja");
    }

    let _ = app.emit(events::CONFIG_CHANGED, config);
    Ok(())
}

/// Guarda o copia la imagen que el editor ha aplanado con sus anotaciones (HU-15).
///
/// A diferencia del resto de comandos, este recibe la imagen entera en el cuerpo
/// binario de la petición y los destinos en las cabeceras. El porqué de esa
/// excepción está en [`crate::export`].
///
/// # Errors
///
/// Devuelve [`AppError::Export`] si el cuerpo no llega como bytes o no tiene un
/// tamaño plausible, y los errores de captura si el PNG no se puede decodificar
/// o la entrega falla.
#[tauri::command]
pub async fn export_edited(
    request: tauri::ipc::Request<'_>,
    app: AppHandle,
) -> Result<CaptureOutcome> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(AppError::Export {
            reason: "se esperaba la imagen en el cuerpo de la petición".to_owned(),
        });
    };
    export::validate(bytes)?;

    let delivery = export::delivery_from(request.headers());
    let config = app.state::<AppState>().config();
    let bytes = bytes.clone();

    // Decodificar un PNG 4K y volver a codificarlo cuesta bastante más que un
    // fotograma; en el hilo de la interfaz congelaría el editor a media edición.
    let indexer = app.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let shot = snat_capture::Screenshot::from_png(&bytes, snat_capture::CaptureSource::Edited)?;
        flow::deliver_and_index(&indexer, &shot, &config, delivery)
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })??;

    tracing::info!(
        saved = outcome.saved_path.is_some(),
        copied = outcome.copied_to_clipboard,
        "edición exportada"
    );
    Ok(outcome)
}

/// Prepara una captura de la biblioteca para abrirla en el editor (HU-15).
///
/// # Por qué hace falta un comando y no basta con la ruta
///
/// El editor carga la imagen con el protocolo `asset:`, que solo alcanza
/// `%TEMP%\snat`. Las capturas viven donde el usuario haya elegido guardarlas
/// —Imágenes, el escritorio, una carpeta de red—, y ampliar el ámbito a eso
/// sería dar al WebView permiso de lectura sobre donde a él le parezca.
///
/// Así que se copia a la carpeta de vistas previas, igual que hace una captura
/// recién hecha, y se devuelve lo mismo que devolvería ella. De ese modo el
/// editor no distingue entre anotar algo que acaba de capturarse y anotar algo
/// de hace una semana: es el mismo camino.
///
/// # Errors
///
/// Devuelve [`AppError::Library`] si la captura ya no está en el índice, y los
/// errores de captura si el archivo se borró o no se puede decodificar.
#[tauri::command]
pub async fn edit_capture(id: i64, app: AppHandle) -> Result<CaptureOutcome> {
    let capture = with_library(&app, |library| library.get(id))?;
    open_for_editing(&app, capture).await
}

/// Las copias temporales de una captura que el visor puede enseñar (HU-25).
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StagedCapture {
    /// La captura tal como se tomó, en `%TEMP%\snat`; hay que pasarla por `convertFileSrc`.
    pub original: PathBuf,
    /// La versión editada aplanada, si la captura tiene una guardada (HU-34).
    pub edited: Option<PathBuf>,
}

/// Deja una captura donde el WebView pueda verla entera, sin abrir el editor.
///
/// Es el «modo visualizar» de la biblioteca: mirar la imagen a tamaño real, y
/// pasar entre la original y la editada, sin convertir cada vistazo en una
/// sesión de anotación. Por el mismo motivo que [`edit_capture`], se copia a la
/// carpeta de vistas previas: el protocolo `asset:` no alcanza la carpeta del
/// usuario, y abrírsela entera al WebView no es aceptable.
///
/// Las dos imágenes van **limpias**: la marca de agua es una capa que el
/// frontend pinta encima, igual que sobre las miniaturas, salvo en las capturas
/// que ya la llevan quemada dentro.
///
/// # Errors
///
/// Devuelve [`AppError::Library`] si la captura ya no está en el índice y
/// [`AppError::Preview`] si alguna copia falla.
#[tauri::command]
pub async fn stage_capture(id: i64, app: AppHandle) -> Result<StagedCapture> {
    let capture = with_library(&app, |library| library.get(id))?;

    tauri::async_runtime::spawn_blocking(move || {
        let original = crate::preview::stage_image(&capture.path)?;
        // Una editada que ya no está en disco no tumba el visor: se enseña la
        // original y se calla la otra, que es lo único que se puede hacer.
        let edited = capture
            .edited
            .as_deref()
            .filter(|path| path.is_file())
            .map(crate::preview::stage_image)
            .transpose()?;

        Ok(StagedCapture { original, edited })
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })?
}

/// Prepara una captura ya indexada para el editor.
///
/// Sale de [`edit_capture`] para que los atajos puedan usar el mismo camino
/// (HU-33): «abrir la última imagen» tiene que dar exactamente lo mismo que
/// pulsar «Anotar» en la galería, y con dos copias de esto acabarían dando
/// cosas distintas.
pub(crate) async fn open_for_editing(
    app: &AppHandle,
    capture: snat_library::Capture,
) -> Result<CaptureOutcome> {
    let id = capture.id;
    let _ = app;

    // Decodificar un PNG grande y volver a escribirlo cuesta; en el hilo de la
    // interfaz se notaría como un tirón al abrir el editor.
    tauri::async_runtime::spawn_blocking(move || {
        let shot = snat_capture::Screenshot::from_file(
            &capture.path,
            snat_capture::CaptureSource::Edited,
        )?;
        let preview_path = crate::preview::write(&shot)?;

        Ok(CaptureOutcome {
            preview_path,
            width: shot.width(),
            height: shot.height(),
            bounds: shot.bounds(),
            source: capture.source,
            captured_at: shot.captured_at().to_rfc3339(),
            // El archivo de la biblioteca, que es donde esta captura vive. Antes
            // iba en blanco —«no se ha guardado nada nuevo»— y el editor no
            // tenía forma de enseñar ni copiar la ruta, que es lo que se pidió:
            // poder seleccionarla y pegarla en otro sitio.
            saved_path: Some(capture.path),
            saved_bytes: Some(capture.bytes),
            copied_to_clipboard: false,
            warning: None,
            // De quién es esta imagen y qué había dibujado encima.
            //
            // Las dos cosas viajan juntas para que abrir el editor sea un solo
            // viaje: si las ediciones se pidieran aparte, habría un instante con
            // la captura ya en pantalla y sin sus anotaciones, y ese parpadeo se
            // lee como «se han perdido».
            capture_id: Some(id),
            edits: capture.edits,
            edited: capture.edited,
        })
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })?
}

// --- Biblioteca (HU-25, HU-26) ---

/// Ejecuta una operación sobre la biblioteca o explica que no está disponible.
pub(crate) fn with_library<T>(
    app: &AppHandle,
    operation: impl FnOnce(&snat_library::Library) -> snat_library::Result<T>,
) -> Result<T> {
    app.state::<AppState>()
        .with_library(operation)
        .ok_or(AppError::NoLibrary)?
        .map_err(AppError::from)
}

/// Busca capturas en la biblioteca (HU-25).
///
/// # Errors
///
/// Devuelve [`AppError::NoLibrary`] si la biblioteca no se pudo abrir al
/// arrancar, y el error de SQLite si la consulta falla.
#[tauri::command]
pub fn search_library(
    query: snat_library::Query,
    app: AppHandle,
) -> Result<Vec<snat_library::Capture>> {
    with_library(&app, |library| library.list(&query))
}

/// Cuántas capturas hay indexadas.
///
/// # Errors
///
/// Igual que [`search_library`].
#[tauri::command]
pub fn count_library(app: AppHandle) -> Result<u32> {
    with_library(&app, snat_library::Library::count)
}

/// Etiquetas en uso, con cuántas capturas tiene cada una (HU-26).
///
/// # Errors
///
/// Igual que [`search_library`].
#[tauri::command]
pub fn list_tags(app: AppHandle) -> Result<Vec<(String, u32)>> {
    with_library(&app, snat_library::Library::tags)
}

/// Marca o desmarca una captura como favorita (HU-26).
///
/// # Errors
///
/// Igual que [`search_library`].
#[tauri::command]
pub fn set_favorite(id: i64, favorite: bool, app: AppHandle) -> Result<()> {
    with_library(&app, |library| library.set_favorite(id, favorite))
}

/// Añade una etiqueta a una captura (HU-26).
///
/// # Errors
///
/// Igual que [`search_library`].
#[tauri::command]
pub fn add_tag(id: i64, tag: String, app: AppHandle) -> Result<()> {
    with_library(&app, |library| library.add_tag(id, &tag))
}

/// Quita una etiqueta de una captura (HU-26).
///
/// Las etiquetas que se quedan sin capturas se recogen aquí mismo, para que la
/// lista de la galería no acumule nombres muertos.
///
/// # Errors
///
/// Igual que [`search_library`].
#[tauri::command]
pub fn remove_tag(id: i64, tag: String, app: AppHandle) -> Result<()> {
    with_library(&app, |library| {
        library.remove_tag(id, &tag)?;
        library.prune_tags()?;
        Ok(())
    })
}

/// Quita una captura de la biblioteca.
///
/// Con `delete_file` borra además el archivo del disco; sin él solo desaparece
/// del índice y la imagen sigue donde estaba.
///
/// # Errors
///
/// Igual que [`search_library`]. Que el archivo no se pueda borrar no impide
/// quitarlo del índice: queda en el log.
#[tauri::command]
pub fn forget_capture(id: i64, delete_file: bool, app: AppHandle) -> Result<()> {
    let capture = with_library(&app, |library| library.get(id))?;

    with_library(&app, |library| library.forget(id))?;
    crate::library::forget_thumbnail(capture.thumbnail.as_deref());
    crate::library::forget_thumbnail(capture.edited_thumbnail.as_deref());
    crate::edited::forget(capture.edited.as_deref());

    if delete_file {
        if let Err(err) = std::fs::remove_file(&capture.path) {
            tracing::warn!(?err, path = %capture.path.display(), "no se pudo borrar la captura");
        }
    } else {
        // El archivo se queda en disco, así que el escaneo de la carpeta lo
        // volvería a encontrar. Anotar que el usuario lo quitó es lo que impide
        // que reaparezca en la galería una y otra vez sin que pueda evitarlo.
        with_library(&app, |library| library.dismiss(&capture.path))?;
    }

    Ok(())
}

/// Quita varias capturas de una vez (HU-31).
///
/// Es lo mismo que [`forget_capture`] repetido, con una diferencia que importa:
/// **un fallo con una no detiene las demás**. Borrar treinta capturas y que la
/// séptima falle no puede dejar veintitrés sin tocar y al usuario sin saber
/// cuáles; se intentan todas y se devuelve cuántas salieron.
///
/// # Errors
///
/// Igual que [`search_library`] si la biblioteca no se puede abrir. Los fallos
/// de una captura concreta van al registro y no cortan la tanda.
#[tauri::command]
pub fn forget_captures(ids: Vec<i64>, delete_file: bool, app: AppHandle) -> Result<usize> {
    let mut quitadas = 0;

    for id in ids {
        match forget_capture(id, delete_file, app.clone()) {
            Ok(()) => quitadas += 1,
            Err(err) => tracing::warn!(?err, id, "no se pudo quitar la captura de la tanda"),
        }
    }

    Ok(quitadas)
}

/// Guarda la edición de una captura sin tocar su archivo (HU-15).
///
/// Lo que se guarda es el documento del editor —las anotaciones, el recorte, los
/// giros—, no una imagen. El archivo de la carpeta sigue siendo el original, y
/// por eso se puede volver a él cuando se quiera.
///
/// # Errors
///
/// Igual que [`search_library`], más la captura inexistente.
#[tauri::command]
pub fn save_edits(id: i64, edits: String, app: AppHandle) -> Result<()> {
    with_library(&app, |library| library.set_edits(id, Some(&edits)))
}

/// Descarta la edición de una captura y la deja como se tomó (HU-15).
///
/// «Volver al original» es olvidar el documento, no restaurar nada: el original
/// nunca dejó de estar ahí. Por eso es inmediato y no puede fallar a medias.
///
/// # Errors
///
/// Igual que [`search_library`], más la captura inexistente.
#[tauri::command]
pub fn discard_edits(id: i64, app: AppHandle) -> Result<()> {
    // La imagen aplanada se va con la edición (HU-34). Primero la ficha, que es
    // lo que la galería consulta; el archivo es una copia derivada y borrarlo
    // después no puede dejar nada a medias.
    let capture = with_library(&app, |library| library.get(id))?;
    with_library(&app, |library| library.set_edits(id, None))?;
    crate::edited::forget(capture.edited.as_deref());
    crate::library::forget_thumbnail(capture.edited_thumbnail.as_deref());
    Ok(())
}

/// Guarda la imagen aplanada de la edición que se acaba de guardar (HU-34).
///
/// El editor la manda justo después de [`save_edits`], con los píxeles ya
/// dibujados: es la única forma de tener «la versión editada» fuera del editor
/// sin un segundo motor de dibujo. El porqué entero está en [`crate::edited`].
///
/// Va con el cuerpo binario de la petición, como [`export_edited`], y por el
/// mismo motivo; la captura a la que pertenece viaja en una cabecera.
///
/// # Errors
///
/// Devuelve [`AppError::Export`] si el cuerpo o la cabecera no valen, los
/// errores de captura si el PNG no se puede decodificar, y los de la biblioteca
/// si la captura ya no existe o no tiene edición guardada.
#[tauri::command]
pub async fn save_edited_image(
    request: tauri::ipc::Request<'_>,
    app: AppHandle,
) -> Result<PathBuf> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(AppError::Export {
            reason: "se esperaba la imagen editada en el cuerpo de la petición".to_owned(),
        });
    };
    export::validate(bytes)?;
    let id = crate::edited::capture_id_from(request.headers())?;
    let bytes = bytes.clone();

    let (path, thumbnail) = tauri::async_runtime::spawn_blocking(move || {
        let shot = snat_capture::Screenshot::from_png(&bytes, snat_capture::CaptureSource::Edited)?;
        let path = crate::edited::write(id, &shot)?;
        // La miniatura sale de la misma imagen ya decodificada: es lo que
        // permite ver la galería «en su versión editada» sin volver a abrir
        // cada archivo.
        let thumbnail = crate::edited::write_thumbnail(id, &shot);
        Ok::<_, AppError>((path, thumbnail))
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })??;

    with_library(&app, |library| {
        library.set_edited(id, Some(&path))?;
        library.set_edited_thumbnail(id, thumbnail.as_deref())
    })?;
    tracing::info!(id, path = %path.display(), "imagen editada guardada");
    Ok(path)
}

/// Rellena las miniaturas editadas que falten (HU-34).
///
/// Las ediciones guardadas antes de que existiera la miniatura tienen imagen
/// pero no miniatura, y sin ella la vista «ediciones» de la galería enseñaría
/// el original como si no estuvieran editadas. Se recorren las que faltan, se
/// escribe cada miniatura desde la imagen aplanada y se anota. Devuelve
/// cuántas se rellenaron.
///
/// Lo pide la galería al encender la vista. Es idempotente y barato cuando no
/// falta ninguna: una consulta que devuelve cero filas.
///
/// # Errors
///
/// Igual que [`search_library`]. Una imagen que ya no está en disco se salta
/// y queda en el registro; no corta a las demás.
#[tauri::command]
pub async fn refresh_edited_thumbnails(app: AppHandle) -> Result<usize> {
    let pendientes = with_library(&app, snat_library::Library::without_edited_thumbnail)?;
    if pendientes.is_empty() {
        return Ok(0);
    }

    let hechas = tauri::async_runtime::spawn_blocking(move || {
        let mut hechas = Vec::new();
        for capture in pendientes {
            let Some(edited) = capture.edited.as_deref() else { continue };
            match snat_capture::Screenshot::from_file(edited, snat_capture::CaptureSource::Edited) {
                Ok(shot) => {
                    if let Some(thumbnail) = crate::edited::write_thumbnail(capture.id, &shot) {
                        hechas.push((capture.id, thumbnail));
                    }
                }
                Err(err) => {
                    tracing::warn!(?err, id = capture.id, "la imagen editada no se pudo leer");
                }
            }
        }
        hechas
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })?;

    let total = hechas.len();
    for (id, thumbnail) in hechas {
        // Si la captura se borró entre tanto, la miniatura queda huérfana en
        // disco y nada más: no vale la pena fallar por eso.
        if let Err(err) =
            with_library(&app, |library| library.set_edited_thumbnail(id, Some(&thumbnail)))
        {
            tracing::debug!(?err, id, "no se pudo anotar la miniatura editada");
        }
    }

    tracing::info!(total, "miniaturas editadas rellenadas");
    Ok(total)
}

// --- Imágenes de código (HU-39) ---

/// Guarda la imagen de un bloque de código y la anota en la biblioteca.
///
/// El PNG viaja por el cuerpo de la petición, como [`export_edited`] y por lo
/// mismo. La cabecera `x-snat-capture-id` dice qué imagen se está actualizando;
/// sin ella es una imagen nueva.
///
/// El fragmento de código **no** viaja aquí: va en [`save_snippet`], porque una
/// petición con cuerpo binario no admite además argumentos con nombre y el
/// código no cabe con holgura en una cabecera. El orden lo decide la pantalla:
/// al actualizar guarda primero el texto, que es la verdad de la que sale la
/// imagen.
///
/// # Errors
///
/// Devuelve [`AppError::Export`] si el cuerpo no es una imagen aceptable,
/// [`AppError::NoLibrary`] si no hay biblioteca donde anotarla —sin ficha no se
/// podría volver a editar el código— y el error de captura si el PNG no se
/// puede decodificar o escribir.
#[tauri::command]
pub async fn save_code_image(
    request: tauri::ipc::Request<'_>,
    app: AppHandle,
) -> Result<crate::codigo::ImagenDeCodigo> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(AppError::Export {
            reason: "se esperaba la imagen de código en el cuerpo de la petición".to_owned(),
        });
    };
    export::validate(bytes)?;

    let id = crate::codigo::id_opcional(request.headers())?;
    let bytes = bytes.clone();
    let config = app.state::<AppState>().config();
    let destino = app.clone();

    // Decodificar el PNG, escribirlo y sacarle miniatura cuesta bastante más que
    // un fotograma; en el hilo de la interfaz se vería como un tirón al guardar.
    tauri::async_runtime::spawn_blocking(move || {
        crate::codigo::guarda(&destino, &bytes, id, &config)
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })?
}

/// Guarda el fragmento de código del que salió una imagen (HU-39).
///
/// Es lo que permite reabrirla, cambiar el texto y regenerar el PNG. Pasar
/// `None` deja la imagen como una captura cualquiera.
///
/// # Errors
///
/// Igual que [`save_edits`]: falla si la biblioteca no está disponible o si la
/// imagen ya no está indexada.
#[tauri::command]
pub fn save_snippet(id: i64, snippet: Option<String>, app: AppHandle) -> Result<()> {
    with_library(&app, |library| library.set_snippet(id, snippet.as_deref()))?;
    tracing::info!(id, guardado = snippet.is_some(), "fragmento de código");
    Ok(())
}

/// El WebView devuelve el PNG renderizado para el puente MCP (HU-39).
#[tauri::command]
pub fn puente_respuesta(request: tauri::ipc::Request<'_>, app: AppHandle) -> Result<()> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        app.state::<crate::puente::PuenteSlot>()
            .entrega(Err("se esperaba la imagen en el cuerpo de la petición".to_owned()));
        return Ok(());
    };
    app.state::<crate::puente::PuenteSlot>().entrega(Ok(bytes.clone()));
    Ok(())
}

/// El WebView informa de un error al renderizar para el puente MCP (HU-39).
#[tauri::command]
pub fn puente_error(error: String, app: AppHandle) -> Result<()> {
    app.state::<crate::puente::PuenteSlot>().entrega(Err(error));
    Ok(())
}

// Aquí vivían `count_without_watermark` y `apply_watermark_to_library`, que
// estampaban la marca en las capturas ya guardadas reescribiendo el archivo.
//
// Se retiraron porque hacían justo lo contrario de lo que se pide ahora: la
// marca es una configuración que se enciende y se apaga, así que no puede
// modificar la imagen. Y el daño no fue teórico —599 capturas quedaron con la
// marca estampada sin posible vuelta atrás—, que es la razón de que no quede
// aquí ni desconectado por si acaso.
//
// Lo que hace su trabajo ahora es la composición al vuelo: ver `flow::stamped`
// y la capa de la galería.

// --- Espacios de trabajo (HU-31) ---

/// Los espacios de trabajo, con cuántas capturas tiene cada uno y cuál está activo.
///
/// # Errors
///
/// Igual que [`search_library`].
#[tauri::command]
pub fn list_workspaces(app: AppHandle) -> Result<Vec<snat_library::Workspace>> {
    with_library(&app, snat_library::Library::workspaces)
}

/// Crea un espacio de trabajo vacío y devuelve su identificador.
///
/// No lo activa: eso lo pide la interfaz aparte, con [`set_active_workspace`],
/// para que crear uno no deje la galería en blanco de golpe.
///
/// # Errors
///
/// Igual que [`search_library`], más el nombre en blanco, demasiado largo o ya
/// usado por otro espacio.
#[tauri::command]
pub fn create_workspace(name: String, app: AppHandle) -> Result<i64> {
    with_library(&app, |library| library.create_workspace(&name))
}

/// Cambia el nombre de un espacio de trabajo.
///
/// # Errors
///
/// Igual que [`create_workspace`], más el espacio inexistente.
#[tauri::command]
pub fn rename_workspace(id: i64, name: String, app: AppHandle) -> Result<()> {
    with_library(&app, |library| library.rename_workspace(id, &name))
}

/// Borra un espacio de trabajo sin tocar sus capturas.
///
/// Cerrar un trabajo no es tirar sus imágenes: se quedan en la biblioteca, sin
/// espacio. Si era el activo, se deja de trabajar en ninguno.
///
/// # Errors
///
/// Igual que [`search_library`], más el espacio inexistente.
#[tauri::command]
pub fn delete_workspace(id: i64, app: AppHandle) -> Result<()> {
    with_library(&app, |library| library.delete_workspace(id))
}

/// Elige en qué espacio se trabaja, o en ninguno con `null`.
///
/// Desde ese momento, todo lo que entre en la biblioteca —capturas,
/// importaciones, imágenes de código— cae en ese espacio. Lo que ya estaba no
/// se mueve.
///
/// # Errors
///
/// Igual que [`search_library`], más el espacio inexistente.
#[tauri::command]
pub fn set_active_workspace(id: Option<i64>, app: AppHandle) -> Result<()> {
    with_library(&app, |library| library.set_active_workspace(id))
}

/// Cuántas capturas no están en ningún espacio de trabajo.
///
/// Es el número de la última sección de la vista por espacios: las que quedaron
/// fuera de todos no tienen fila en [`list_workspaces`] que lo lleve.
///
/// # Errors
///
/// Igual que [`search_library`].
#[tauri::command]
pub fn count_without_workspace(app: AppHandle) -> Result<u32> {
    with_library(&app, snat_library::Library::count_without_workspace)
}

/// Mueve capturas a un espacio de trabajo, o las saca de todos con `null`.
///
/// Dice cuántas cambiaron de sitio de verdad: las que ya estaban no cuentan.
///
/// # Errors
///
/// Igual que [`search_library`]. Si alguna captura ya no está indexada no se
/// mueve ninguna, para no dejar el trabajo a medias.
#[tauri::command]
pub fn move_to_workspace(workspace: Option<i64>, ids: Vec<i64>, app: AppHandle) -> Result<usize> {
    with_library(&app, |library| library.move_to_workspace(workspace, &ids))
}

/// Trae a la biblioteca las imágenes indicadas (HU-25).
///
/// Es lo que hay detrás del botón «Importar imágenes…» y de soltar archivos
/// sobre la ventana. Sirve para anotar imágenes que Snat no capturó: sin una
/// ficha en la biblioteca no hay identificador, y sin identificador el editor
/// no se puede abrir.
///
/// Las que fallen no cortan al resto; vuelven en el resumen con su motivo.
///
/// # Errors
///
/// Devuelve [`AppError::NoLibrary`] si la biblioteca no está disponible.
#[tauri::command]
pub async fn import_images(paths: Vec<PathBuf>, app: AppHandle) -> Result<ImportSummary> {
    // Decodificar varias imágenes grandes bloquearía la interfaz mientras dura.
    tauri::async_runtime::spawn_blocking(move || crate::import::import_paths(&app, &paths))
        .await
        .map_err(|err| AppError::Task { reason: err.to_string() })?
}

/// Los logos guardados para la marca de agua (HU-32).
///
/// # Errors
///
/// Devuelve [`AppError::Io`] si la carpeta existe pero no se puede leer.
#[tauri::command]
pub fn list_logos() -> Result<Vec<crate::logos::Logo>> {
    crate::logos::list()
}

/// Guarda un logo nuevo y devuelve el que quedó (HU-32).
///
/// El archivo se **copia** a la carpeta de logos: referenciar el original haría
/// que la marca dejara de salir el día que el usuario moviera esa carpeta.
///
/// # Errors
///
/// Falla si el archivo no es una imagen que se pueda decodificar o si no se
/// puede copiar.
#[tauri::command]
pub async fn add_logo(path: PathBuf, app: AppHandle) -> Result<crate::logos::Logo> {
    // Decodificar y copiar un PNG grande no debe congelar los ajustes.
    let logo = tauri::async_runtime::spawn_blocking(move || crate::logos::add(&path))
        .await
        .map_err(|err| AppError::Task { reason: err.to_string() })??;

    let _ = app;
    Ok(logo)
}

/// Borra un logo guardado (HU-32).
///
/// Si era el que estaba elegido para la marca, la marca se queda **sin logo y
/// apagada**: dejarla encendida apuntando a algo que ya no existe haría que
/// cada captura escribiera un aviso en el registro sin que el usuario lo viera.
///
/// # Errors
///
/// Falla si el archivo no se puede borrar o si la configuración no se puede
/// guardar.
#[tauri::command]
pub fn remove_logo(name: String, app: AppHandle) -> Result<()> {
    crate::logos::remove(&name)?;

    let state = app.state::<AppState>();
    let mut config = state.config();
    if config.watermark.logo.as_deref() == Some(name.as_str()) {
        config.watermark.logo = None;
        config.watermark.enabled = false;
        state.replace_config(config.clone())?;
        let _ = app.emit(events::CONFIG_CHANGED, config);
    }

    Ok(())
}

/// Indexa las imágenes de la carpeta de capturas que aún no estén en la galería.
///
/// Lo llama la galería al abrirse, para que copiar una imagen en la carpeta de
/// salida baste para verla ahí. Deja fuera lo que ya conoce y lo que el usuario
/// retiró: ver [`crate::import::scan`].
///
/// # Errors
///
/// Devuelve [`AppError::NoLibrary`] sin biblioteca y [`AppError::Io`] si la
/// carpeta no se puede leer.
#[tauri::command]
pub async fn scan_capture_folder(app: AppHandle) -> Result<ImportSummary> {
    let folder = app.state::<AppState>().config().output.directory;

    tauri::async_runtime::spawn_blocking(move || crate::import::scan(&app, &folder))
        .await
        .map_err(|err| AppError::Task { reason: err.to_string() })?
}

/// Extrae el texto de una captura y lo guarda en su ficha (HU-23).
///
/// Es lo que convierte la biblioteca en algo que se puede buscar por lo que
/// *ponía* dentro de la captura, no solo por su nombre. El texto se persiste
/// para no volver a reconocer lo mismo cada vez que se busca.
///
/// # Errors
///
/// Devuelve [`AppError::NoLibrary`] sin biblioteca, [`AppError::Ocr`] si
/// Windows no tiene idioma de reconocimiento instalado o el motor falla, y un
/// error de captura si el archivo ya no se puede leer.
#[tauri::command]
pub async fn recognize_text(id: i64, app: AppHandle) -> Result<String> {
    let capture = with_library(&app, |library| library.get(id))?;

    // Decodificar la imagen y reconocerla cuesta cientos de milisegundos; en el
    // hilo de la interfaz congelaría la galería.
    let recognized = tauri::async_runtime::spawn_blocking(move || {
        let shot = snat_capture::Screenshot::from_file(
            &capture.path,
            snat_capture::CaptureSource::Region,
        )?;
        Ok::<_, AppError>(snat_ocr::recognize(shot.image())?)
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })??;

    with_library(&app, |library| library.set_text(id, &recognized.text))?;

    tracing::info!(id, characters = recognized.text.len(), "texto extraído de una captura");
    Ok(recognized.text)
}

/// `true` si el sistema puede reconocer texto (HU-23).
///
/// La interfaz lo consulta para no ofrecer un botón que va a fallar.
#[tauri::command]
pub fn ocr_available() -> bool {
    snat_ocr::is_available()
}

/// Abre un archivo con la aplicación predeterminada del sistema.
///
/// La galería lo usa para ver una captura a tamaño completo: la imagen vive en
/// la carpeta que elija el usuario, y darle al WebView acceso a toda esa carpeta
/// solo para enseñarla sería un precio demasiado alto.
///
/// # Errors
///
/// Falla si la ruta no existe o el sistema no sabe con qué abrirla.
#[tauri::command]
pub fn open_path(path: PathBuf, app: AppHandle) -> Result<()> {
    use tauri_plugin_opener::OpenerExt as _;

    app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(|err| AppError::Opener {
        path: path.display().to_string(),
        reason: err.to_string(),
    })
}

/// Copia una captura al portapapeles a demanda, desde su archivo.
///
/// Lo usan el botón «Copiar» de la vista de resultado y el del panel de detalle
/// de la biblioteca: hasta ahora una captura solo llegaba al portapapeles si el
/// ajuste automático estaba puesto, y no había forma de copiar una ya hecha.
///
/// # La marca de agua, y por qué el frontend decide si se pone
///
/// Copiar es sacar la imagen de Snat, así que debe llevar la marca configurada
/// —igual que el PDF o el portapapeles de una captura recién hecha—. Pero según
/// de dónde venga la ruta, la marca ya puede estar o no:
///
///   - En la vista de resultado la ruta es la vista previa, que **ya** se
///     compuso con la marca. Recomponerla pondría dos, así que se copia tal
///     cual: `apply_watermark = false`.
///   - En la biblioteca la ruta es el archivo original, **limpio** —la marca es
///     una capa que solo se ve en pantalla—, así que hay que componerla al
///     copiar: `apply_watermark = true`. Salvo en las capturas que ya la llevan
///     quemada dentro, donde el frontend pasa `false` para no duplicarla.
///
/// # Errors
///
/// Devuelve [`AppError::Capture`] si el archivo no se puede leer, y el error del
/// portapapeles si otra aplicación lo tiene tomado.
#[tauri::command]
pub async fn copy_capture(path: PathBuf, apply_watermark: bool, app: AppHandle) -> Result<()> {
    let config = app.state::<AppState>().config();
    copy_file_to_clipboard(path, apply_watermark, config).await
}

/// Copia al portapapeles **la captura tal como se tomó** (HU-34).
///
/// Es el «copiar original» de la galería, del editor y de la vista de resultado
/// cuando la captura está en la biblioteca. Resuelve desde la ficha en vez de
/// recibir la ruta para que las tres pantallas hagan exactamente lo mismo: leer
/// el archivo limpio y componerle la marca, salvo en las capturas que ya la
/// llevan quemada dentro.
///
/// # Errors
///
/// Igual que [`search_library`] si la captura ya no está indexada, y los de
/// [`copy_capture`].
#[tauri::command]
pub async fn copy_capture_original(id: i64, app: AppHandle) -> Result<()> {
    let capture = with_library(&app, |library| library.get(id))?;
    let config = app.state::<AppState>().config();
    copy_file_to_clipboard(capture.path, capture.watermark.is_none(), config).await
}

/// Copia al portapapeles **la versión editada** de una captura (HU-34).
///
/// La imagen sale de la copia aplanada que el editor dejó al guardar la edición
/// (ver [`crate::edited`]). Lleva la misma marca que el original, y por la
/// misma regla: se compone al copiar, salvo que el archivo ya la traiga dentro.
///
/// # Errors
///
/// Devuelve [`AppError::NoEdition`] si la captura no tiene ninguna edición
/// guardada —o la tiene de una versión de Snat que todavía no aplanaba la
/// imagen—, y los de [`copy_capture`] si el archivo no se puede leer.
#[tauri::command]
pub async fn copy_capture_edited(id: i64, app: AppHandle) -> Result<()> {
    let capture = with_library(&app, |library| library.get(id))?;
    let Some(edited) = capture.edited else {
        return Err(AppError::NoEdition { id });
    };
    let config = app.state::<AppState>().config();
    copy_file_to_clipboard(edited, capture.watermark.is_none(), config).await
}

/// Lee un archivo de imagen y lo deja en el portapapeles, con o sin la marca.
///
/// Fuera del hilo de la interfaz: decodificar un PNG grande y componerle la
/// marca tarda lo bastante como para notarse.
async fn copy_file_to_clipboard(
    path: PathBuf,
    apply_watermark: bool,
    config: Config,
) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let shot =
            snat_capture::Screenshot::from_file(&path, snat_capture::CaptureSource::Imported)?;

        // `watermarked` ya respeta si la marca está encendida y si hay logo; el
        // `apply_watermark` de aquí solo distingue «este archivo está limpio» de
        // «este archivo ya la trae».
        let marcada = if apply_watermark { flow::watermarked(&shot, &config) } else { None };
        let visible = marcada.as_ref().unwrap_or(&shot);

        snat_capture::copy_image(visible)?;
        Ok::<_, AppError>(())
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })?
}

/// Deja un texto en el portapapeles: la ruta de una captura, normalmente.
///
/// Va por el backend y no por `navigator.clipboard` porque el WebView sirve la
/// interfaz desde un origen que no cuenta como seguro, y ahí el navegador no
/// da acceso al portapapeles.
///
/// # Errors
///
/// Devuelve el error del portapapeles si otra aplicación lo tiene tomado.
#[tauri::command]
pub fn copy_text(text: String) -> Result<()> {
    snat_capture::copy_text(&text)?;
    Ok(())
}

/// Abre el Explorador de Windows con el archivo indicado seleccionado.
///
/// # Errors
///
/// Falla si la ruta no existe o el Explorador no se puede lanzar.
#[tauri::command]
pub fn reveal_in_explorer(path: PathBuf, app: AppHandle) -> Result<()> {
    use tauri_plugin_opener::OpenerExt as _;

    app.opener().reveal_item_in_dir(&path).map_err(|err| AppError::Opener {
        path: path.display().to_string(),
        reason: err.to_string(),
    })
}

/// Captura una ventana entera recorriéndola de arriba abajo (HU-04).
///
/// Devuelve `None` si el usuario canceló durante la cuenta regresiva.
///
/// # Errors
///
/// Falla si la ventana ya no existe o si los fotogramas no se pueden unir,
/// cosa que ocurre cuando el contenido salta mientras se captura.
#[tauri::command]
pub async fn capture_scrolling(window_id: u32, app: AppHandle) -> Result<Option<CaptureOutcome>> {
    let config = app.state::<AppState>().config();
    let delivery = Delivery::from_config(&config);

    // Snat no debe salir en la captura, y recorrer la página lleva segundos.
    let indexer = app.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let page =
            snat_capture::capture_scrolling(window_id, &snat_capture::ScrollOptions::default())?;
        flow::deliver_and_index(&indexer, &page, &config, delivery)
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })??;

    let _ = app.emit(events::CAPTURE_DONE, outcome.clone());
    Ok(Some(outcome))
}

/// Exporta varias capturas de la biblioteca a un solo PDF (HU-29).
///
/// Es lo que convierte una etiqueta en un documento: filtras la galería y te
/// llevas todo lo que salga en un archivo, una captura por página.
///
/// # Errors
///
/// Devuelve [`AppError::NoLibrary`] sin biblioteca, [`AppError::Export`] si no
/// se pidió ninguna captura, y un error de captura si algún archivo ya no se
/// puede leer o el PDF no se puede escribir.
#[tauri::command]
pub async fn export_pdf(ids: Vec<i64>, app: AppHandle) -> Result<PathBuf> {
    if ids.is_empty() {
        return Err(AppError::Export { reason: "no hay ninguna captura que exportar".to_owned() });
    }

    let mut sources = Vec::with_capacity(ids.len());
    for id in ids {
        sources.push(with_library(&app, |library| library.get(id))?);
    }

    let config = app.state::<AppState>().config();
    let destination =
        config.output.directory.join(format!("{}.pdf", pdf_stem(&config, sources.len())));

    // Cargar varias capturas y comprimirlas cuesta segundos; en el hilo de la
    // interfaz dejaría la galería congelada.
    tauri::async_runtime::spawn_blocking(move || {
        let mut pages = Vec::with_capacity(sources.len());
        for capture in &sources {
            let pagina = snat_capture::Screenshot::from_file(
                &capture.path,
                snat_capture::CaptureSource::Region,
            )?;

            // Con la marca puesta: un PDF es de lo más habitual que se manda a
            // otra persona, y los archivos de la carpeta están limpios a
            // propósito. Sin esto, activar la marca no serviría de nada
            // justamente donde más falta hace.
            pages.push(flow::watermarked(&pagina, &config).unwrap_or(pagina));
        }

        let borrowed: Vec<&snat_capture::Screenshot> = pages.iter().collect();
        snat_capture::write_pdf(&borrowed, &destination)?;
        Ok::<_, AppError>(destination)
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })?
}

/// Combina varias capturas en una sola imagen (HU-21).
///
/// El resultado entra por el mismo camino que una captura recién hecha: se
/// entrega según los ajustes, se indexa en la biblioteca y se puede anotar. Es
/// una captura más, no un archivo aparte.
///
/// El orden es el que trae `ids`, que es el que el usuario ve en la galería.
///
/// # Errors
///
/// Devuelve [`AppError::Export`] sin capturas que combinar, [`AppError::Capture`]
/// si alguna ya no se puede leer, y lo que falle la entrega.
#[tauri::command]
pub async fn combine_captures(
    ids: Vec<i64>,
    options: snat_capture::CollageOptions,
    app: AppHandle,
) -> Result<CaptureOutcome> {
    if ids.len() < 2 {
        return Err(AppError::Export {
            reason: "hacen falta al menos dos capturas para combinarlas".to_owned(),
        });
    }

    let mut sources = Vec::with_capacity(ids.len());
    for id in ids {
        sources.push(with_library(&app, |library| library.get(id))?);
    }

    let config = app.state::<AppState>().config();
    let indexer = app.clone();

    // Cargar varias capturas grandes y componerlas cuesta segundos.
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let mut images = Vec::with_capacity(sources.len());
        for capture in &sources {
            images.push(
                snat_capture::Screenshot::from_file(
                    &capture.path,
                    snat_capture::CaptureSource::Region,
                )?
                .into_image(),
            );
        }

        let combined = snat_capture::combine(&images, &options)?;
        let bounds = Rect::new(0, 0, combined.width(), combined.height());
        let shot =
            snat_capture::Screenshot::new(combined, bounds, snat_capture::CaptureSource::Combined);

        flow::deliver_and_index(&indexer, &shot, &config, Delivery::from_config(&config))
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })??;

    let _ = app.emit(events::CAPTURE_DONE, outcome.clone());
    Ok(outcome)
}

/// Nombre del PDF, derivado de la plantilla de las capturas.
///
/// Se le añade el número de páginas porque un PDF de una etiqueta entera no se
/// distingue de otro por la hora, y así se ve de un vistazo cuál es cuál.
fn pdf_stem(config: &Config, pages: usize) -> String {
    let named = config.output.resolve_filename(chrono::Local::now(), Some("Album"));
    let stem = named.strip_suffix(&format!(".{}", config.output.format.extension()));

    format!("{}_{pages}p", stem.unwrap_or(&named))
}

/// Lo menos que puede durar una imagen en un montaje.
///
/// Por debajo de una décima de segundo no se ve, y una duración de cero haría
/// que FFmpeg pidiera una cadencia infinita.
const MIN_SLIDE: std::time::Duration = std::time::Duration::from_millis(100);

/// Convierte unos segundos que llegan de la interfaz en una duración.
///
/// # Por qué no vale `Duration::from_secs_f64` a secas
///
/// **Entra en pánico** si el numero no es finito o no cabe en una `Duration`, y
/// con `panic = "abort"` eso cerraba Snat entero. Los segundos vienen de la
/// interfaz —de la línea de tiempo, de un campo de texto— y un `Infinity` sale
/// de dividir entre cero en JavaScript sin que nadie lo note.
///
/// `f64::max` no basta: neutraliza el `NaN`, pero deja pasar `+inf` y un finito
/// descomunal como `1e20`.
///
/// # Errors
///
/// Devuelve [`AppError::Export`] si el número no sirve como duración.
fn duracion(seconds: f64, campo: &str) -> Result<std::time::Duration> {
    // Un día. Nada de lo que hace Snat dura tanto, y por encima de eso el
    // usuario se ha equivocado escribiendo.
    const TOPE: f64 = 24.0 * 60.0 * 60.0;

    if !seconds.is_finite() || !(0.0..=TOPE).contains(&seconds) {
        return Err(AppError::Export {
            reason: format!("{campo}: {seconds} no es una duración válida"),
        });
    }

    Ok(std::time::Duration::from_secs_f64(seconds))
}

/// Monta un vídeo a partir de varias capturas (HU-14).
///
/// El archivo va a la carpeta de las grabaciones, porque es un vídeo y es donde
/// el usuario espera encontrarlo.
///
/// `seconds` es lo que dura **cada** imagen. El montaje sale mudo; la narración
/// se graba después sobre él, con [`start_narration`].
///
/// # Errors
///
/// Devuelve [`AppError::Export`] con menos de dos capturas, [`AppError::Record`]
/// si alguna imagen ya no está o si FFmpeg falla.
#[tauri::command]
pub async fn build_slideshow(ids: Vec<i64>, seconds: f64, app: AppHandle) -> Result<PathBuf> {
    if ids.len() < 2 {
        return Err(AppError::Export {
            reason: "hacen falta al menos dos capturas para montar un vídeo".to_owned(),
        });
    }

    let mut images = Vec::with_capacity(ids.len());
    for id in ids {
        images.push(with_library(&app, |library| library.get(id))?.path);
    }

    let config = app.state::<AppState>().config();
    let destination = config.video.directory.join(format!("{}.mp4", slideshow_stem(&config)));
    let options = snat_record::SlideshowOptions {
        each: duracion(seconds, "duración de cada imagen")?.max(MIN_SLIDE),
        quality: config.video.quality,
        ..Default::default()
    };

    // Codificar varias capturas grandes cuesta segundos.
    let built = tauri::async_runtime::spawn_blocking(move || {
        snat_record::build_slideshow(&images, &options, &destination)
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })??;

    // Sin avisar de «captura hecha»: lo que sale es un vídeo, y ese evento manda
    // a la interfaz a la pestaña de captura, cerrando la galería desde la que se
    // acaba de pedir esto.
    Ok(built)
}

/// A qué servidor iría una captura si se subiera (HU-28).
///
/// Devuelve `None` si no hay servicio configurado, que es como viene de fábrica.
/// La interfaz lo usa para dos cosas: decidir si ofrece el botón, y **decir a
/// dónde va** antes de mandar nada. Es la única función de Snat que saca las
/// capturas del equipo, así que conviene que no sorprenda a nadie.
#[tauri::command]
pub fn upload_target(app: AppHandle) -> Option<String> {
    app.state::<AppState>().config().upload.host()
}

/// Sube una captura y devuelve su enlace (HU-28).
///
/// El enlace se copia además al portapapeles, que es para lo que se pide.
///
/// # Errors
///
/// Devuelve [`AppError::Upload`] si no hay servicio configurado, si el servidor
/// rechaza la subida o si su respuesta no lleva el enlace donde dicen los
/// ajustes. Devuelve [`AppError::Library`] si la captura ya no está.
#[tauri::command]
pub async fn upload_capture(id: i64, app: AppHandle) -> Result<String> {
    let capture = with_library(&app, |library| library.get(id))?;
    let config = app.state::<AppState>().config().upload;

    // La petición puede tardar; bloquear el hilo principal dejaría la ventana
    // parada mientras sube.
    let link =
        tauri::async_runtime::spawn_blocking(move || crate::upload::send(&config, &capture.path))
            .await
            .map_err(|err| AppError::Task { reason: err.to_string() })??;

    // Copiar el enlace es el objeto de la historia: lo que se quiere es pegarlo
    // en algún sitio, no leerlo.
    snat_capture::copy_text(&link)?;

    Ok(link)
}

/// Las cámaras que el sistema ve ahora mismo (HU-09).
///
/// La lista sale vacía si no hay ninguna, que es un caso corriente y no un
/// fallo. La interfaz lo usa para poblar el desplegable de los ajustes.
#[tauri::command]
pub async fn cameras() -> Vec<snat_record::camera::Device> {
    // Consultar Media Foundation tarda décimas y bloquear el hilo principal ahí
    // dejaría la ventana parada al abrir los ajustes.
    tauri::async_runtime::spawn_blocking(snat_record::camera::available).await.unwrap_or_default()
}

/// Deja el montaje donde el WebView pueda reproducirlo (HU-14).
///
/// Devuelve la ruta de una copia en `%TEMP%\snat`, que es lo único que el
/// protocolo `asset:` alcanza. Ver [`crate::preview::stage_video`].
///
/// # Errors
///
/// Devuelve [`AppError::Preview`] si la copia falla.
#[tauri::command]
pub async fn stage_video(path: PathBuf) -> Result<PathBuf> {
    tauri::async_runtime::spawn_blocking(move || crate::preview::stage_video(&path))
        .await
        .map_err(|err| AppError::Task { reason: err.to_string() })?
}

/// Empieza a narrar sobre un montaje (HU-14).
///
/// Graba el micrófono mientras el usuario ve el vídeo. El montaje no se toca
/// hasta que se llame a [`stop_narration`].
///
/// # Errors
///
/// Devuelve [`AppError::Record`] si no hay micrófono, si lo tiene cogido otro
/// programa o si ya se estaba narrando.
#[tauri::command]
pub async fn start_narration(path: PathBuf, app: AppHandle) -> Result<()> {
    // Abrir el dispositivo tarda cerca de un segundo y bloquear el hilo
    // principal ahí congelaría la ventana justo antes de empezar a hablar.
    let narration =
        tauri::async_runtime::spawn_blocking(move || snat_record::Narration::start(&path))
            .await
            .map_err(|err| AppError::Task { reason: err.to_string() })??;

    app.state::<AppState>().set_narration(narration)?;
    Ok(())
}

/// Corta la narración y la deja dentro del montaje (HU-14).
///
/// Devuelve la ruta del vídeo, que es la misma de antes: el sonido se mete en el
/// archivo que el usuario ya tenía.
///
/// # Errors
///
/// Devuelve [`AppError::Record`] si no se estaba narrando o si el multiplexado
/// falla; en ese caso el montaje se queda como estaba.
#[tauri::command]
pub async fn stop_narration(app: AppHandle) -> Result<PathBuf> {
    let narration = app.state::<AppState>().take_narration().ok_or(AppError::Record(
        snat_record::RecordError::WrongState { action: "detener la narración" },
    ))?;

    // Multiplexar recorre el vídeo entero; en un montaje largo son segundos.
    tauri::async_runtime::spawn_blocking(move || narration.finish())
        .await
        .map_err(|err| AppError::Task { reason: err.to_string() })?
        .map_err(Into::into)
}

/// Corta la narración y la tira (HU-14).
///
/// Para cuando la toma no ha salido bien. El montaje no se toca.
#[tauri::command]
pub fn cancel_narration(app: AppHandle) {
    if let Some(narration) = app.state::<AppState>().take_narration() {
        narration.cancel();
    }
}

/// Una plantilla tal como la ve la interfaz.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateInfo {
    pub id: String,
    pub label: String,
    pub hint: String,
    /// Mínimo de capturas que acepta.
    pub min: usize,
    /// Máximo de capturas que acepta.
    pub max: usize,
    /// `true` si usa el título.
    pub wants_title: bool,
}

/// Las plantillas de composición disponibles (HU-24).
///
/// La interfaz dibuja la lista a partir de esto y usa el mínimo y el máximo para
/// no ofrecer lo que no cabe.
#[tauri::command]
pub fn composition_templates() -> Vec<TemplateInfo> {
    snat_capture::Template::all()
        .iter()
        .map(|template| {
            let (min, max) = template.accepts();
            TemplateInfo {
                id: template.id().to_owned(),
                label: template.label().to_owned(),
                hint: template.hint().to_owned(),
                min,
                max,
                wants_title: template.wants_title(),
            }
        })
        .collect()
}

/// Monta varias capturas con una plantilla (HU-24).
///
/// El resultado entra por el mismo camino que una captura recién hecha, igual
/// que al combinar: se entrega, se indexa y se puede anotar.
///
/// # Errors
///
/// Devuelve [`AppError::Capture`] si el número de capturas no le sirve a la
/// plantilla o si alguna ya no se puede leer.
#[tauri::command]
pub async fn apply_template(
    ids: Vec<i64>,
    template: snat_capture::Template,
    title: String,
    app: AppHandle,
) -> Result<CaptureOutcome> {
    let mut sources = Vec::with_capacity(ids.len());
    for id in ids {
        sources.push(with_library(&app, |library| library.get(id))?);
    }

    let config = app.state::<AppState>().config();
    let indexer = app.clone();

    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let mut images = Vec::with_capacity(sources.len());
        for capture in &sources {
            images.push(
                snat_capture::Screenshot::from_file(
                    &capture.path,
                    snat_capture::CaptureSource::Region,
                )?
                .into_image(),
            );
        }

        let composed = snat_capture::apply_template(template, &images, &title)?;
        let bounds = Rect::new(0, 0, composed.width(), composed.height());
        let shot =
            snat_capture::Screenshot::new(composed, bounds, snat_capture::CaptureSource::Combined);

        flow::deliver_and_index(&indexer, &shot, &config, Delivery::from_config(&config))
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })??;

    let _ = app.emit(events::CAPTURE_DONE, outcome.clone());
    Ok(outcome)
}

/// Nombre del vídeo montado, derivado de la plantilla de las grabaciones.
///
/// Hay que quitarle la extensión que añade la plantilla —que es la de las
/// imágenes— o el archivo acabaría llamándose `…png_guia.mp4`. Con el sufijo se
/// distingue de una grabación de pantalla en la misma carpeta, que por la hora no
/// se distinguiría.
fn slideshow_stem(config: &Config) -> String {
    let mut naming = config.output.clone();
    naming.filename_template = config.video.filename_template.clone();

    let named = naming.resolve_filename(chrono::Local::now(), Some("Guía"));
    let stem = named.strip_suffix(&format!(".{}", config.output.format.extension()));

    format!("{}_guia", stem.unwrap_or(&named))
}

// --- Captura panorámica manual (HU-05) ---

/// Lo que la interfaz necesita saber de la panorámica en curso.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanoramaStatus {
    /// Fotogramas guardados hasta ahora.
    pub frames: usize,
    /// `true` en cuanto se ha detectado qué parte de la ventana se desplaza.
    pub tracking: bool,
    /// Qué pasó con el último fotograma pedido: `added`, `unchanged` o `jumped`.
    pub last: &'static str,
}

/// Abre una sesión de captura panorámica sobre una ventana (HU-05).
///
/// A diferencia de HU-04, aquí desplaza el usuario. Por eso funciona también en
/// las aplicaciones que ignoran la rueda sintética, como los navegadores
/// basados en Chromium.
///
/// # Errors
///
/// Devuelve [`AppError::Capture`] si la ventana no existe, y
/// [`AppError::WrongState`] si ya había una sesión abierta.
#[tauri::command]
pub async fn start_panorama(window_id: u32, app: AppHandle) -> Result<PanoramaStatus> {
    // # Ojo: aquí puede morir el proceso (incidencia 0001)
    //
    // Este es el único sitio de la aplicación que captura una ventana concreta
    // con Windows Graphics Capture, y hay ventanas que WGC rechaza lanzando una
    // excepción del sistema que Rust no puede atrapar: se lleva Snat por delante
    // sin dejar rastro.
    //
    // Hubo una protección: probar la ventana en un proceso hijo antes de
    // tocarla, de modo que si reventaba, reventaba el hijo. Se **retiró a
    // petición del usuario**, porque un ejecutable que se relanza a sí mismo es
    // un patrón que Defender y los EDR marcan, y en su entorno pesa más no
    // llamar la atención que evitar este cierre. Es un intercambio consciente,
    // no un descuido: ver la incidencia 0001.
    let session =
        tauri::async_runtime::spawn_blocking(move || snat_capture::Panorama::start(window_id))
            .await
            .map_err(|err| AppError::Task { reason: err.to_string() })??;

    let status = PanoramaStatus { frames: session.frames(), tracking: false, last: "unchanged" };

    if !app.state::<AppState>().set_panorama(session) {
        return Err(AppError::WrongState { action: "abrir otra panorámica" });
    }

    Ok(status)
}

/// Pide un fotograma más a la panorámica en curso (HU-05).
///
/// Se puede llamar con toda la frecuencia que se quiera: los fotogramas que no
/// aportan nada se descartan solos.
///
/// # Errors
///
/// Devuelve [`AppError::WrongState`] si no hay ninguna sesión abierta.
#[tauri::command]
pub fn panorama_step(app: AppHandle) -> Result<PanoramaStatus> {
    app.state::<AppState>()
        .with_panorama(|session| {
            let step = session.capture()?;

            Ok::<_, AppError>(PanoramaStatus {
                frames: session.frames(),
                tracking: session.viewport().is_some(),
                last: match step {
                    snat_capture::PanoramaStep::Added(_) => "added",
                    snat_capture::PanoramaStep::Unchanged => "unchanged",
                    snat_capture::PanoramaStep::Jumped => "jumped",
                },
            })
        })
        .ok_or(AppError::WrongState { action: "seguir una panorámica" })?
}

/// Descarta el último fotograma de la panorámica (HU-05).
///
/// # Errors
///
/// Igual que [`panorama_step`].
#[tauri::command]
pub fn panorama_undo(app: AppHandle) -> Result<PanoramaStatus> {
    app.state::<AppState>()
        .with_panorama(|session| {
            session.discard_last();

            PanoramaStatus {
                frames: session.frames(),
                tracking: session.viewport().is_some(),
                last: "unchanged",
            }
        })
        .ok_or(AppError::WrongState { action: "deshacer en una panorámica" })
}

/// Cierra la panorámica y entrega la imagen unida (HU-05).
///
/// # Errors
///
/// Devuelve [`AppError::WrongState`] sin sesión abierta y un error de captura si
/// los fotogramas no se pueden unir.
#[tauri::command]
pub async fn finish_panorama(app: AppHandle) -> Result<CaptureOutcome> {
    let session = app
        .state::<AppState>()
        .take_panorama()
        .ok_or(AppError::WrongState { action: "terminar una panorámica" })?;

    let config = app.state::<AppState>().config();
    let delivery = Delivery::from_config(&config);
    let indexer = app.clone();

    // Coser decenas de fotogramas de pantalla completa cuesta segundos.
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let page = session.finish()?;
        flow::deliver_and_index(&indexer, &page, &config, delivery)
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })??;

    let _ = app.emit(events::CAPTURE_DONE, outcome.clone());
    Ok(outcome)
}

/// Abandona la panorámica sin producir nada.
#[tauri::command]
pub fn cancel_panorama(app: AppHandle) {
    app.state::<AppState>().take_panorama();
}

// --- Grabación de vídeo (HU-08) ---

/// Lo que la interfaz necesita saber de la grabación en curso.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingStatus {
    /// `idle`, `recording` o `paused`.
    pub state: snat_record::State,
    /// Tiempo grabado en `mm:ss`, sin contar las pausas.
    pub elapsed: String,
    /// Archivo que se está escribiendo.
    pub path: PathBuf,
    /// Dimensiones del vídeo.
    pub width: u32,
    /// Altura del vídeo.
    pub height: u32,
}

/// Arranca una grabación del monitor indicado (HU-08).
///
/// La primera vez puede tardar: si no hay FFmpeg, se descarga antes de empezar.
///
/// # Errors
///
/// Devuelve [`AppError::Record`] si ya hay una grabación, si no se puede
/// conseguir FFmpeg o si la captura no arranca.
#[tauri::command]
pub async fn start_recording(
    monitor_index: Option<usize>,
    app: AppHandle,
) -> Result<RecordingStatus> {
    if app.state::<AppState>().is_recording() {
        return Err(snat_record::RecordError::AlreadyRecording.into());
    }

    let settings = app.state::<AppState>().config().video;

    // Arrancar bloquea: descarga FFmpeg si falta y espera al primer fotograma.
    let recording = tauri::async_runtime::spawn_blocking(move || {
        snat_record::Recording::start(&settings, monitor_index)
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })??;

    let status = describe(&recording);
    app.state::<AppState>().set_recording(recording)?;

    let _ = app.emit(events::RECORDING_CHANGED, status.clone());
    Ok(status)
}

/// Pausa la grabación en curso. El tramo pausado no sale en el vídeo.
///
/// # Errors
///
/// Devuelve [`AppError::NoRecording`] si no hay ninguna.
#[tauri::command]
pub fn pause_recording(app: AppHandle) -> Result<RecordingStatus> {
    let status = app
        .state::<AppState>()
        .with_recording(|recording| {
            recording.pause()?;
            Ok::<_, snat_record::RecordError>(describe(recording))
        })
        .ok_or(AppError::NoRecording)??;

    let _ = app.emit(events::RECORDING_CHANGED, status.clone());
    Ok(status)
}

/// Reanuda una grabación pausada.
///
/// # Errors
///
/// Igual que [`pause_recording`].
#[tauri::command]
pub fn resume_recording(app: AppHandle) -> Result<RecordingStatus> {
    let status = app
        .state::<AppState>()
        .with_recording(|recording| {
            recording.resume()?;
            Ok::<_, snat_record::RecordError>(describe(recording))
        })
        .ok_or(AppError::NoRecording)??;

    let _ = app.emit(events::RECORDING_CHANGED, status.clone());
    Ok(status)
}

/// Estado de la grabación en curso, o `None` si no hay ninguna.
#[tauri::command]
pub fn recording_status(app: AppHandle) -> Option<RecordingStatus> {
    app.state::<AppState>().with_recording(|recording| describe(recording))
}

/// Cierra la grabación y devuelve el archivo resultante (HU-08).
///
/// # Errors
///
/// Devuelve [`AppError::NoRecording`] si no había ninguna, y
/// [`AppError::Record`] si FFmpeg terminó mal.
#[tauri::command]
pub async fn stop_recording(app: AppHandle) -> Result<snat_record::Finished> {
    let recording = app.state::<AppState>().take_recording().ok_or(AppError::NoRecording)?;

    // Cerrar espera a que FFmpeg escriba el índice del MP4, que en un vídeo
    // largo no es instantáneo.
    let finished = tauri::async_runtime::spawn_blocking(move || recording.stop())
        .await
        .map_err(|err| AppError::Task { reason: err.to_string() })??;

    let _ = app.emit(events::RECORDING_CHANGED, Option::<RecordingStatus>::None);
    Ok(finished)
}

/// Convierte una grabación en un GIF compartible (HU-11).
///
/// El archivo queda junto al vídeo, con su mismo nombre y extensión `.gif`.
///
/// # Errors
///
/// Devuelve [`AppError::Record`] si la grabación ya no está o si FFmpeg falla.
#[tauri::command]
pub async fn export_gif(path: PathBuf, app: AppHandle) -> Result<PathBuf> {
    let options = snat_record::GifOptions::default();

    // Recorrer el vídeo entero para construir la paleta cuesta segundos.
    let gif = tauri::async_runtime::spawn_blocking(move || snat_record::to_gif(&path, &options))
        .await
        .map_err(|err| AppError::Task { reason: err.to_string() })??;

    let _ = app.emit(events::CAPTURE_DONE, ());
    Ok(gif)
}

/// Convierte una grabación en un WebM para incrustar en una página (HU-29).
///
/// El archivo queda junto al vídeo, con su mismo nombre y extensión `.webm`.
///
/// Usa la **calidad que el usuario ya eligió para grabar**: si le importa que el
/// texto se lea, ya lo dijo una vez y no tiene sentido volver a preguntárselo.
///
/// # Errors
///
/// Devuelve [`AppError::Record`] si la grabación ya no está o si FFmpeg falla.
#[tauri::command]
pub async fn export_webm(path: PathBuf, app: AppHandle) -> Result<PathBuf> {
    let options = snat_record::WebmOptions {
        quality: app.state::<AppState>().config().video.quality,
        ..Default::default()
    };

    // VP9 es lento: una grabación de un minuto son varios segundos de trabajo.
    let webm = tauri::async_runtime::spawn_blocking(move || snat_record::to_webm(&path, &options))
        .await
        .map_err(|err| AppError::Task { reason: err.to_string() })??;

    let _ = app.emit(events::CAPTURE_DONE, ());
    Ok(webm)
}

/// Recorta una grabación por la línea de tiempo (HU-12).
///
/// Con `remove` a `false` se queda con el tramo elegido; con `true` lo quita y
/// pega lo que hay a los lados. En los dos casos copia los flujos sin
/// recodificar, así que no se pierde calidad.
///
/// El archivo original **no se toca**: el resultado sale al lado, con sufijo.
///
/// # Errors
///
/// Devuelve [`AppError::Record`] si el tramo no tiene sentido, si la grabación
/// ya no está o si FFmpeg falla.
#[tauri::command]
pub async fn trim_recording(
    path: PathBuf,
    start: f64,
    end: f64,
    remove: bool,
    app: AppHandle,
) -> Result<PathBuf> {
    let span = snat_record::Span::new(
        duracion(start, "inicio del tramo")?,
        duracion(end, "final del tramo")?,
    )?;

    // Copiar flujos es rápido, pero un corte interior lanza FFmpeg tres veces.
    let result = tauri::async_runtime::spawn_blocking(move || {
        if remove {
            snat_record::trim_remove(&path, span)
        } else {
            snat_record::trim_keep(&path, span)
        }
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })??;

    let _ = app.emit(events::CAPTURE_DONE, ());
    Ok(result)
}

/// `true` si FFmpeg ya está disponible sin tener que descargarlo.
///
/// La interfaz lo consulta para avisar de que la primera grabación tardará más
/// en arrancar, en vez de dejar al usuario mirando un botón que no responde.
#[tauri::command]
pub fn encoder_ready() -> bool {
    snat_record::ffmpeg::is_ready()
}

// --- Lápiz de pantalla (HU-13) ---

/// Abre el lápiz para dibujar sobre la pantalla (HU-13).
///
/// Abre dos ventanas: una transparente donde se dibuja y una barra pequeña con
/// los mandos. El porqué de que sean dos está en [`crate::draw`].
///
/// # Errors
///
/// Falla si el escritorio no se puede medir o las ventanas no se pueden crear.
/// Es asíncrono porque crear ventanas desde un comando síncrono bloquea el hilo
/// principal de Tauri, y la llamada no vuelve nunca. Le pasa igual al overlay.
#[tauri::command]
pub async fn open_screen_draw(app: AppHandle) -> Result<()> {
    crate::draw::open(&app)
}

/// Cierra el lápiz de pantalla. Es idempotente.
#[tauri::command]
pub fn close_screen_draw(app: AppHandle) {
    crate::draw::close(&app);
}

/// Enciende o apaga el lápiz (HU-13).
///
/// Apagado, la ventana del trazo deja pasar los clics y el escritorio se usa con
/// normalidad, que es lo que la historia pide expresamente.
///
/// # Errors
///
/// Devuelve [`AppError::WrongState`] si el lápiz no está abierto.
#[tauri::command]
pub fn set_screen_drawing(drawing: bool, app: AppHandle) -> Result<()> {
    crate::draw::set_drawing(&app, drawing)
}

// --- Enviar a (HU-27) ---

/// Un destino tal como lo ve la interfaz.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DestinationInfo {
    pub id: String,
    pub label: String,
    pub hint: String,
    /// `true` si hay que pedir una carpeta antes de enviar.
    pub needs_folder: bool,
}

/// Los destinos a los que se puede enviar una captura (HU-27).
///
/// La interfaz dibuja un botón por entrada en vez de llevar su propia lista: así
/// añadir un destino en el catálogo lo hace aparecer sin tocar nada más.
#[tauri::command]
pub fn share_destinations(app: AppHandle) -> Vec<DestinationInfo> {
    crate::share::offered(&app)
        .into_iter()
        .map(|destination| DestinationInfo {
            id: destination.id.to_owned(),
            label: destination.label.to_owned(),
            hint: destination.hint.to_owned(),
            needs_folder: destination.needs_folder,
        })
        .collect()
}

/// Manda una captura a uno de los destinos (HU-27).
///
/// `folder` solo lo usan los destinos que lo piden; la interfaz abre el diálogo
/// antes de llamar, porque es donde ya viven los demás.
///
/// Devuelve el mensaje que hay que enseñarle al usuario: cada destino sabe
/// mejor que nadie qué acaba de pasar.
///
/// # Errors
///
/// Devuelve [`AppError::UnknownDestination`] si el identificador no existe, y lo
/// que falle el destino en otro caso.
#[tauri::command]
pub async fn send_to(
    id: String,
    path: PathBuf,
    folder: Option<PathBuf>,
    app: AppHandle,
) -> Result<String> {
    // Copiar al portapapeles decodifica la imagen entera, y abrir el cliente de
    // correo puede tardar; ninguna de las dos cosas puede bloquear la interfaz.
    tauri::async_runtime::spawn_blocking(move || {
        crate::share::send(
            &id,
            &crate::share::Errand { app: &app, image: &path, folder: folder.as_deref() },
        )
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })?
}

// --- Simplificar (HU-19) ---

/// Un bloque del esquema, en el formato que el editor puede pintar tal cual.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SketchBlock {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Color en notación CSS: el editor lo usa de relleno sin traducir nada.
    pub color: String,
}

/// El esquema de una captura.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sketch {
    /// Color liso del fondo, para el rectángulo que va debajo de todo.
    pub background: String,
    /// Los bloques, ya en orden de pintado: cada superficie antes de su interior.
    pub blocks: Vec<SketchBlock>,
}

/// Reduce una captura a su esquema (HU-19).
///
/// `region` acota el análisis a lo que el editor está enseñando, que no es toda
/// la captura cuando hay un recorte activo; las coordenadas que se devuelven van
/// referidas a esa región, que es el sistema en el que viven las anotaciones.
///
/// `detail` decide cuánto se agrupa: de una pieza por palabra a una por panel.
///
/// Devuelve bloques y no una imagen a propósito: el editor los añade como
/// rectángulos normales, así que se pueden mover, recolorear o borrar uno a uno,
/// y deshacer la simplificación entera de una vez. Ver ADR 0003.
///
/// # Errors
///
/// Devuelve [`AppError::Capture`] si la imagen ya no se puede leer.
#[tauri::command]
pub async fn simplify_capture(
    path: PathBuf,
    region: Option<Rect>,
    detail: snat_capture::Detail,
) -> Result<Sketch> {
    // Analizar dos millones de píxeles cuesta décimas de segundo; en el hilo de
    // la interfaz se notaría como un tirón.
    let sketch = tauri::async_runtime::spawn_blocking(move || {
        let full = snat_capture::Screenshot::from_file(&path, snat_capture::CaptureSource::Region)?;
        let shot = match region {
            Some(region) => snat_capture::crop_to(&full, region)?,
            None => full,
        };

        let options = snat_capture::SimplifyOptions::for_detail(detail);
        let result = snat_capture::simplify(shot.image(), options);

        Ok::<_, AppError>(Sketch {
            background: css(result.background),
            blocks: result
                .blocks
                .iter()
                .map(|block| SketchBlock {
                    x: block.bounds.x,
                    y: block.bounds.y,
                    width: block.bounds.width,
                    height: block.bounds.height,
                    color: css(block.color),
                })
                .collect(),
        })
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })??;

    tracing::info!(blocks = sketch.blocks.len(), ?detail, "captura simplificada");
    Ok(sketch)
}

// --- Quitar objetos (HU-20) ---

/// Quita lo que hay en una zona rellenándola con lo que la rodea (HU-20).
///
/// `region` va en coordenadas de la **captura original**, no del recorte: el
/// editor suma el origen antes de llamar.
///
/// Devuelve la ruta de una vista previa nueva en vez de modificar la existente.
/// Así deshacer no necesita nada especial —el documento vuelve a apuntar a la
/// imagen anterior, que sigue en su sitio— y la captura original no se toca
/// nunca, igual que con las anotaciones.
///
/// # Errors
///
/// Devuelve [`AppError::Capture`] si la imagen no se puede leer o la zona queda
/// fuera de ella, y [`AppError::Preview`] si la copia no se puede escribir.
#[tauri::command]
pub async fn heal_capture(path: PathBuf, region: Rect) -> Result<PathBuf> {
    // Rellenar dos millones de píxeles cuesta décimas de segundo; en el hilo de
    // la interfaz se notaría como un tirón.
    let healed = tauri::async_runtime::spawn_blocking(move || {
        let shot = snat_capture::Screenshot::from_file(&path, snat_capture::CaptureSource::Region)?;
        let image = snat_capture::heal(shot.image(), region)?;

        let bounds = Rect::new(0, 0, image.width(), image.height());
        let patched =
            snat_capture::Screenshot::new(image, bounds, snat_capture::CaptureSource::Region);

        crate::preview::write(&patched)
    })
    .await
    .map_err(|err| AppError::Task { reason: err.to_string() })??;

    tracing::info!(?region, "objeto quitado de una captura");
    Ok(healed)
}

/// Un color en la notación que entiende el lienzo.
fn css([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Resume una grabación en el formato que espera la interfaz.
fn describe(recording: &snat_record::Recording) -> RecordingStatus {
    let (width, height) = recording.size();

    RecordingStatus {
        state: recording.state(),
        elapsed: snat_record::format_duration(recording.elapsed()),
        path: recording.path().to_path_buf(),
        width,
        height,
    }
}
