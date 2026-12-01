/**
 * Tipos que cruzan el puente IPC.
 *
 * Son el reflejo exacto de las estructuras de Rust anotadas con `Serialize`.
 * Si cambia una, cambia la otra: no hay generación automática todavía.
 */

/** Rectángulo en píxeles físicos del escritorio virtual. */
export interface Rect {
  x: number
  y: number
  width: number
  height: number
}

/** Un monitor conectado. Refleja `snat_capture::MonitorInfo`. */
export interface MonitorInfo {
  id: number
  name: string
  bounds: Rect
  /** Escalado de Windows: 1 = 100 %, 1.5 = 150 %. */
  scaleFactor: number
  isPrimary: boolean
}

/** Una ventana visible. Refleja `snat_capture::WindowInfo`. */
export interface WindowInfo {
  id: number
  appName: string
  title: string
  bounds: Rect
}

/** Resultado de una captura. Refleja `flow::CaptureOutcome`. */
export interface CaptureOutcome {
  /** Ruta del PNG temporal; hay que pasarla por `convertFileSrc` para mostrarla. */
  previewPath: string
  width: number
  height: number
  bounds: Rect
  source: string
  /** Instante de la captura en RFC 3339. */
  capturedAt: string
  savedPath: string | null
  savedBytes: number | null
  copiedToClipboard: boolean
  /** La captura salió bien pero algo de la entrega falló (portapapeles ocupado). */
  warning: string | null
  /**
   * Identificador en la biblioteca, si llegó a indexarse (HU-15).
   *
   * Es lo que permite al editor guardar la edición **contra su captura**. Sin
   * él, la edición no tendría dueño y no se podría recuperar después.
   */
  captureId: number | null
  /** Documento del editor que esa captura tenía guardado, en JSON (HU-15). */
  edits: string | null
  /**
   * Imagen aplanada de la edición guardada, si la hay (HU-34).
   *
   * Es lo que hace que «Copiar editado» exista fuera del editor. `null` en
   * toda captura recién hecha y en las que nunca se editaron.
   */
  edited: string | null
}

/** Qué se captura. Refleja `snat_core::CaptureKind`. */
export type CaptureKind = 'monitor' | 'all_monitors' | 'region' | 'window' | 'scrolling'

/** A dónde va la captura. Refleja `snat_core::Destination`. */
export type Destination = 'file' | 'clipboard' | 'editor'

/** Formato de archivo. Refleja `snat_core::ImageFormat`. */
export type ImageFormat = 'png' | 'jpeg' | 'bmp' | 'webp'

/** Un preset guardado. Refleja `snat_core::Preset`. */
export interface Preset {
  id: string
  name: string
  kind: CaptureKind
  destinations: Destination[]
  format: ImageFormat
  hotkey?: string
}

/** Configuración completa. Refleja `snat_core::Config`. */
export interface Config {
  schemaVersion: number
  capture: {
    includeCursor: boolean
    delaySeconds: number
    showCountdown: boolean
    playShutterSound: boolean
  }
  output: {
    directory: string
    format: ImageFormat
    jpegQuality: number
    filenameTemplate: string
    copyToClipboard: boolean
    autoSave: boolean
    openEditor: boolean
  }
  hotkeys: {
    fullscreen: string
    region: string
    window: string
    /** Abrir en el editor la imagen del portapapeles (HU-33). */
    clipboard: string
    /** Abrir en el editor la última captura de la biblioteca (HU-33). */
    latest: string
  }
  video: VideoSettings
  /** Servicio al que subir para obtener un enlace (HU-28). */
  upload: UploadConfig
  /** Marca de agua con el logo del usuario (HU-32). */
  watermark: WatermarkConfig
  presets: Preset[]
  startMinimized: boolean
  runAtStartup: boolean
}

/** Panorámica manual en curso. Refleja `commands::PanoramaStatus`. */
export interface PanoramaStatus {
  frames: number
  /** `true` cuando ya se sabe qué parte de la ventana se desplaza. */
  tracking: boolean
  /** Qué pasó con el último fotograma pedido. */
  last: 'added' | 'unchanged' | 'jumped'
}

