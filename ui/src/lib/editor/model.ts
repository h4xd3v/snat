/**
 * Modelo del editor de anotaciones (HU-15).
 *
 * # Por qué el modelo vive aparte del lienzo
 *
 * Konva sabe dibujar y arrastrar, pero no sabe qué es un documento ni qué
 * significa deshacer. Aquí está esa parte: estructuras de datos inmutables y
 * funciones puras, sin `window`, sin lienzo y sin Konva. Eso permite probar la
 * lógica —que es donde viven los errores de verdad— sin montar un navegador, y
 * deja el componente reducido a pintar lo que el modelo dice.
 *
 * Las anotaciones son **no destructivas**: cada una sigue siendo un objeto
 * editable después de crearla. La imagen solo se aplana al exportar.
 */

import type { NombreNerd } from '../icons/nerd.generated'

/** Un punto en píxeles de la imagen capturada, no de la pantalla. */
export interface Point {
  x: number
  y: number
}

/** Un rectángulo ya normalizado: anchura y altura nunca son negativas. */
export interface Box {
  x: number
  y: number
  width: number
  height: number
}

/** Herramienta activa en la barra. `select` no crea nada, solo elige. */
export type Tool =
  | 'select'
  | 'arrow'
  | 'line'
  | 'rect'
  | 'ellipse'
  | 'text'
  | 'blur'
  | 'pixelate'
  | 'redact'
  | 'highlight'
  | 'step'
  | 'stamp'
  | 'magnify'

/** Tipos de anotación que se pueden dibujar. Es {@link Tool} sin `select`. */
export type AnnotationKind = Exclude<Tool, 'select'>

/** Identificador único dentro de un documento. */
export type AnnotationId = string

/** Aspecto de una anotación. Lo fija la barra de herramientas al crearla. */
export interface Style {
  /** Color del trazo y del texto, en notación CSS. */
  color: string
  /** Grosor del trazo en píxeles de la imagen. */
  strokeWidth: number
  /** Relleno de rectángulo y elipse; `null` deja solo el contorno. */
  fill: string | null
  /** Cuerpo de la tipografía, en píxeles de la imagen. */
  fontSize: number
  /**
   * Intensidad de la ocultación (HU-17): radio del difuminado o lado del
   * bloque de pixelado, en píxeles de la imagen.
   *
   * Cuanto más alta, menos queda de lo que había debajo. Ver [`Mask`].
   */
  maskStrength: number
  /**
   * Si la lupa lleva marco (HU-38): el borde de la copia, el recuadro de la
   * zona de origen y la línea que los une. Sin marco solo queda la copia
   * ampliada, flotando, para ponerla encima de algo sin que se note.
   *
   * Es opcional porque las ediciones guardadas antes de existir no lo traen,
   * y ausente significa con marco, que es como nacían.
   */
  magnifierFrame?: boolean
}

interface Common {
  id: AnnotationId
  style: Style
}

/** Anotación definida por dos puntos: flecha o línea. */
export interface Segment extends Common {
  kind: 'arrow' | 'line'
  from: Point
  to: Point
}

/** Anotación definida por un rectángulo: rectángulo o elipse. */
export interface Shape extends Common {
  kind: 'rect' | 'ellipse' | 'highlight'
  box: Box
}

/**
 * Anotación que tapa lo que hay debajo (HU-17).
 *
 * # Cuál de las tres usar
 *
 * `redact` sustituye la zona por un bloque de color y es la **única que
 * garantiza** que lo tapado no se puede recuperar: los píxeles originales
 * dejan de existir en la imagen exportada.
 *
 * `blur` y `pixelate` transforman los píxeles en vez de sustituirlos. Con
 * intensidad baja, y sobre todo con pixelado sobre texto corto —un número de
 * cuatro cifras, un nombre—, existen ataques publicados que recuperan el
 * original probando candidatos hasta dar con el que produce el mismo resultado.
 * Sirven para quitar ruido de una captura, no para proteger un secreto.
 *
 * Esa diferencia es la razón de que sean tipos distintos y no una opción, y de
 * que la interfaz lo advierta en vez de dejarlo a la intuición.
 */
export interface Mask extends Common {
  kind: 'blur' | 'pixelate' | 'redact'
  box: Box
}

/**
 * Marca de paso numerada (HU-16).
 *
 * # Por qué el número no se guarda aquí
 *
 * El número **no es un campo**: se deduce de la posición de la marca entre las
 * demás marcas del documento. Guardarlo obligaría a mantenerlo a mano en cada
 * borrado, cada deshacer y cada reordenación, y bastaría un olvido para tener
 * dos pasos «3» o saltar del 2 al 4.
 *
 * Derivándolo, borrar el paso 2 de cinco renumera los siguientes sin que nadie
 * tenga que acordarse, que es justo lo que se espera al montar una guía.
 */
export interface Step extends Common {
  kind: 'step'
  /** Centro de la marca, en píxeles de la imagen. */
  at: Point
}

/**
 * Sello gráfico (HU-16).
 *
 * Un icono prehecho que se pone de un clic: un visto, un aspa, un aviso. Lo que
 * en una captura se dibujaría a mano cada vez y nunca sale igual dos veces.
 *
 * A diferencia de una marca de paso, **no lleva número**: no forma parte de una
 * secuencia, así que ni se autoincrementa ni se renumera al borrar otro.
 */
export interface Stamp extends Common {
  kind: 'stamp'
  /** Centro del sello, en píxeles de la imagen. */
  at: Point
  /** Cuál de los iconos. */
  glyph: StampGlyph
}

/** Los sellos que se trazan con geometría propia. Ver `sellos.ts`. */
export type SelloTrazado = 'tick' | 'cross' | 'warning' | 'star' | 'skull'

/**
 * Los sellos que son un glifo de Nerd Fonts: la familia `sello-` de
 * `glifos.lista`. El nombre es lo que se guarda en la edición, no el punto de
 * código, que puede cambiar con la versión de la fuente.
 */
export type SelloNerd = Extract<NombreNerd, `sello-${string}`>

/** Los sellos disponibles. */
export type StampGlyph = SelloTrazado | SelloNerd

/** `true` si el sello se pinta como glifo de la fuente y no como trazado. */
export function esSelloNerd(glyph: StampGlyph): glyph is SelloNerd {
  return glyph.startsWith('sello-')
}

