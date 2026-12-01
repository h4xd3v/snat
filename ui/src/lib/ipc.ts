/**
 * Envoltorios tipados de los comandos de Tauri.
 *
 * Ningún componente llama a `invoke` directamente: así los nombres de comando
 * viven en un solo sitio y el tipo de retorno se comprueba una vez.
 */

import { convertFileSrc, invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

import {
  toAppError,
  type AppError,
  type Capture,
  type CaptureKind,
  type CameraDevice,
  type CaptureOutcome,
  type CompositionTemplate,
  type Config,
  type FinishedRecording,
  type ImagenDeCodigo,
  type ImportSummary,
  type LibraryQuery,
  type Logo,
  type MonitorInfo,
  type PanoramaStatus,
  type Rect,
  type RecordingStatus,
  type ShareDestination,
  type SimplifyDetail,
  type Sketch,
  type StagedCapture,
  type TagCount,
  type WindowInfo,
  type Workspace,
} from './types'

/** Eventos que el backend emite por su cuenta. Reflejo de `src-tauri/src/events.rs`. */
export const events = {
  captureDone: 'snat://capture-done',
  captureFailed: 'snat://capture-failed',
  openEditor: 'snat://open-editor',
  recordingChanged: 'snat://recording-changed',
  countdownTick: 'snat://countdown-tick',
  countdownCancelled: 'snat://countdown-cancelled',
  configChanged: 'snat://config-changed',
  renderCode: 'snat://renderizar-codigo',
} as const

/**
 * Ejecuta un comando y convierte cualquier rechazo en un {@link AppError}.
 *
 * @throws {AppError} siempre en forma normalizada, nunca una cadena suelta.
 */
async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args)
  } catch (error) {
    throw toAppError(error)
  }
}

/** Enumera los monitores conectados. */
export function listMonitors(): Promise<MonitorInfo[]> {
  return call<MonitorInfo[]>('list_monitors')
}

/** Enumera las ventanas visibles, de la más al frente a la más al fondo. */
export function listWindows(): Promise<WindowInfo[]> {
  return call<WindowInfo[]>('list_windows')
}

/**
 * Captura una pantalla completa.
 *
 * @param monitorId Monitor a capturar; `undefined` captura el primario.
 * @returns `null` si el usuario canceló durante la cuenta regresiva.
 */
export function captureScreen(monitorId?: number): Promise<CaptureOutcome | null> {
  return call<CaptureOutcome | null>('capture_screen', { monitorId })
}

/** Captura todos los monitores como una sola imagen. */
export function captureDesktop(): Promise<CaptureOutcome | null> {
  return call<CaptureOutcome | null>('capture_desktop')
}

/** Abre el overlay para elegir una región (HU-02). */
export function startRegionCapture(): Promise<void> {
  return call<void>('start_region_capture')
}

/** Abre el overlay para elegir una ventana (HU-03). */
export function startWindowCapture(): Promise<void> {
  return call<void>('start_window_capture')
}

/** Confirma la región elegida en el overlay. Solo lo llama el overlay. */
export function finishRegionCapture(region: Rect): Promise<CaptureOutcome> {
  return call<CaptureOutcome>('finish_region_capture', { region })
}

/** Confirma la ventana elegida en el overlay. Solo lo llama el overlay. */
export function finishWindowCapture(windowId: number): Promise<CaptureOutcome> {
  return call<CaptureOutcome>('finish_window_capture', { windowId })
}

/**
 * Captura una ventana entera recorriéndola de arriba abajo (HU-04).
 *
 * Tarda segundos: manda la rueda del ratón a la ventana, espera a que repinte
 * y va uniendo lo capturado.
 */
export function captureScrolling(windowId: number): Promise<CaptureOutcome | null> {
  return call<CaptureOutcome | null>('capture_scrolling', { windowId })
}

/** Cierra el overlay sin capturar. */
export function cancelOverlay(): Promise<void> {
  return call<void>('cancel_overlay')
}

/** Cancela la cuenta regresiva en curso (HU-06). */
export function cancelCountdown(): Promise<void> {
  return call<void>('cancel_countdown')
}