/** Un bloque del esquema de una captura. Refleja `commands::SketchBlock`. */
export interface SketchBlock {
  x: number
  y: number
  width: number
  height: number
  /** Color en notación CSS, listo para usar de relleno. */
  color: string
}

/**
 * Cuánto detalle conserva la simplificación. Refleja `snat_capture::Detail`.
 *
 * De una pieza por palabra (`fine`) a una por panel (`coarse`).
 */
export type SimplifyDetail = 'fine' | 'normal' | 'coarse'

/** Esquema de una captura simplificada (HU-19). Refleja `commands::Sketch`. */
export interface Sketch {
  background: string
  /** Ya en orden de pintado: cada superficie antes de lo que tiene dentro. */
  blocks: SketchBlock[]
}

/**
 * Un destino al que enviar una captura (HU-27). Refleja `commands::DestinationInfo`.
 *
 * La lista la manda el backend: la interfaz dibuja un botón por entrada, así que
 * añadir un destino al catálogo lo hace aparecer sin tocar el frontend.
 */
export interface ShareDestination {
  id: string
  label: string
  hint: string
  /** `true` si hay que pedir una carpeta antes de enviar. */
  needsFolder: boolean
}

/**
 * Una plantilla de composición (HU-24). Refleja `commands::TemplateInfo`.
 *
 * La lista la manda el backend, con el mínimo y el máximo de capturas que
 * acepta: la interfaz los usa para no ofrecer lo que no cabe.
 */
export interface CompositionTemplate {
  id: string
  label: string
  hint: string
  min: number
  max: number
  wantsTitle: boolean
}

/** Calidad de la grabación. Refleja `snat_core::Quality`. */
export type VideoQuality = 'high' | 'balanced' | 'small'

/** Ajustes de grabación. Refleja `snat_core::RecordingSettings`. */
/** Una cabecera HTTP que el usuario añade a la subida. Refleja `snat_core::Header`. */
export interface UploadHeader {
  name: string
  value: string
}

/** Servicio al que subir para obtener un enlace. Refleja `snat_core::UploadConfig`. */
export interface UploadConfig {
  /** Dirección a la que se manda la imagen. Vacía = sin configurar. */
  endpoint: string
  /** Nombre del campo del formulario que lleva el archivo. */
  field: string
  /** Cabeceras extra, para la autenticación. */
  headers: UploadHeader[]
  /** Dónde está el enlace en la respuesta: `data.link`, `files.0.url`… */
  linkPath: string
}

/** Esquina donde va la cámara. Refleja `snat_core::Corner`. */
export type CameraCorner = 'topLeft' | 'topRight' | 'bottomLeft' | 'bottomRight'

/** Silueta del recuadro de la cámara. Refleja `snat_core::Shape`. */
export type CameraShape = 'rectangle' | 'circle'

/** Cómo se compone la cámara sobre la grabación. Refleja `snat_core::Overlay`. */
export interface CameraOverlay {
  corner: CameraCorner
  /** Anchura de la cámara, en porcentaje de la del vídeo. */
  scale: number
  /** Separación desde los bordes, también en porcentaje. */
  margin: number
  shape: CameraShape
}

/** Una cámara que el sistema ve. Refleja `snat_record::camera::Device`. */
export interface CameraDevice {
  index: number
  label: string
}

export interface VideoSettings {
  fps: number
  quality: VideoQuality
  includeCursor: boolean
  /** Superponer la cámara web a la grabación (HU-09). */
  camera: boolean
  /** Cuál de las cámaras, por su índice en la lista del sistema. */
  cameraIndex: number
  /** Dónde va la cámara y qué tamaño tiene. */
  cameraOverlay: CameraOverlay
  /** Grabar el micrófono predeterminado (HU-10). */
  microphone: boolean
  /** Grabar lo que suena por los altavoces (HU-10). */
  systemAudio: boolean
  directory: string
  filenameTemplate: string
}

/** En qué punto está la grabación. Refleja `snat_record::State`. */
export type RecordingState = 'idle' | 'recording' | 'paused'