/** Anotación de texto, anclada por su esquina superior izquierda. */
export interface TextNote extends Common {
  kind: 'text'
  at: Point
  text: string
  /**
   * Ancho de la caja en píxeles de la imagen, cuando el usuario la fijó (HU-37).
   *
   * Sin él la nota mide lo que mide su línea. Con él el texto se parte en
   * líneas para caber, que es lo que hace de una nota una **caja** de texto:
   * se fija arrastrando un tirador lateral, y desde entonces el cuerpo de
   * letra y el ancho van cada uno por su lado.
   */
  width?: number
}

/** Ancho mínimo de una caja de texto, en píxeles de la imagen (HU-37). */
export const MIN_TEXT_WIDTH = 24

/**
 * Lupa: una zona de la imagen repetida más grande en otro sitio (HU-38).
 *
 * Es la respuesta a «hay apartados que no se ven»: un menú de doce píxeles,
 * un icono, un número en una tabla. Se encuadra la zona y aparece al lado su
 * copia ampliada, con un marco que las une. La copia **se mueve y se
 * redimensiona** como cualquier caja; la zona de origen se queda donde se
 * encuadró, porque es lo que se está señalando.
 *
 * El aumento no se guarda: es la relación entre los dos tamaños. Hacer la copia
 * más grande es ampliar más, y así no hay dos números que puedan discrepar.
 */
export interface Magnifier extends Common {
  kind: 'magnify'
  /** Zona de la imagen que se amplía. */
  box: Box
  /** Dónde se pinta la copia ampliada. */
  inset: Box
}

/** Aumento con el que nace una lupa. */
export const MAGNIFY_FACTOR = 2

/** Separación entre la zona de origen y su copia al crearla, en píxeles. */
const MAGNIFY_GAP = 16

/** Cualquier anotación del documento. */
export type Annotation = Segment | Shape | Mask | Step | Stamp | TextNote | Magnifier

/**
 * Lo que se está editando.
 *
 * No son solo las anotaciones: el recorte (HU-18) también forma parte del
 * documento, y por eso entra en el historial. Recortar y deshacer el recorte
 * tienen que funcionar igual que dibujar y deshacer el dibujo.
 */
export interface Doc {
  /** Anotaciones en orden, de la más al fondo a la más al frente. */
  annotations: Annotation[]
  /**
   * Imagen que se pinta debajo, o `null` para la captura tal como llegó.
   *
   * Solo cambia al quitar un objeto (HU-20), que es la única operación que no
   * se puede representar con una anotación: hay que recalcular píxeles. Al
   * vivir en el documento, deshacer devuelve la imagen anterior sin código
   * aparte, y el archivo original nunca se toca —cada paso deja una copia
   * nueva—.
   */
  base: string | null
  /**
   * Giros de un cuarto de vuelta aplicados a la imagen, de 0 a 3 (HU-18).
   *
   * Solo cuartos: girar un ángulo cualquiera obliga a remuestrear y ensucia el
   * texto de una captura, que es lo último que se quiere. Con cuartos el giro es
   * exacto —los píxeles se reordenan, no se recalculan—.
   */
  turns: number
  /**
   * Factor de tamaño de la imagen; `1` la deja como está (HU-18).
   *
   * Sirve para bajar el peso de una captura enorme sin salir a otro programa.
   */
  zoom: number
  /**
   * Margen añadido alrededor de la imagen, en píxeles (HU-18).
   *
   * Es el «lienzo extendido»: hace sitio fuera de la captura para poner una
   * flecha o una nota sin taparla.
   */
  margin: number
  /** Acabado de la imagen entera (HU-22). */
  effects: Effects
  /**
   * Región de la captura original que se está mostrando, o `null` si se ve
   * entera.
   *
   * Va siempre en coordenadas de la **captura original**, no del recorte
   * anterior: así recortar dos veces no obliga a encadenar conversiones para
   * saber qué trozo de la imagen hay que pintar.
   */
  crop: Box | null
}

/**
 * Acabado de la imagen entera (HU-22).
 *
 * No son anotaciones: no se colocan en un sitio ni se seleccionan, se aplican al
 * marco de la captura. Por eso viven en el documento y no en la lista, y por eso
 * entran en el historial como cualquier otro cambio.
 */
export interface Effects {
  /** Grosor del borde en píxeles de la imagen; `0` deja la captura a hueso. */
  border: number
  /** Color del borde, en notación CSS. */
  borderColor: string
  /** Difuminado de la sombra; `0` la quita. */
  shadow: number
  /** Radio de las esquinas redondeadas; `0` las deja rectas. */
  corners: number
  /**
   * Recortar el contorno como papel rasgado.
   *
   * Es incompatible con las esquinas redondeadas —las dos definen la silueta—,
   * así que manda el rasgado cuando los dos están puestos.
   */
  torn: boolean
}

/** Sin ningún acabado: la captura tal cual. */
export function defaultEffects(): Effects {
  return { border: 0, borderColor: '#0D1B2A', shadow: 0, corners: 0, torn: false }
}

/**
 * Cuánto espacio hay que dejar alrededor de la imagen para que quepa el acabado.
 *
 * Sin esto el borde se cortaría por la mitad y la sombra no se vería: el
 * escenario mide lo que la captura, y lo que se sale no se exporta.
 *
 * La sombra ocupa más que su difuminado porque además cae un poco hacia abajo;
 * ver [`shadowOffset`].
 */
export function frameMargin(effects: Effects): number {
  if (effects.shadow === 0 && effects.border === 0) return 0

  return Math.ceil(effects.border + effects.shadow * 2)
}

/** Cuánto cae la sombra hacia abajo y a la derecha, en píxeles. */
export function shadowOffset(effects: Effects): number {
  // La mitad del difuminado: lo justo para que se lea como relieve y no como un
  // halo, que es lo que sale con desplazamiento cero.
  return Math.round(effects.shadow / 2)
}

/**
 * Contorno de papel rasgado alrededor de una imagen (HU-22).
 *
 * Recorre el perímetro dando pasos cortos y mete cada vértice hacia dentro una
 * cantidad que depende solo de su posición: la misma imagen da siempre el mismo
 * rasgado. Si dependiera del azar, el borde bailaría en cada redibujado, que
 * ocurre en cada cambio del documento.
 *
 * Con `amplitude` a cero devuelve las cuatro esquinas, que es el rectángulo de
 * siempre.
 */