/** Lanza una captura del tipo indicado; el resultado llega por evento. */
export function runCapture(kind: CaptureKind): Promise<void> {
  return call<void>('run_capture', { kind })
}

/** Ejecuta un preset guardado; el resultado llega por evento (HU-07). */
export function runPreset(id: string): Promise<void> {
  return call<void>('run_preset', { id })
}

/** Lee la configuración actual. */
export function getConfig(): Promise<Config> {
  return call<Config>('get_config')
}

/** Valida, guarda y adopta una configuración nueva. */
export function saveConfig(config: Config): Promise<void> {
  return call<void>('save_config', { config })
}

/** A dónde va la imagen que exporta el editor. */
export interface ExportTargets {
  /** Guardar el archivo en la carpeta de salida. */
  save: boolean
  /** Copiar la imagen al portapapeles. */
  clipboard: boolean
}

/**
 * Envía al backend la imagen que el editor ha aplanado con sus anotaciones.
 *
 * Es el único comando que manda bytes por el puente en lugar de una ruta: los
 * píxeles anotados solo existen dentro del lienzo. Van en el cuerpo binario de
 * la petición y los destinos en cabeceras, porque una petición con cuerpo crudo
 * no admite además argumentos con nombre. El porqué completo está en
 * `src-tauri/src/export.rs`.
 *
 * @throws {AppError} si el backend rechaza la imagen o falla la entrega.
 */
export async function exportEdited(
  png: Uint8Array,
  targets: ExportTargets,
): Promise<CaptureOutcome> {
  try {
    return await invoke<CaptureOutcome>('export_edited', png, {
      headers: {
        'x-snat-save': targets.save ? '1' : '0',
        'x-snat-clipboard': targets.clipboard ? '1' : '0',
      },
    })
  } catch (error) {
    throw toAppError(error)
  }
}

// --- Captura panorámica manual (HU-05) ---

/** Abre una sesión panorámica sobre una ventana; desplaza el usuario. */
export function startPanorama(windowId: number): Promise<PanoramaStatus> {
  return call<PanoramaStatus>('start_panorama', { windowId })
}

/** Pide un fotograma más; los que no aportan nada se descartan solos. */
export function panoramaStep(): Promise<PanoramaStatus> {
  return call<PanoramaStatus>('panorama_step')
}

/** Descarta el último fotograma guardado. */
export function panoramaUndo(): Promise<PanoramaStatus> {
  return call<PanoramaStatus>('panorama_undo')
}

/** Cierra la panorámica y entrega la imagen unida. */
export function finishPanorama(): Promise<CaptureOutcome> {
  return call<CaptureOutcome>('finish_panorama')
}

/** Abandona la panorámica sin producir nada. */
export function cancelPanorama(): Promise<void> {
  return call<void>('cancel_panorama')
}

// --- Simplificar (HU-19) ---

/**
 * Reduce una captura a su esquema: un fondo liso y bloques de color.
 *
 * `region` acota el análisis a lo que el editor está enseñando; las coordenadas
 * vuelven referidas a ella, que es donde viven las anotaciones.
 */
export function simplifyCapture(
  path: string,
  region: Rect | null,
  detail: SimplifyDetail,
): Promise<Sketch> {
  return call<Sketch>('simplify_capture', { path, region, detail })
}

// --- Combinar capturas (HU-21) ---

/** Cómo se colocan las capturas al combinarlas. Refleja `snat_capture::CollageOptions`. */
export interface CollageOptions {
  layout: 'row' | 'column' | { grid: { columns: number } }
  align: 'start' | 'center' | 'end'
  gap: number
  padding: number
  /** Color del hueco, en RGBA. */
  background: [number, number, number, number]
}

/**
 * Junta varias capturas en una sola imagen.
 *
 * El resultado entra como una captura más: se entrega, se indexa y se puede
 * anotar. El orden es el de `ids`.
 */
export function combineCaptures(ids: number[], options: CollageOptions): Promise<CaptureOutcome> {
  return call<CaptureOutcome>('combine_captures', { ids, options })
}

/**
 * Monta un vídeo a partir de varias capturas (HU-14).
 *
 * `seconds` es lo que dura cada imagen. El orden es el de `ids`.
 *
 * @returns la ruta del vídeo, en la carpeta de las grabaciones.
 */