/** Grabación en curso. Refleja `commands::RecordingStatus`. */
export interface RecordingStatus {
  state: RecordingState
  /** Tiempo grabado en `mm:ss`, ya formateado por el backend. */
  elapsed: string
  path: string
  width: number
  height: number
}

/** Grabación terminada. Refleja `snat_record::Finished`. */
export interface FinishedRecording {
  path: string
  /** Duración en segundos, sin contar las pausas. */
  duration: number
  bytes: number
  size: [width: number, height: number]
}

/** Una captura indexada en la biblioteca. Refleja `snat_library::Capture`. */
export interface Capture {
  id: number
  /** Archivo en disco. Puede haber desaparecido si el usuario lo movió. */
  path: string
  /** Miniatura para la galería; `null` si no se pudo generar. */
  thumbnail: string | null
  /** Instante de la captura en RFC 3339, hora local. */
  capturedAt: string
  source: string
  width: number
  height: number
  bytes: number
  favorite: boolean
  /** Texto reconocido por OCR, cuando lo haya (HU-23). */
  text: string | null
  /**
   * Logo que esta captura lleva **quemado dentro del archivo** (HU-32).
   *
   * Solo lo tienen las que pasaron por la versión de Snat que estampaba la
   * marca reescribiendo el archivo. Eso ya no se hace, pero lo hecho no se
   * puede deshacer, y sirve para no pintarles una segunda marca encima.
   */
  watermark: string | null
  /** Documento del editor guardado para esta captura, en JSON (HU-15). */
  edits: string | null
  /**
   * Imagen aplanada de la edición guardada (HU-34).
   *
   * `null` si nunca se editó, si se volvió al original, o si la edición se
   * guardó con una versión de Snat anterior a esta imagen: en ese caso hay
   * `edits` pero no `edited`, y la galería lo dice.
   */
  edited: string | null
  /**
   * Miniatura de la versión editada, para la vista «ediciones» de la galería
   * (HU-34). `null` si no hay edición, o si la edición es anterior a que
   * existiera y aún no se ha rellenado.
   */
  editedThumbnail: string | null
  /**
   * El fragmento de código del que salió esta imagen, en JSON (HU-39).
   *
   * Solo lo tienen las imágenes que Snat fabricó desde código. Es lo que hace
   * que la galería pueda ofrecer «Editar código»: con esto se reabre la
   * pantalla, se cambia el texto y se regenera el PNG. `null` en una captura de
   * pantalla, que no vino de ningún texto.
   */
  snippet: string | null
  /**
   * Espacio de trabajo al que pertenece, o `null` si no está en ninguno (HU-31).
   *
   * Lo pone la biblioteca al indexarla, con el espacio activo en ese momento,
   * y cambia solo al moverla.
   */
  workspace: number | null
  /** Etiquetas del usuario, en orden alfabético. */
  tags: string[]
}

/** Lo que queda de guardar una imagen de código (HU-39). */
export interface ImagenDeCodigo {
  /** Ficha de la biblioteca a la que pertenece la imagen. */
  id: number
  /** Archivo escrito. */
  path: string
  width: number
  height: number
  bytes: number
}

/** Filtros de la galería. Refleja `snat_library::Query`. */
export interface LibraryQuery {
  text?: string | null
  tag?: string | null
  /**
   * Solo las capturas de este espacio de trabajo (HU-31).
   *
   * Por identificador y no por nombre, al revés que `tag`: un espacio se puede
   * renombrar y el filtro tiene que seguir apuntando al mismo sitio.
   */
  workspace?: number | null
  /** Solo las capturas que no están en ningún espacio (HU-31). Manda sobre `workspace`. */
  withoutWorkspace?: boolean
  favoritesOnly?: boolean
  /** Solo las tomadas desde este instante, incluido, en RFC 3339 (HU-25). */
  from?: string | null
  /** Solo las tomadas antes de este instante, excluido, en RFC 3339 (HU-25). */
  to?: string | null
  limit?: number
  offset?: number
}