export function tornEdge(size: { width: number; height: number }, amplitude: number): Point[] {
  const { width, height } = size
  const corners = [
    { x: 0, y: 0 },
    { x: width, y: 0 },
    { x: width, y: height },
    { x: 0, y: height },
  ]

  if (amplitude <= 0) return corners

  // Un paso más corto que la amplitud daría picos altos y estrechos, que parecen
  // una sierra; algo más largo se lee como papel.
  const step = Math.max(4, amplitude * 1.6)
  const points: Point[] = []

  for (let side = 0; side < 4; side++) {
    const from = corners[side]!
    const to = corners[(side + 1) % 4]!
    const length = Math.hypot(to.x - from.x, to.y - from.y)
    const cuts = Math.max(1, Math.round(length / step))

    // Hacia dónde es «adentro» en este lado.
    const inward = { x: Math.sign(width / 2 - (from.x + to.x) / 2), y: Math.sign(height / 2 - (from.y + to.y) / 2) }

    for (let cut = 0; cut < cuts; cut++) {
      const t = cut / cuts
      const bite = jitter(side * 1013 + cut) * amplitude

      points.push({
        x: from.x + (to.x - from.x) * t + inward.x * bite,
        y: from.y + (to.y - from.y) * t + inward.y * bite,
      })
    }
  }

  return points
}

/**
 * Un número entre 0 y 1 que depende solo de `seed`.
 *
 * Es la mezcla entera de siempre: barata, sin estado y repetible, que es lo
 * único que se le pide.
 */
function jitter(seed: number): number {
  let value = Math.imul(seed ^ 0x9e3779b9, 0x85ebca6b)
  value = Math.imul(value ^ (value >>> 13), 0xc2b2ae35)
  return ((value ^ (value >>> 16)) >>> 0) / 0xffffffff
}

/** Documento sin anotaciones, sin recortar y sin acabado. */
export function emptyDoc(): Doc {
  return {
    annotations: [],
    crop: null,
    base: null,
    turns: 0,
    zoom: 1,
    margin: 0,
    effects: defaultEffects(),
  }
}

/**
 * `true` si el documento no dice nada sobre la captura.
 *
 * No es «no hay anotaciones»: recortar, girar, cambiar el tamaño, añadir
 * margen, quitar un objeto y el acabado también son edición, y viven en el
 * documento igual que un rectángulo dibujado. Con la cuenta de anotaciones por
 * medida, recortar una captura dejaba «Guardar edición» inactivo y el recorte
 * no se podía guardar, que es como se reportó: «al recortar imagen luego no me
 * aparece guardar editado».
 *
 * Se compara contra [`emptyDoc`] campo por campo. Si algún día `Doc` crece,
 * esto es lo que hay que ampliar; la prueba que recorre las claves del
 * documento está para que no se olvide.
 */
export function isPristine(doc: Doc): boolean {
  const virgin = emptyDoc()
  return (
    doc.annotations.length === 0 &&
    doc.base === null &&
    doc.crop === null &&
    doc.turns === virgin.turns &&
    doc.zoom === virgin.zoom &&
    doc.margin === virgin.margin &&
    sameEffects(doc.effects, virgin.effects)
  )
}

/** `true` si dos acabados son el mismo. */
function sameEffects(a: Effects, b: Effects): boolean {
  return (Object.keys(b) as (keyof Effects)[]).every((key) => a[key] === b[key])
}

/**
 * Color con el que se rellena el lienzo extendido.
 *
 * Blanco, porque una captura ampliada acaba casi siempre en un documento.
 */
export const CANVAS_FILL = '#FFFFFF'

/** Cuánto puede reducirse o ampliarse la imagen. */
export const ZOOM_RANGE = { min: 0.1, max: 4 } as const

/**
 * Gira la imagen un cuarto de vuelta a la derecha (HU-18).
 *
 * Las anotaciones giran con ella: una flecha que señalaba algo tiene que seguir
 * señalándolo. Un punto `(x, y)` de un lienzo de `ancho × alto` acaba en
 * `(alto - y, x)`, que es la rotación de toda la vida escrita para píxeles.
 *
 * `size` es el tamaño **visible antes** de girar.
 */
export function rotateDoc(doc: Doc, size: { width: number; height: number }): Doc {
  const turn = (point: Point): Point => ({ x: size.height - point.y, y: point.x })

  const annotations = doc.annotations.map((annotation): Annotation => {
    switch (annotation.kind) {
      case 'arrow':
      case 'line':
        return { ...annotation, from: turn(annotation.from), to: turn(annotation.to) }
      case 'step':
      case 'stamp':
      case 'text':
        return { ...annotation, at: turn(annotation.at) }
      case 'magnify':
        return {
          ...annotation,
          box: turnBox(annotation.box, turn),
          inset: turnBox(annotation.inset, turn),
        }
      default:
        return { ...annotation, box: turnBox(annotation.box, turn) }
    }
  })

  return { ...doc, annotations, turns: (doc.turns + 1) % 4 }
}

/**
 * Gira una caja por dos esquinas opuestas y la vuelve a normalizar: al girar,
 * la que era superior izquierda deja de serlo.
 */
function turnBox(box: Box, turn: (point: Point) => Point): Box {
  const a = turn({ x: box.x, y: box.y })
  const b = turn({ x: box.x + box.width, y: box.y + box.height })
  return boxFrom(a, b)
}

/**
 * Cambia el tamaño de la imagen (HU-18).
 *
 * Las anotaciones se escalan con ella. El grosor del trazo **no** se toca: son
 * píxeles de pantalla y a la mitad de tamaño un trazo de 4 px sigue queriendo
 * verse, no convertirse en 2.
 */
export function resizeDoc(doc: Doc, zoom: number): Doc {
  const clamped = Math.min(Math.max(zoom, ZOOM_RANGE.min), ZOOM_RANGE.max)
  const factor = clamped / doc.zoom

  const annotations = doc.annotations.map((annotation) =>
    applyTransform(annotation, {
      dx: 0,
      dy: 0,
      scaleX: factor,
      scaleY: factor,
    }),
  )

  // `applyTransform` escala el tamaño pero no mueve el ancla proporcionalmente;
  // eso se hace aquí, que es donde se sabe que el cambio es global.
  const moved = annotations.map((annotation) => scaleAnchor(annotation, factor))

  return { ...doc, annotations: moved, zoom: clamped }
}