export function buildSlideshow(ids: number[], seconds: number): Promise<string> {
  return call<string>('build_slideshow', { ids, seconds })
}

/**
 * Prepara una captura de la biblioteca para abrirla en el editor (HU-15).
 *
 * Devuelve lo mismo que una captura recién hecha, así que el editor no
 * distingue entre anotar algo de ahora y algo de hace una semana.
 */
export function editCapture(id: number): Promise<CaptureOutcome> {
  return call<CaptureOutcome>('edit_capture', { id })
}

/**
 * Deja una captura donde el WebView pueda verla entera, sin abrir el editor (HU-25).
 *
 * Es lo que hay detrás del visor de la biblioteca. Devuelve copias temporales
 * de la original y, si la hay, de la editada; las dos limpias, sin marca.
 */
export function stageCapture(id: number): Promise<StagedCapture> {
  return call<StagedCapture>('stage_capture', { id })
}

/**
 * A qué servidor iría una captura si se subiera (HU-28).
 *
 * `null` si no hay servicio configurado, que es como viene de fábrica. Sirve
 * para dos cosas: decidir si se ofrece subir, y decir a dónde va antes de
 * mandar nada.
 */
export function uploadTarget(): Promise<string | null> {
  return call<string | null>('upload_target')
}

/**
 * Sube una captura y devuelve su enlace (HU-28).
 *
 * El enlace se copia además al portapapeles, que es para lo que se pide.
 */
export function uploadCapture(id: number): Promise<string> {
  return call<string>('upload_capture', { id })
}

/**
 * Las cámaras que el sistema ve ahora mismo (HU-09).
 *
 * Sale vacía si no hay ninguna, que es un caso corriente y no un fallo.
 */
export function cameras(): Promise<CameraDevice[]> {
  return call<CameraDevice[]>('cameras')
}

/**
 * Deja el montaje donde el WebView pueda reproducirlo (HU-14).
 *
 * El protocolo `asset:` solo alcanza `%TEMP%\snat`, no la carpeta de vídeos del
 * usuario, así que hace falta una copia ahí.
 *
 * @returns la ruta de la copia, lista para `convertFileSrc`.
 */
export function stageVideo(path: string): Promise<string> {
  return call<string>('stage_video', { path })
}

/**
 * Empieza a narrar sobre un montaje (HU-14).
 *
 * Graba el micrófono; el vídeo no se toca hasta detenerla.
 */
export function startNarration(path: string): Promise<void> {
  return call<void>('start_narration', { path })
}

/**
 * Corta la narración y la deja dentro del montaje (HU-14).
 *
 * @returns la ruta del vídeo, la misma de antes: el sonido va al archivo que ya
 * existía.
 */
export function stopNarration(): Promise<string> {
  return call<string>('stop_narration')
}

/** Corta la narración y la tira, sin tocar el montaje (HU-14). */
export function cancelNarration(): Promise<void> {
  return call<void>('cancel_narration')
}

// --- Plantillas de composición (HU-24) ---

/** Las plantillas disponibles, con cuántas capturas acepta cada una. */
export function compositionTemplates(): Promise<CompositionTemplate[]> {
  return call<CompositionTemplate[]>('composition_templates')
}

/**
 * Monta varias capturas con una plantilla.
 *
 * El resultado entra como una captura más. `title` solo lo usan las plantillas
 * que lo piden.
 */
export function applyTemplate(
  ids: number[],
  template: string,
  title: string,
): Promise<CaptureOutcome> {
  return call<CaptureOutcome>('apply_template', { ids, template, title })
}

// --- Quitar objetos (HU-20) ---

/**
 * Quita lo que hay en una zona rellenándola con lo que la rodea.
 *
 * `region` va en coordenadas de la captura original. Devuelve la ruta de una
 * imagen nueva: la anterior no se toca, y por eso deshacer basta con volver a
 * apuntar a ella.
 */
export function healCapture(path: string, region: Rect): Promise<string> {
  return call<string>('heal_capture', { path, region })
}