/**
 * Las copias temporales de una captura para el visor (HU-25). Refleja
 * `commands::StagedCapture`.
 *
 * Las dos rutas hay que pasarlas por `assetUrl`. Van limpias: la marca de agua
 * se pinta encima como capa.
 */
export interface StagedCapture {
  original: string
  /** La versión editada aplanada, si la captura tiene una guardada (HU-34). */
  edited: string | null
}

/** Una etiqueta con cuántas capturas la llevan. */
export type TagCount = [name: string, count: number]

/** Un espacio de trabajo (HU-31). Refleja `snat_library::Workspace`. */
export interface Workspace {
  id: number
  name: string
  /** Cuándo se creó, en RFC 3339 con la hora local. */
  createdAt: string
  /** Cuántas capturas contiene ahora mismo. */
  total: number
  /** `true` si es en el que se está trabajando: lo que se capture cae aquí. */
  active: boolean
}

/** Un logo guardado para la marca de agua (HU-32). Refleja `logos::Logo`. */
export interface Logo {
  /** Nombre del archivo; es lo que guarda `watermark.logo`. */
  name: string
  /** Ruta completa; hay que pasarla por `convertFileSrc` para mostrarla. */
  path: string
  width: number
  height: number
}

/** Esquina donde va la marca de agua. Refleja `WatermarkCorner`. */
export type WatermarkCorner = 'topLeft' | 'topRight' | 'bottomLeft' | 'bottomRight'

/**
 * Cómo se estampa la marca de agua (HU-32). Refleja `WatermarkStyle`.
 *
 * Existen porque el logo puesto tal cual, con su color, se ve como una pegatina
 * encima de la captura y no como una marca de agua.
 */
export type WatermarkStyle = 'logo' | 'discreet' | 'tiled' | 'centered'

/** Ajustes de la marca de agua (HU-32). Refleja `WatermarkConfig`. */
export interface WatermarkConfig {
  enabled: boolean
  /** Nombre del logo elegido, o `null` si aún no hay ninguno. */
  logo: string | null
  style: WatermarkStyle
  /** Solo lo usan los estilos que van en una esquina. */
  corner: WatermarkCorner
  /** Anchura del logo como porcentaje de la captura, de 1 a 50. */
  scale: number
  /** Separación al borde como porcentaje de la anchura, de 0 a 25. */
  margin: number
  /** Opacidad, de 1 a 100. */
  opacity: number
}

/** Una imagen que no se pudo importar, y por qué. Refleja `import::FailedImport`. */
export interface FailedImport {
  /** Nombre del archivo, que es lo que el usuario reconoce. */
  name: string
  /** Motivo en una línea. */
  reason: string
}

/** Qué pasó al traer imágenes a la biblioteca. Refleja `import::ImportSummary`. */
export interface ImportSummary {
  /** Cuántas quedaron indexadas. */
  imported: number
  /** Cuántas se dejaron estar: ya conocidas, o retiradas por el usuario. */
  skipped: number
  /** Las que no se pudieron leer. */
  failed: FailedImport[]
}

/** Lo que el overlay recibe al abrirse. Refleja `overlay::OverlayContext`. */
export interface OverlayContext {
  mode: 'region' | 'window'
  backgroundPath: string
  desktop: Rect
  windows: WindowInfo[]
}

/** Error de un comando. Refleja la serialización de `error::AppError`. */
export interface AppError {
  /** Categoría estable: `capture`, `config`, `preview`, `preset`, `expired`… */
  kind: string
  message: string
  /** Cadena de causas, de la más externa a la más interna. */
  causes: string[]
}

/**
 * Normaliza cualquier valor rechazado por `invoke` a un {@link AppError}.
 *
 * Tauri devuelve el error ya serializado, pero un fallo del propio puente
 * (comando inexistente, permiso denegado) llega como cadena suelta.
 */
export function toAppError(value: unknown): AppError {
  if (typeof value === 'object' && value !== null && 'message' in value) {
    const candidate = value as Partial<AppError>
    return {
      kind: candidate.kind ?? 'desconocido',
      message: String(candidate.message),
      causes: candidate.causes ?? [],
    }
  }
  return { kind: 'desconocido', message: String(value), causes: [] }
}