/** Mueve el ancla de una anotación al escalar la imagen entera. */
function scaleAnchor(annotation: Annotation, factor: number): Annotation {
  const at = (point: Point): Point => ({ x: point.x * factor, y: point.y * factor })

  switch (annotation.kind) {
    case 'arrow':
    case 'line':
      return { ...annotation, from: at(annotation.from), to: at(annotation.to) }
    case 'step':
    case 'stamp':
    case 'text':
      return { ...annotation, at: at(annotation.at) }
    case 'magnify':
      return {
        ...annotation,
        box: { ...annotation.box, ...at(annotation.box) },
        inset: { ...annotation.inset, ...at(annotation.inset) },
      }
    default:
      return {
        ...annotation,
        box: { ...annotation.box, x: annotation.box.x * factor, y: annotation.box.y * factor },
      }
  }
}

/**
 * Amplía el lienzo alrededor de la imagen (HU-18).
 *
 * Las anotaciones se desplazan con la imagen, que se queda centrada en el
 * lienzo nuevo. Poner el margen a cero lo deshace.
 */
export function extendDoc(doc: Doc, margin: number): Doc {
  const next = Math.max(0, Math.round(margin))
  const shift = next - doc.margin

  const annotations = doc.annotations.map((annotation) =>
    applyTransform(annotation, { dx: shift, dy: shift, scaleX: 1, scaleY: 1 }),
  )

  return { ...doc, annotations, margin: next }
}

/** Qué se hace con la zona que el usuario arrastra sobre la imagen. */
export type RegionMode = 'crop' | 'heal'

/** Ruta de la imagen que hay que pintar debajo. */
export function baseOf(doc: Doc, original: string): string {
  return doc.base ?? original
}

/** Estilo inicial: rojo de marca, trazo visible sobre capturas de interfaz. */
export function defaultStyle(): Style {
  return {
    color: '#E63946',
    strokeWidth: 4,
    fill: null,
    fontSize: 24,
    maskStrength: 14,
    magnifierFrame: true,
  }
}

/** `true` si la lupa con este estilo lleva marco; ausente cuenta como sí. */
export function hasMagnifierFrame(style: Style): boolean {
  return style.magnifierFrame ?? true
}

/**
 * Rectángulo normalizado a partir de dos esquinas cualesquiera.
 *
 * Arrastrar hacia arriba o hacia la izquierda produce anchuras negativas, que
 * ni Konva ni la exportación saben dibujar. Normalizar aquí evita repetir la
 * corrección en cada sitio que consume una caja.
 */
export function boxFrom(a: Point, b: Point): Box {
  return {
    x: Math.min(a.x, b.x),
    y: Math.min(a.y, b.y),
    width: Math.abs(b.x - a.x),
    height: Math.abs(b.y - a.y),
  }
}

/**
 * Identificador libre para la siguiente anotación.
 *
 * Se deriva de los que ya existen en lugar de salir de un contador global o de
 * `Math.random`: así la función es pura y el mismo documento siempre da el
 * mismo identificador, que es lo que hace las pruebas legibles.
 */
export function nextId(doc: Doc): AnnotationId {
  const used = doc.annotations
    .map((annotation) => Number.parseInt(annotation.id, 10))
    .filter((value) => Number.isFinite(value))

  const highest = used.length > 0 ? Math.max(...used) : 0
  return String(highest + 1)
}

/**
 * Construye una anotación del tipo pedido a partir del arrastre del usuario.
 *
 * `from` es donde empezó a arrastrar y `to` donde soltó. El texto nace vacío:
 * el usuario lo escribe después, y una nota sin texto se descarta al confirmar.
 */
export function createAnnotation(
  kind: AnnotationKind,
  style: Style,
  from: Point,
  to: Point,
  id: AnnotationId,
  /** Tamaño de lo que se ve; la lupa lo usa para colocar su copia donde quepa. */
  within?: { width: number; height: number },
): Annotation {
  switch (kind) {
    case 'arrow':
    case 'line':
      return { id, kind, style, from, to }
    case 'rect':
    case 'ellipse':
    case 'highlight':
    case 'blur':
    case 'pixelate':
    case 'redact':
      return { id, kind, style, box: boxFrom(from, to) }
    case 'step':
      // Una marca de paso se pone de un clic: no tiene sentido arrastrarla para
      // darle tamaño, así que se ancla donde se pulsó.
      return { id, kind, style, at: from }
    case 'stamp':
      // Los sellos no se crean por aquí: necesitan saber cuál son. Ver
      // [`createStamp`]. Se acepta el tipo para que el `switch` siga siendo
      // exhaustivo y el compilador avise si algún día se olvida.
      return createStamp(style, from, 'tick', id)
    case 'text':
      return { id, kind, style, at: from, text: '' }
    case 'magnify': {
      const box = boxFrom(from, to)
      return { id, kind, style, box, inset: placeInset(box, within) }
    }
  }
}

/**
 * Dónde nace la copia de una lupa: al doble, y en el primer lado donde quepa.
 *
 * Se prueba a la derecha, a la izquierda, debajo y encima, en ese orden. Antes
 * iba siempre a la derecha, y encuadrar algo pegado al borde derecho dejaba la
 * copia fuera de la imagen, donde no se veía ni se podía coger. Si no cabe en
 * ningún lado —la zona es casi toda la imagen— se mete dentro, pegada al
 * borde, que al menos se ve.
 *
 * Sin `within` no hay con qué comprobar, y va a la derecha como siempre.
 */
export function placeInset(box: Box, within?: { width: number; height: number }): Box {
  const width = box.width * MAGNIFY_FACTOR
  const height = box.height * MAGNIFY_FACTOR

  const candidates: Point[] = [
    { x: box.x + box.width + MAGNIFY_GAP, y: box.y },
    { x: box.x - MAGNIFY_GAP - width, y: box.y },
    { x: box.x, y: box.y + box.height + MAGNIFY_GAP },
    { x: box.x, y: box.y - MAGNIFY_GAP - height },
  ]
  const right = candidates[0]!

  if (within === undefined) return { ...right, width, height }

  const fits = (at: Point) =>
    at.x >= 0 && at.y >= 0 && at.x + width <= within.width && at.y + height <= within.height
  const chosen = candidates.find(fits) ?? {
    x: Math.max(0, Math.min(right.x, within.width - width)),
    y: Math.max(0, Math.min(right.y, within.height - height)),
  }

  return { ...chosen, width, height }
}

/** `true` si el punto cae dentro de la caja. */
export function contains(box: Box, point: Point): boolean {
  return (
    point.x >= box.x &&
    point.y >= box.y &&
    point.x <= box.x + box.width &&
    point.y <= box.y + box.height
  )
}