// --- Grabación de vídeo (HU-08) ---

/** Arranca una grabación. La primera vez descarga FFmpeg, así que puede tardar. */
export function startRecording(monitorIndex?: number): Promise<RecordingStatus> {
  return call<RecordingStatus>('start_recording', { monitorIndex })
}

/** Pausa la grabación; el tramo pausado no sale en el vídeo. */
export function pauseRecording(): Promise<RecordingStatus> {
  return call<RecordingStatus>('pause_recording')
}

/** Reanuda una grabación pausada. */
export function resumeRecording(): Promise<RecordingStatus> {
  return call<RecordingStatus>('resume_recording')
}

/** Cierra la grabación y devuelve el archivo resultante. */
export function stopRecording(): Promise<FinishedRecording> {
  return call<FinishedRecording>('stop_recording')
}

/** Estado de la grabación en curso, o `null` si no hay ninguna. */
export function recordingStatus(): Promise<RecordingStatus | null> {
  return call<RecordingStatus | null>('recording_status')
}

/**
 * Convierte una grabación en un GIF compartible (HU-11).
 *
 * @returns la ruta del GIF, que queda junto al vídeo.
 */
export function exportGif(path: string): Promise<string> {
  return call<string>('export_gif', { path })
}

/**
 * Convierte una grabación en un WebM para incrustar en una página (HU-29).
 *
 * Usa la calidad que el usuario ya eligió para grabar.
 *
 * @returns la ruta del WebM, que queda junto al vídeo.
 */
export function exportWebm(path: string): Promise<string> {
  return call<string>('export_webm', { path })
}

/**
 * Recorta una grabación por la línea de tiempo (HU-12).
 *
 * Con `remove` a `false` se queda con el tramo; con `true` lo quita y pega lo
 * que hay a los lados. El archivo original no se toca.
 *
 * @returns la ruta del resultado, que queda junto al vídeo.
 */
export function trimRecording(
  path: string,
  start: number,
  end: number,
  remove: boolean,
): Promise<string> {
  return call<string>('trim_recording', { path, start, end, remove })
}

// --- Lápiz de pantalla (HU-13) ---

/** Abre el lápiz para dibujar sobre la pantalla mientras se graba. */
export function openScreenDraw(): Promise<void> {
  return call<void>('open_screen_draw')
}

/** Cierra el lápiz de pantalla. */
export function closeScreenDraw(): Promise<void> {
  return call<void>('close_screen_draw')
}

/**
 * Enciende o apaga el lápiz.
 *
 * Apagado, la ventana del trazo deja pasar los clics y el escritorio se usa con
 * normalidad; lo dibujado se sigue viendo hasta que se desvanece.
 */
export function setScreenDrawing(drawing: boolean): Promise<void> {
  return call<void>('set_screen_drawing', { drawing })
}

// --- Enviar a (HU-27) ---

/** Los destinos disponibles; la interfaz dibuja un botón por cada uno. */
export function shareDestinations(): Promise<ShareDestination[]> {
  return call<ShareDestination[]>('share_destinations')
}

/**
 * Manda una captura a un destino.
 *
 * `folder` solo hace falta en los destinos que lo piden.
 *
 * @returns el mensaje que hay que enseñarle al usuario.
 */
export function sendTo(id: string, path: string, folder: string | null): Promise<string> {
  return call<string>('send_to', { id, path, folder })
}

/** `true` si FFmpeg ya está descargado. */
export function encoderReady(): Promise<boolean> {
  return call<boolean>('encoder_ready')
}

// --- Biblioteca (HU-25, HU-26) ---

/** Busca capturas indexadas, de la más reciente a la más antigua. */
export function searchLibrary(query: LibraryQuery = {}): Promise<Capture[]> {
  return call<Capture[]>('search_library', { query })
}

/** Cuántas capturas hay indexadas. */
export function countLibrary(): Promise<number> {
  return call<number>('count_library')
}

/** Etiquetas en uso, con cuántas capturas lleva cada una. */
export function listTags(): Promise<TagCount[]> {
  return call<TagCount[]>('list_tags')
}