/** Por dónde se cogió una lupa al arrastrarla (HU-38). */
export type MagnifierGrip = 'copy' | 'whole'

/**
 * Un bloque del esquema devuelto por el backend (HU-19).
 *
 * Se declara aquí, y no se importa de `types`, para que el modelo siga siendo
 * puro y comprobable sin nada del transporte.
 */
export interface SketchBlock {
  x: number
  y: number
  width: number
  height: number
  color: string
}

/**
 * Convierte un esquema en anotaciones (HU-19).
 *
 * # Por qué anotaciones y no una imagen
 *
 * El backend devuelve rectángulos porque así la simplificación entra en el
 * documento como cualquier otro dibujo: se puede mover un bloque que tapa de
 * más, borrar el que sobra, o deshacerla entera de una vez. Si volviera una
 * imagen ya simplificada, no habría vuelta atrás salvo rehacer la captura.
 *
 * # Qué se añade
 *
 * Primero un rectángulo del tamaño de lo visible con el color de fondo, que es
 * lo que borra el original; después cada bloque en el orden en que llegan, que
 * el backend ya deja con cada superficie antes de su interior.
 *
 * Los bloques van **sin trazo**: un borde alrededor de cada uno convertiría el
 * esquema en una cuadrícula y competiría con las anotaciones de verdad.
 */
export function sketchAnnotations(
  sketch: { background: string; blocks: SketchBlock[] },
  size: { width: number; height: number },
  firstId: number,
): Annotation[] {
  const flat = (color: string): Style => ({
    ...defaultStyle(),
    color,
    fill: color,
    strokeWidth: 0,
  })

  const backdrop: Annotation = {
    id: String(firstId),
    kind: 'rect',
    style: flat(sketch.background),
    box: { x: 0, y: 0, width: size.width, height: size.height },
  }

  return [
    backdrop,
    ...sketch.blocks.map((block, index): Annotation => ({
      id: String(firstId + index + 1),
      kind: 'rect',
      style: flat(block.color),
      box: { x: block.x, y: block.y, width: block.width, height: block.height },
    })),
  ]
}

/**
 * Pone un esquema en el documento, quitando antes el que hubiera (HU-19).
 *
 * # Por qué sustituye y no añade
 *
 * Cambiar el nivel de detalle y volver a simplificar es la forma normal de
 * usarlo. Si cada pasada se apilara sobre la anterior, la nueva quedaría
 * **debajo** —los esquemas van al fondo— y el usuario vería que no pasa nada.
 *
 * `previous` son los identificadores que dejó la pasada anterior. Los que ya no
 * existan se ignoran, así que llamar después de deshacer no rompe nada.
 */
export function replaceSketch(
  doc: Doc,
  previous: readonly AnnotationId[],
  blocks: Annotation[],
): Doc {
  const stale = new Set(previous)
  const kept = doc.annotations.filter((annotation) => !stale.has(annotation.id))

  return { ...doc, annotations: [...blocks, ...kept] }
}

/**
 * Crea un sello (HU-16).
 *
 * Tiene fábrica propia porque necesita un dato que las demás anotaciones no
 * tienen —cuál de los iconos es— y meterlo en el estilo, que va de color y
 * tamaño, sería esconderlo donde nadie lo busca.
 */
export function createStamp(
  style: Style,
  at: Point,
  glyph: StampGlyph,
  id: AnnotationId,
): Stamp {
  return { id, kind: 'stamp', style, at, glyph }
}

/**
 * Radio de un sello, en píxeles de la imagen.
 *
 * Se deriva del cuerpo de la tipografía, igual que el de una marca de paso: son
 * dos marcas del mismo tamaño aparente y tienen que crecer juntas.
 */
export function stampRadius(style: Style): number {
  return stepRadius(style)
}

/**
 * `true` si la anotación tiene entidad suficiente para conservarse.
 *
 * Un clic sin arrastre crea una forma de cero píxeles que el usuario no ve y no
 * puede volver a seleccionar; descartarla evita ir acumulando basura invisible.
 * El texto es la excepción: nace sin tamaño y lo gana al escribirse.
 */
export function isSubstantial(annotation: Annotation): boolean {
  const MINIMUM = 3

  switch (annotation.kind) {
    case 'arrow':
    case 'line': {
      const dx = annotation.to.x - annotation.from.x
      const dy = annotation.to.y - annotation.from.y
      return Math.hypot(dx, dy) >= MINIMUM
    }
    case 'rect':
    case 'ellipse':
    case 'highlight':
    case 'blur':
    case 'pixelate':
    case 'redact':
    case 'magnify':
      return annotation.box.width >= MINIMUM && annotation.box.height >= MINIMUM
    case 'step':
    case 'stamp':
      // Siempre cuentan: nacen de un clic y ya están completas.
      return true
    case 'text':
      return annotation.text.trim().length > 0
  }
}

/** Documento con una anotación más, al frente de las demás. */
export function add(doc: Doc, annotation: Annotation): Doc {
  return { ...doc, annotations: [...doc.annotations, annotation] }
}

/** Documento sin la anotación indicada. Si no existe, devuelve uno equivalente. */
export function remove(doc: Doc, id: AnnotationId): Doc {
  return { ...doc, annotations: doc.annotations.filter((annotation) => annotation.id !== id) }
}

/**
 * Documento con una anotación reemplazada por otra versión de sí misma.
 *
 * El reemplazo es total y no una fusión: quien llama ya tiene la anotación
 * entera, y fusionar parcialmente sobre una unión de tipos obliga a
 * comprobaciones que no aportan nada.
 */
export function replace(doc: Doc, annotation: Annotation): Doc {
  return {
    ...doc,
    annotations: doc.annotations.map((current) =>
      current.id === annotation.id ? annotation : current,
    ),
  }
}

/**
 * Número que le toca a una marca de paso, empezando en uno (HU-16).
 *
 * Es su posición entre las demás marcas, en el orden en que se pusieron.
 * Devuelve `null` si la anotación no es una marca o ya no está en el documento.
 */
export function stepNumber(doc: Doc, id: AnnotationId): number | null {
  const position = doc.annotations
    .filter((annotation) => annotation.kind === 'step')
    .findIndex((annotation) => annotation.id === id)

  return position < 0 ? null : position + 1
}

/** Cuántas marcas de paso tiene el documento. */
export function stepCount(doc: Doc): number {
  return doc.annotations.filter((annotation) => annotation.kind === 'step').length
}

/**
 * Radio de la marca, derivado del cuerpo de la tipografía.
 *
 * Va atado al tamaño de letra para que el número quepa siempre: subir el cuerpo
 * y que el círculo no crezca dejaría el dígito fuera.
 */
export function stepRadius(style: Style): number {
  return Math.max(10, style.fontSize)
}

/**
 * Color de tinta que se lee sobre un fondo dado.
 *
 * La paleta de la barra lleva desde el blanco hueso hasta el navy casi negro, y
 * un número blanco sobre el blanco no se ve. La luminancia decide.
 */
export function readableInk(background: string): string {
  const hex = background.replace('#', '')
  if (hex.length !== 6) return '#F1FAEE'

  const channel = (at: number) => Number.parseInt(hex.slice(at, at + 2), 16)
  // Coeficientes de luminancia percibida: el ojo ve mucho más el verde.
  const luminance = (channel(0) * 299 + channel(2) * 587 + channel(4) * 114) / 1000

  return luminance > 140 ? '#0D1B2A' : '#F1FAEE'
}

/** `true` si la anotación tapa lo que hay debajo (HU-17). */
export function isMask(annotation: Annotation): annotation is Mask {
  return (
    annotation.kind === 'blur' ||
    annotation.kind === 'pixelate' ||
    annotation.kind === 'redact'
  )
}

/**
 * `true` si la ocultación garantiza que lo tapado no se puede recuperar.
 *
 * Solo la redacción sólida lo garantiza; ver [`Mask`].
 */
export function isIrreversible(annotation: Annotation): boolean {
  return annotation.kind === 'redact'
}

/** Busca una anotación por identificador. */
export function find(doc: Doc, id: AnnotationId | null): Annotation | null {
  if (id === null) return null
  return doc.annotations.find((annotation) => annotation.id === id) ?? null
}

/**
 * Lo que el usuario le hizo a una anotación arrastrándola en el lienzo.
 *
 * Konva expresa el resultado de arrastrar y redimensionar como una posición más
 * una escala sobre el nodo. Traducirlo aquí, en una función pura, evita que el
 * componente tenga que saber cómo se guarda cada tipo de anotación.
 */
export interface Transform {
  /** Desplazamiento horizontal en píxeles de la imagen. */
  dx: number
  /** Desplazamiento vertical en píxeles de la imagen. */
  dy: number
  /** Factor horizontal; 1 si no se redimensionó. */
  scaleX: number
  /** Factor vertical; 1 si no se redimensionó. */
  scaleY: number
  /**
   * Ancho que el nodo tenía antes del gesto, en píxeles de la imagen (HU-37).
   *
   * Solo lo trae el lienzo, y solo importa para el texto: una nota sin ancho
   * fijado mide lo que mide su línea, y ese número no está en el documento.
   * Cuando el gesto estira un lado, el ancho nuevo sale de aquí.
   */
  boxWidth?: number
}

/** Transformación neutra: ni mueve ni escala. */
export function noTransform(): Transform {
  return { dx: 0, dy: 0, scaleX: 1, scaleY: 1 }
}

/**
 * `true` si el gesto fue un tirador lateral: cambió el ancho y nada más.
 *
 * Es la firma exacta de los tiradores de los lados —la escala vertical se
 * queda en 1—; la de una esquina lleva las dos escalas movidas, aunque un
 * gesto torcido las entregue distintas. Se distingue por eso y no por «las
 * dos iguales», porque una esquina torcida seguiría siendo una esquina.
 */
function isSideStretch(scaleX: number, scaleY: number): boolean {
  const EPSILON = 1e-6
  return Math.abs(scaleY - 1) < EPSILON && Math.abs(scaleX - 1) > EPSILON
}

/**
 * Devuelve la anotación tras aplicarle un desplazamiento y un escalado.
 *
 * El escalado se toma respecto al ancla de cada forma —la esquina superior
 * izquierda de una caja, el primer extremo de un segmento—, que es el punto que
 * Konva deja quieto al redimensionar.
 *
 * El texto tiene dos gestos (HU-37): una esquina escala el cuerpo de letra —y
 * el ancho de la caja, si lo tiene—, y un lado cambia solo el ancho, dejando
 * la letra como estaba. Es lo que distingue una caja de texto de una etiqueta.
 */
export function applyTransform(annotation: Annotation, transform: Transform): Annotation {
  const { dx, dy, scaleX, scaleY } = transform

  if (annotation.kind === 'text' && isSideStretch(scaleX, scaleY)) {
    // Un lado: el ancho nuevo sale del que tenía la caja —el fijado, o lo que
    // medía la línea, que trae el lienzo— por el factor horizontal.
    const base = annotation.width ?? transform.boxWidth
    if (base === undefined) {
      return { ...annotation, at: { x: annotation.at.x + dx, y: annotation.at.y + dy } }
    }
    return {
      ...annotation,
      at: { x: annotation.at.x + dx, y: annotation.at.y + dy },
      width: Math.max(MIN_TEXT_WIDTH, Math.round(base * scaleX)),
    }
  }

  switch (annotation.kind) {
    case 'arrow':
    case 'line': {
      const { from, to } = annotation
      return {
        ...annotation,
        from: { x: from.x + dx, y: from.y + dy },
        to: {
          x: from.x + dx + (to.x - from.x) * scaleX,
          y: from.y + dy + (to.y - from.y) * scaleY,
        },
      }
    }
    case 'rect':
    case 'ellipse':
    case 'highlight':
    case 'blur':
    case 'pixelate':
    case 'redact': {
      const { box } = annotation
      return {
        ...annotation,
        box: {
          x: box.x + dx,
          y: box.y + dy,
          width: box.width * scaleX,
          height: box.height * scaleY,
        },
      }
    }
    case 'magnify': {
      // La lupa entera: la zona y su copia van juntas. Es lo que quieren el
      // recorte, el margen y el cambio de tamaño de la imagen. Lo que el
      // usuario hace con el ratón solo toca la copia: ver [`applyNodeTransform`].
      const move = (box: Box): Box => ({
        x: box.x + dx,
        y: box.y + dy,
        width: box.width * scaleX,
        height: box.height * scaleY,
      })
      return { ...annotation, box: move(annotation.box), inset: move(annotation.inset) }
    }
    case 'step':
    case 'stamp':
    case 'text': {
      // Su tamaño es uno solo —el cuerpo de letra—, así que la escala se
      // resuelve con un factor único y no con dos.
      //
      // Se toma el mayor de los dos y no el promedio: al arrastrar una esquina
      // en diagonal los dos vienen casi iguales, pero si el gesto sale torcido
      // el promedio encoge lo que el usuario estaba agrandando, y eso se siente
      // como que el tirador se resiste.
      const factor = Math.max(scaleX, scaleY)

      const scaled = {
        ...annotation,
        at: { x: annotation.at.x + dx, y: annotation.at.y + dy },
        style: { ...annotation.style, fontSize: scaledFont(annotation.style.fontSize, factor) },
      }

      // Una caja con ancho fijado crece entera: la letra y la caja a la vez,
      // para que el texto siga partiéndose en las mismas líneas.
      if (scaled.kind === 'text' && scaled.width !== undefined) {
        return { ...scaled, width: Math.max(MIN_TEXT_WIDTH, Math.round(scaled.width * factor)) }
      }
      return scaled
    }
  }
}