/** Marca o desmarca una captura como favorita. */
export function setFavorite(id: number, favorite: boolean): Promise<void> {
  return call<void>('set_favorite', { id, favorite })
}

/** Añade una etiqueta a una captura. */
export function addTag(id: number, tag: string): Promise<void> {
  return call<void>('add_tag', { id, tag })
}

/** Quita una etiqueta de una captura. */
export function removeTag(id: number, tag: string): Promise<void> {
  return call<void>('remove_tag', { id, tag })
}

/**
 * Quita una captura de la biblioteca.
 *
 * @param deleteFile `true` borra además el archivo del disco; `false` lo deja
 * donde está y solo lo saca del índice.
 */
export function forgetCapture(id: number, deleteFile: boolean): Promise<void> {
  return call<void>('forget_capture', { id, deleteFile })
}

// --- Espacios de trabajo y borrado en lote (HU-31) ---

/**
 * Quita varias capturas de una vez y devuelve cuántas salieron.
 *
 * El número vuelve porque puede no coincidir con lo que se pidió: un fallo con
 * una no detiene las demás, y decir «28 de 30» es lo único honesto cuando dos
 * se resistieron.
 *
 * @param deleteFile igual que en {@link forgetCapture}: borrar el archivo o
 * solo sacarlo del índice.
 */
export function forgetCaptures(ids: number[], deleteFile: boolean): Promise<number> {
  return call<number>('forget_captures', { ids, deleteFile })
}

/** Los espacios de trabajo, con cuántas capturas tiene cada uno y cuál está activo. */
export function listWorkspaces(): Promise<Workspace[]> {
  return call<Workspace[]>('list_workspaces')
}

/** Crea un espacio de trabajo vacío, sin activarlo, y devuelve su identificador. */
export function createWorkspace(name: string): Promise<number> {
  return call<number>('create_workspace', { name })
}

/** Cambia el nombre de un espacio de trabajo. */
export function renameWorkspace(id: number, name: string): Promise<void> {
  return call<void>('rename_workspace', { id, name })
}

/** Borra un espacio de trabajo. Sus capturas se quedan en la biblioteca, sin espacio. */
export function deleteWorkspace(id: number): Promise<void> {
  return call<void>('delete_workspace', { id })
}

/**
 * Elige en qué espacio se trabaja, o en ninguno con `null`.
 *
 * Desde ese momento todo lo que entre en la biblioteca cae ahí: capturas,
 * importaciones e imágenes de código. Lo que ya estaba no se mueve.
 */
export function setActiveWorkspace(id: number | null): Promise<void> {
  return call<void>('set_active_workspace', { id })
}

/**
 * Mueve capturas a un espacio, o las saca de todos con `null`.
 *
 * @returns cuántas cambiaron de sitio de verdad; las que ya estaban no cuentan.
 */
export function moveToWorkspace(workspace: number | null, ids: number[]): Promise<number> {
  return call<number>('move_to_workspace', { workspace, ids })
}

/** Cuántas capturas no están en ningún espacio de trabajo. */
export function countWithoutWorkspace(): Promise<number> {
  return call<number>('count_without_workspace')
}

/**
 * Guarda la edición de una captura **sin tocar su archivo** (HU-15).
 *
 * Lo que viaja es el documento del editor en JSON, no una imagen. El archivo de
 * la carpeta sigue siendo el original.
 */
export function saveEdits(id: number, edits: string): Promise<void> {
  return call<void>('save_edits', { id, edits })
}

/**
 * Descarta la edición de una captura y la deja como se tomó (HU-15).
 *
 * No restaura nada: el original nunca dejó de estar ahí, así que volver a él es
 * solo olvidar lo que se había dibujado encima.
 */
export function discardEdits(id: number): Promise<void> {
  return call<void>('discard_edits', { id })
}

// --- Imágenes de código (HU-39) ---

/**
 * Guarda la imagen de un bloque de código y la anota en la biblioteca.
 *
 * Con `captureId` se **reescribe** esa imagen: el mismo archivo y la misma
 * ficha, con sus etiquetas y su favorito. Sin él, se crea una nueva.
 *
 * El PNG viaja como cuerpo binario, igual que `exportEdited` y por lo mismo. El
 * fragmento de código va aparte, en [`saveSnippet`]: una petición con cuerpo
 * binario no admite además argumentos con nombre.
 */