/**
 * Aplica lo que el usuario le hizo al **nodo** de una anotación.
 *
 * Para casi todas es lo mismo que [`applyTransform`]. La lupa es la excepción
 * y depende de por dónde se cogió (HU-38):
 *
 * - por la **copia**, se mueve solo la copia: es como se la lleva uno al lado
 *   que quiera cuando la zona está al filo de la imagen;
 * - por la **zona de origen**, se mueve la lupa entera, zona y copia.
 *
 * Estirarla cambia siempre solo el tamaño de la copia, que es ampliar más.
 */
export function applyNodeTransform(
  annotation: Annotation,
  transform: Transform,
  grip: MagnifierGrip = 'copy',
): Annotation {
  if (annotation.kind !== 'magnify') return applyTransform(annotation, transform)

  const { dx, dy, scaleX, scaleY } = transform
  const { box, inset } = annotation
  return {
    ...annotation,
    box: grip === 'whole' ? { ...box, x: box.x + dx, y: box.y + dy } : box,
    inset: {
      x: inset.x + dx,
      y: inset.y + dy,
      width: inset.width * scaleX,
      height: inset.height * scaleY,
    },
  }
}

/**
 * Cambia la zona que la lupa amplía, y la copia la sigue (HU-38).
 *
 * La zona se estira por donde sea: solo a lo ancho, solo a lo alto o por una
 * esquina. Lo que no puede pasar es que la copia conserve su forma mientras la
 * zona cambia la suya, porque lo ampliado se pinta estirado dentro de la copia
 * y saldría deformado. Así que la copia se recalcula desde la zona nueva con el
 * mismo aumento, anclada por su esquina superior izquierda.
 *
 * Así el trabajo queda repartido sin ambigüedad entre los dos recuadros: la
 * zona decide **qué** se amplía y la copia **cuánto**. Antes la zona solo se
 * dejaba escalar con la proporción atada, justo para no deformar nada, y se
 * reportó como defecto: «solo aumenta todo el cuadro sin poder aumentar solo el
 * ancho o el alto».
 *
 * El aumento se lee como la media geométrica de los dos ejes. Cuando los dos
 * coinciden —lo normal, porque la copia solo se estira con la proporción
 * atada— es exactamente ese número; si una edición vieja los dejó dispares,
 * conserva el área ampliada en vez de elegir un eje al azar.
 */
export function resizeMagnifierSource(magnifier: Magnifier, box: Box): Magnifier {
  const previous = magnifier.box
  // Un lado de cero dejaría a `drawImage` sin nada que recortar y al siguiente
  // aumento sin divisor.
  const source = {
    x: box.x,
    y: box.y,
    width: Math.max(1, box.width),
    height: Math.max(1, box.height),
  }

  const factor =
    previous.width > 0 && previous.height > 0
      ? Math.sqrt(
          (magnifier.inset.width / previous.width) * (magnifier.inset.height / previous.height),
        )
      : MAGNIFY_FACTOR

  return {
    ...magnifier,
    box: source,
    inset: {
      x: magnifier.inset.x,
      y: magnifier.inset.y,
      width: source.width * factor,
      height: source.height * factor,
    },
  }
}

// --- Ampliar la vista (HU-36) ---

/** Hasta cuánto se puede ampliar la vista respecto al ajuste a la ventana. */
export const MAX_VIEW_ZOOM = 8

/** Cuánto cambia la vista por cada paso de la rueda o de los botones. */
const VIEW_ZOOM_STEP = 1.25

/**
 * Vista un paso más cerca o más lejos, dentro de lo que tiene sentido.
 *
 * El mínimo es 1 —la imagen ajustada a la ventana—, porque más pequeña que
 * eso no se edita mejor nada; el máximo evita que un gesto largo la dispare a
 * un tamaño en el que un píxel ocupa la pantalla. Se redondea a milésimas para
 * que subir y bajar vuelvan exactamente al mismo sitio.
 */
export function stepViewZoom(current: number, direction: 'in' | 'out'): number {
  const next = direction === 'in' ? current * VIEW_ZOOM_STEP : current / VIEW_ZOOM_STEP
  return clampViewZoom(next)
}

/** Deja una ampliación dentro de [1, `MAX_VIEW_ZOOM`], redondeada a milésimas. */
export function clampViewZoom(zoom: number): number {
  const bounded = Math.min(MAX_VIEW_ZOOM, Math.max(1, zoom))
  return Math.round(bounded * 1000) / 1000
}

/**
 * Cuerpo de letra tras escalarlo, dentro de lo que se puede leer y manejar.
 *
 * El mínimo evita que un tirón hacia dentro deje una letra de un píxel que
 * después no se puede volver a agarrar; el máximo, que un arrastre largo la
 * dispare a un tamaño en el que ya no cabe nada.
 */
function scaledFont(current: number, factor: number): number {
  return Math.round(Math.min(MAX_FONT_SIZE, Math.max(MIN_FONT_SIZE, current * factor)))
}

/** Cuerpo de letra más pequeño que se deja poner. */
export const MIN_FONT_SIZE = 8

/** Cuerpo de letra más grande que se deja poner. */
export const MAX_FONT_SIZE = 400

/**
 * Posición y escala de un nodo del lienzo, sin depender de Konva.
 *
 * Es lo único que hace falta saber de un nodo para deducir qué le pasó, y
 * declararlo como datos sueltos permite probar la traducción sin lienzo.
 */
export interface NodePlacement {
  x: number
  y: number
  scaleX: number
  scaleY: number
  /** Ancho del nodo antes de escalarlo; solo lo trae el texto (HU-37). */
  width?: number
}

/**
 * Punto que el lienzo usa como origen del nodo de una anotación.
 *
 * No es el mismo para todas: Konva ancla un rectángulo por su esquina, una
 * elipse por su centro y un segmento en el origen, porque sus puntos ya llevan
 * coordenadas absolutas.
 */
export function anchorOf(annotation: Annotation): Point {
  switch (annotation.kind) {
    case 'arrow':
    case 'line':
      return { x: 0, y: 0 }
    case 'rect':
    case 'highlight':
    case 'blur':
    case 'pixelate':
    case 'redact':
      return { x: annotation.box.x, y: annotation.box.y }
    case 'ellipse':
      return {
        x: annotation.box.x + annotation.box.width / 2,
        y: annotation.box.y + annotation.box.height / 2,
      }
    case 'step':
    case 'stamp':
    case 'text':
      return annotation.at
    case 'magnify':
      // El nodo de la lupa es la copia ampliada; la zona de origen no se agarra.
      return { x: annotation.inset.x, y: annotation.inset.y }
  }
}

/** Dónde está el nodo de una anotación cuando nadie lo ha tocado. */
export function restingPlacement(annotation: Annotation): NodePlacement {
  const anchor = anchorOf(annotation)
  return { x: anchor.x, y: anchor.y, scaleX: 1, scaleY: 1 }
}

/**
 * Deduce qué le hizo el usuario a una anotación mirando dónde acabó su nodo.
 *
 * Es la inversa de [`applyTransform`]: aplicar el resultado de esta función a la
 * anotación original la deja donde el usuario la soltó.
 */
export function transformFromNode(annotation: Annotation, node: NodePlacement): Transform {
  const { scaleX, scaleY } = node

  if (annotation.kind === 'ellipse') {
    // La elipse va anclada por el centro, así que al escalarla el centro se
    // separa del borde izquierdo, que es lo que guarda la caja.
    return {
      dx: node.x - (annotation.box.width * scaleX) / 2 - annotation.box.x,
      dy: node.y - (annotation.box.height * scaleY) / 2 - annotation.box.y,
      scaleX,
      scaleY,
    }
  }

  const anchor = anchorOf(annotation)
  return { dx: node.x - anchor.x, dy: node.y - anchor.y, scaleX, scaleY, boxWidth: node.width }
}

/**
 * Documento recortado a una región (HU-18).
 *
 * `box` va en coordenadas de **lo que se está viendo ahora**, que es lo que el
 * usuario acaba de arrastrar. El recorte guardado, en cambio, se compone con el
 * que ya hubiera para quedar siempre referido a la captura original.
 *
 * Las anotaciones se desplazan con la imagen: recortar mueve el origen de
 * coordenadas, y una flecha que señalaba algo tiene que seguir señalándolo.
 *
 * Nada se descarta por quedar fuera. El lienzo recorta lo que no cabe, y si el
 * usuario deshace el recorte quiere encontrarse su trabajo donde lo dejó, no un
 * documento al que le faltan cosas.
 */
export function cropDoc(doc: Doc, box: Box): Doc {
  const origin = doc.crop ?? { x: 0, y: 0, width: 0, height: 0 }

  const moved = doc.annotations.map((annotation) =>
    applyTransform(annotation, { dx: -box.x, dy: -box.y, scaleX: 1, scaleY: 1 }),
  )

  return {
    ...doc,
    annotations: moved,
    crop: {
      x: origin.x + box.x,
      y: origin.y + box.y,
      width: box.width,
      height: box.height,
    },
  }
}

/**
 * Tamaño de lo que se ve.
 *
 * Parte del recorte —o de la captura entera— y le aplica lo que HU-18 permite
 * hacerle a la imagen: girarla, cambiarle el tamaño y ampliarle el lienzo. El
 * orden importa: girar y escalar afectan a la captura, y el margen se suma
 * después porque rodea al resultado.
 */
export function visibleSize(doc: Doc, full: { width: number; height: number }) {
  const source = doc.crop === null ? full : { width: doc.crop.width, height: doc.crop.height }
  // Un cuarto y tres cuartos de vuelta intercambian los lados; media vuelta no.
  const turned =
    doc.turns % 2 === 0
      ? source
      : { width: source.height, height: source.width }

  return {
    width: Math.round(turned.width * doc.zoom) + doc.margin * 2,
    height: Math.round(turned.height * doc.zoom) + doc.margin * 2,
  }
}

/** Región de la captura original que hay que pintar de fondo. */
export function sourceRegion(doc: Doc, full: { width: number; height: number }): Box {
  return doc.crop ?? { x: 0, y: 0, width: full.width, height: full.height }
}

/**
 * Pila de deshacer y rehacer (HU-15).
 *
 * Guarda documentos enteros en lugar de operaciones inversas. Un documento son
 * unas pocas decenas de objetos pequeños —la imagen nunca entra aquí—, así que
 * el coste es despreciable y a cambio deshacer es exacto por construcción: no
 * hay operación inversa que se pueda implementar mal.
 */
export interface History {
  past: Doc[]
  present: Doc
  future: Doc[]
}

/** Historial recién abierto, con el documento indicado como único estado. */
export function startHistory(present: Doc = emptyDoc()): History {
  return { past: [], present, future: [] }
}

/**
 * Registra un estado nuevo.
 *
 * Rehacer se descarta a propósito: tras editar sobre un estado al que se había
 * vuelto, el futuro que había pertenece a una rama que el usuario abandonó.
 */
export function commit(history: History, present: Doc): History {
  return { past: [...history.past, history.present], present, future: [] }
}

/** `true` si queda algo que deshacer. */
export function canUndo(history: History): boolean {
  return history.past.length > 0
}

/** `true` si queda algo que rehacer. */
export function canRedo(history: History): boolean {
  return history.future.length > 0
}

/** Vuelve al estado anterior. Sin nada que deshacer, devuelve el mismo historial. */
export function undo(history: History): History {
  const previous = history.past.at(-1)
  if (previous === undefined) return history

  return {
    past: history.past.slice(0, -1),
    present: previous,
    future: [history.present, ...history.future],
  }
}

/** Rehace el último deshacer. Sin nada que rehacer, devuelve el mismo historial. */
export function redo(history: History): History {
  const [next, ...rest] = history.future
  if (next === undefined) return history

  return { past: [...history.past, history.present], present: next, future: rest }
}