export async function saveCodeImage(
  png: Uint8Array,
  captureId: number | null,
): Promise<ImagenDeCodigo> {
  try {
    return await invoke<ImagenDeCodigo>('save_code_image', png, {
      headers: { 'x-snat-capture-id': captureId === null ? '' : String(captureId) },
    })
  } catch (error) {
    throw toAppError(error)
  }
}

/**
 * Guarda el fragmento de código del que salió una imagen (HU-39).
 *
 * Es lo que permite reabrirla y editar el texto. `null` deja la imagen como una
 * captura cualquiera: seguirá en la galería, pero sin código que editar.
 */
export function saveSnippet(id: number, snippet: string | null): Promise<void> {
  return call<void>('save_snippet', { id, snippet })
}

/** Los logos guardados para la marca de agua (HU-32). */
export function listLogos(): Promise<Logo[]> {
  return call<Logo[]>('list_logos', {})
}

/**
 * Guarda un logo nuevo (HU-32).
 *
 * El archivo se copia a la carpeta de Snat: así el logo sigue estando aunque
 * el usuario mueva o borre el original.
 */
export function addLogo(path: string): Promise<Logo> {
  return call<Logo>('add_logo', { path })
}

/**
 * Borra un logo guardado (HU-32).
 *
 * Si era el elegido para la marca, la marca se apaga: dejarla encendida
 * apuntando a algo que ya no existe no estamparía nada y no lo diría.
 */
export function removeLogo(name: string): Promise<void> {
  return call<void>('remove_logo', { name })
}

/**
 * Trae a la biblioteca imágenes que Snat no capturó (HU-25).
 *
 * Es lo que permite anotarlas: el editor se abre desde una ficha de la galería,
 * así que sin indexar la imagen no hay forma de llegar a él.
 */
export function importImages(paths: string[]): Promise<ImportSummary> {
  return call<ImportSummary>('import_images', { paths })
}

/**
 * Indexa las imágenes de la carpeta de capturas que aún no estén en la galería.
 *
 * Deja fuera las que ya conoce y las que el usuario quitó de la galería a mano.
 */
export function scanCaptureFolder(): Promise<ImportSummary> {
  return call<ImportSummary>('scan_capture_folder', {})
}

/** Abre el Explorador con el archivo seleccionado. */
export function revealInExplorer(path: string): Promise<void> {
  return call<void>('reveal_in_explorer', { path })
}

/**
 * Copia una captura al portapapeles desde su archivo.
 *
 * @param applyWatermark si el archivo está limpio y hay que componerle la marca
 * al copiar (biblioteca), o si ya la trae y se copia tal cual (vista de
 * resultado). Ver `copy_capture` en el backend.
 */
export function copyCapture(path: string, applyWatermark: boolean): Promise<void> {
  return call<void>('copy_capture', { path, applyWatermark })
}

/**
 * Deja un texto en el portapapeles, como la ruta de una captura.
 *
 * Por el backend y no por `navigator.clipboard`: el WebView no lo ofrece en
 * este origen.
 */
export function copyText(text: string): Promise<void> {
  return call<void>('copy_text', { text })
}

/**
 * Copia al portapapeles la captura **tal como se tomó**, sin anotaciones (HU-34).
 *
 * Resuelve desde la biblioteca: el backend lee el archivo original y decide él
 * si le compone la marca, así que la galería, el editor y la vista de resultado
 * copian exactamente lo mismo.
 */
export function copyOriginal(id: number): Promise<void> {
  return call<void>('copy_capture_original', { id })
}

/**
 * Copia al portapapeles la **versión editada** guardada de una captura (HU-34).
 *
 * @throws {AppError} de tipo `no-edition` si la captura no tiene ninguna
 * edición guardada, o la tiene de una versión de Snat que todavía no dejaba la
 * imagen aplanada: el remedio —volver a guardar desde el editor— va en el
 * mensaje.
 */
export function copyEdited(id: number): Promise<void> {
  return call<void>('copy_capture_edited', { id })
}

/**
 * Guarda la imagen aplanada de la edición que se acaba de guardar (HU-34).
 *
 * El editor la manda justo después de `saveEdits`, con las anotaciones ya
 * dibujadas: es lo que permite «Copiar editado» desde la galería sin abrir el
 * editor. Viaja como cuerpo binario, igual que `exportEdited` y por lo mismo.
 *
 * @returns la ruta en disco de la imagen escrita.
 * @throws {AppError} si el backend rechaza la imagen o la captura no tiene
 * edición guardada.
 */
export async function saveEditedImage(id: number, png: Uint8Array): Promise<string> {
  try {
    return await invoke<string>('save_edited_image', png, {
      headers: { 'x-snat-capture-id': String(id) },
    })
  } catch (error) {
    throw toAppError(error)
  }
}

/**
 * Rellena las miniaturas de las ediciones que aún no la tengan (HU-34).
 *
 * La galería lo pide al encender la vista «ediciones»: las ediciones guardadas
 * por una versión anterior de Snat tienen imagen pero no miniatura.
 *
 * @returns cuántas se rellenaron; cero si no faltaba ninguna.
 */
export function refreshEditedThumbnails(): Promise<number> {
  return call<number>('refresh_edited_thumbnails')
}

/**
 * Exporta varias capturas a un solo PDF, una por página (HU-29).
 *
 * @returns la ruta del archivo escrito.
 */
export function exportPdf(ids: number[]): Promise<string> {
  return call<string>('export_pdf', { ids })
}

/**
 * Extrae el texto de una captura y lo guarda en su ficha (HU-23).
 *
 * @returns el texto reconocido, que puede ser vacío si no había nada legible.
 */
export function recognizeText(id: number): Promise<string> {
  return call<string>('recognize_text', { id })
}

/** `true` si Windows tiene instalado algún idioma de reconocimiento. */
export function ocrAvailable(): Promise<boolean> {
  return call<boolean>('ocr_available')
}

/** Abre un archivo con la aplicación predeterminada del sistema. */
export function openPath(path: string): Promise<void> {
  return call<void>('open_path', { path })
}

/**
 * URL que el WebView puede cargar para una ruta del sistema de archivos.
 *
 * Solo funciona dentro del ámbito declarado en `tauri.conf.json`
 * (`assetProtocol.scope`), que hoy es `%TEMP%\snat`.
 */
export function assetUrl(path: string): string {
  return convertFileSrc(path)
}

/** Manejadores de los eventos que el backend emite sin que nadie los pida. */
export interface BackendHandlers {
  onCapture: (outcome: CaptureOutcome) => void
  /**
   * Hay que abrir el editor con esta imagen (HU-33).
   *
   * Distinto de `onCapture`: aquello deja que el ajuste «abrir el editor tras
   * capturar» decida, y esto lo pidió el usuario con un atajo, así que el
   * editor se abre porque lo ha pedido.
   */
  onOpenEditor: (outcome: CaptureOutcome) => void
  onFailure: (error: AppError) => void
  onCountdown: (secondsLeft: number) => void
  onCountdownCancelled: () => void
  onConfigChanged: (config: Config) => void
  onRecording: (status: RecordingStatus | null) => void
}

/**
 * Se suscribe a todos los eventos del backend.
 *
 * @returns las funciones de baja, que hay que invocar al desmontar.
 */
export function subscribe(handlers: BackendHandlers): Promise<UnlistenFn[]> {
  return Promise.all([
    listen<CaptureOutcome>(events.captureDone, (e) => handlers.onCapture(e.payload)),
    listen<CaptureOutcome>(events.openEditor, (e) => handlers.onOpenEditor(e.payload)),
    listen<AppError>(events.captureFailed, (e) => handlers.onFailure(toAppError(e.payload))),
    listen<number>(events.countdownTick, (e) => handlers.onCountdown(e.payload)),
    listen(events.countdownCancelled, () => handlers.onCountdownCancelled()),
    listen<Config>(events.configChanged, (e) => handlers.onConfigChanged(e.payload)),
    listen<RecordingStatus | null>(events.recordingChanged, (e) => handlers.onRecording(e.payload)),
  ])
}
