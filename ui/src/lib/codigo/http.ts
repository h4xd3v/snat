/**
 * Vista HTTP: petición y respuesta en una sola imagen (HU-39).
 *
 * Un panel unificado al estilo de Burp Suite Repeater: una sola ventana con
 * una barra de título compartida, dos mitades separadas por un divisor
 * vertical y etiquetas «Request» / «Response» en cada una. Los dos lados
 * comparten marco, borde y sombra; solo el contenido (números + código) se
 * dibuja por separado con [`pintaLineas`].
 */

import { avanceDe, camino, parteTitulo, pintaLineas } from './dibuja'
import {
  ANCHO_MAXIMO,
  CUERPO,
  MARCOS,
  MARGEN,
  TIPOGRAFIA,
  distribuye,
  entre,
  enTabla,
  envuelveLineas,
  type Distribucion,
  type Fragmento,
  type IdDeMarco,
} from './fragmento'
import { LENGUAJES, type IdDeLenguaje } from './lenguajes'
import { resalta, type Linea } from './resaltado'
import { BOTONES_MAC, TEMAS, type IdDeTema } from './temas'

/** Lo que hace falta para producir la imagen de una petición con su respuesta. */
export interface VistaHttp {
  /** La petición, tal como se envió. */
  peticion: string
  /** La respuesta, tal como llegó. */
  respuesta: string
  /** Lenguaje con el que se resaltan los dos paneles. */
  lenguaje: IdDeLenguaje
  tema: IdDeTema
  marco: IdDeMarco
  /** Título de la barra compartida; vacío la deja sin texto. */
  titulo: string
  numeros: boolean
  cuerpo: number
  /** Relleno alrededor del panel unificado, en píxeles. */
  margen: number
  sombra: boolean
  /** Ancho máximo de la imagen en píxeles; `0` la deja crecer. */
  ancho_maximo: number
}

/**
 * Una vista recién empezada.
 *
 * Sin margen ni sombra y con barra en vez de ventana de macOS: es una imagen
 * para incrustar en un informe, no para lucirla.
 */
export function vistaHttpNueva(): VistaHttp {
  return {
    peticion: '',
    respuesta: '',
    lenguaje: 'http',
    tema: 'noche',
    marco: 'barra',
    titulo: '',
    numeros: true,
    cuerpo: 16,
    margen: 0,
    sombra: false,
    ancho_maximo: 1200,
  }
}

/**
 * Lee una vista HTTP, arreglando lo que no cuadre.
 *
 * Igual de tolerante que `leeFragmento`: un valor desconocido o fuera de rango
 * cae al de por defecto. Devuelve `null` solo si el texto no es ni un objeto.
 */
export function leeVistaHttp(json: string): VistaHttp | null {
  let crudo: unknown
  try {
    crudo = JSON.parse(json)
  } catch {
    return null
  }
  if (crudo === null || typeof crudo !== 'object') return null

  const campos = crudo as Partial<Record<keyof VistaHttp, unknown>>
  const base = vistaHttpNueva()

  return {
    peticion: typeof campos.peticion === 'string' ? campos.peticion : '',
    respuesta: typeof campos.respuesta === 'string' ? campos.respuesta : '',
    lenguaje: enTabla(campos.lenguaje, LENGUAJES) ?? base.lenguaje,
    tema: enTabla(campos.tema, TEMAS) ?? base.tema,
    marco: MARCOS.some((marco) => marco.id === campos.marco)
      ? (campos.marco as IdDeMarco)
      : base.marco,
    titulo: typeof campos.titulo === 'string' ? campos.titulo : '',
    numeros: typeof campos.numeros === 'boolean' ? campos.numeros : base.numeros,
    cuerpo: entre(campos.cuerpo, CUERPO.min, CUERPO.max, base.cuerpo),
    margen: entre(campos.margen, MARGEN.min, MARGEN.max, base.margen),
    sombra: typeof campos.sombra === 'boolean' ? campos.sombra : base.sombra,
    ancho_maximo: entre(campos.ancho_maximo, 0, ANCHO_MAXIMO.max, base.ancho_maximo),
  }
}

/** Dónde quedó cada panel dentro de la imagen. */
export interface DistribucionHttp {
  ancho: number
  alto: number
  /** Ancho del divisor vertical entre las dos mitades. */
  separacion: number
  /** Esquina superior izquierda del área de código de cada mitad y su geometría. */
  peticion: { x: number; y: number; reparto: Distribucion }
  respuesta: { x: number; y: number; reparto: Distribucion }
}

/** Un panel ya analizado: el fragmento que lo describe y sus líneas. */
interface Panel {
  fragmento: Fragmento
  lineas: Linea[]
  numerosOriginales: number[] | undefined
}

/**
 * Compone la vista en el lienzo y devuelve su geometría.
 *
 * Dibuja un solo panel con barra, etiquetas y divisor vertical, al estilo
 * de Burp Suite Repeater. Deja el lienzo del tamaño exacto de la imagen.
 */
export function componeHttpEn(lienzo: HTMLCanvasElement, vista: VistaHttp, escala = 1): DistribucionHttp {
  const contexto = lienzo.getContext('2d')
  if (contexto === null) throw new Error('el lienzo no dio contexto 2D')

  const { cuerpo, margen } = vista
  const avance = avanceDe(contexto, cuerpo)
  const relleno = Math.round(cuerpo * 1.25)
  const divisor = 1

  // --- Cada mitad se analiza sin marco ni margen: la envolvente la dibuja
  // esta función, no `pinta`.
  const paneles: Panel[] = [vista.peticion, vista.respuesta].map((texto) => ({
    fragmento: {
      codigo: texto,
      lenguaje: vista.lenguaje,
      tema: vista.tema,
      marco: 'ninguno' as IdDeMarco,
      titulo: '',
      numeros: vista.numeros,
      cuerpo,
      margen: 0,
      sombra: false,
      ancho_maximo: 0,
    },
    lineas: resalta(texto, vista.lenguaje),
    numerosOriginales: undefined,
  }))

  if (vista.ancho_maximo > 0) {
    const digitos = String(Math.max(1, ...paneles.map((p) => p.lineas.length))).length
    const canal = vista.numeros ? Math.round(avance * (digitos + 2)) : 0
    const anchoEfectivo = Math.max(vista.ancho_maximo, 450 * 2 + divisor + margen * 2)
    const mitadLimite = Math.floor((anchoEfectivo - margen * 2 - divisor) / 2)
    const maxColumnas = Math.max(10, Math.floor((mitadLimite - canal - relleno * 2) / avance))

    for (const panel of paneles) {
      const envueltas = envuelveLineas(panel.lineas, maxColumnas)
      panel.lineas = envueltas.lineas
      panel.numerosOriginales = envueltas.numerosOriginales
    }
  }

  // Limitar la cantidad de líneas por panel para evitar imágenes torre.
  // La última línea avisa de cuántas se quedaron fuera; va sin número (`0`).
  const MAX_LINEAS = 40
  for (const panel of paneles) {
    if (panel.lineas.length > MAX_LINEAS) {
      const omitidas = panel.lineas.length - MAX_LINEAS + 1
      // Sin envoltura no hay numeración propia: se fabrica para que el aviso
      // no salga numerado como si fuera una línea más del original.
      const numeros = panel.numerosOriginales ?? panel.lineas.map((_, i) => i + 1)
      panel.lineas = panel.lineas.slice(0, MAX_LINEAS - 1)
      panel.lineas.push([{ texto: `… (${omitidas} líneas más)`, clase: 'comentario' }])
      panel.numerosOriginales = numeros.slice(0, MAX_LINEAS - 1)
      panel.numerosOriginales.push(0)
    }
  }

  const repartos = paneles.map((panel) =>
    distribuye(panel.fragmento, avance, panel.lineas, panel.numerosOriginales),
  )

  // Las dos mitades al mismo ancho y alto.
  let mitadAncho = Math.max(...repartos.map((r) => r.ancho))

  mitadAncho = Math.max(mitadAncho, 450)

  // Ensanchar si el título no cabe en una línea con el ancho actual.
  if (vista.titulo !== '' && vista.marco !== 'ninguno' && vista.ancho_maximo === 0) {
    const botones = vista.marco === 'mac' ? Math.round(cuerpo * 3.4) : relleno
    const anchoPorCaracter = avance * 0.85
    const totalCaracteres = vista.titulo.length + 3
    const minPanelAncho = Math.ceil(totalCaracteres * anchoPorCaracter) + botones * 2
    const minMitad = Math.ceil((minPanelAncho - divisor) / 2)
    mitadAncho = Math.max(mitadAncho, minMitad)
  }

  if (vista.ancho_maximo > 0) {
    const limite = Math.floor((vista.ancho_maximo - margen * 2 - divisor) / 2)
    mitadAncho = Math.min(mitadAncho, limite)
  }
  const mitadAlto = Math.max(...repartos.map((r) => r.alto))

  const panelAncho = mitadAncho * 2 + divisor
  const radio = vista.marco === 'ninguno'
    ? Math.round(cuerpo * 0.3)
    : Math.round(cuerpo * 0.55)

  // --- Barra de título compartida.
  const barraDeUnaLinea = Math.round(cuerpo * 2.1)
  let barra: number
  if (vista.marco === 'ninguno') {
    barra = 0
  } else if (vista.titulo === '') {
    barra = barraDeUnaLinea
  } else {
    const botones = vista.marco === 'mac' ? Math.round(cuerpo * 3.4) : relleno
    const anchoParaTitulo = Math.max(1, panelAncho - botones * 2)
    const anchoPorCaracter = avance * 0.62
    const totalCaracteres = vista.titulo.length + 3
    const lineasDeTitulo = Math.max(
      1,
      Math.ceil((totalCaracteres * anchoPorCaracter) / anchoParaTitulo),
    )
    const altoPorLinea = Math.round(cuerpo * 1.3)
    barra = Math.round(cuerpo * 0.8) + lineasDeTitulo * altoPorLinea
  }

  // Fila de etiquetas «Request» / «Response».
  const etiquetaAlto = Math.round(cuerpo * 1.6)

  const panelAlto = barra + etiquetaAlto + mitadAlto
  const ancho = margen * 2 + panelAncho
  const alto = margen * 2 + panelAlto

  lienzo.width = ancho * escala
  lienzo.height = alto * escala
  if (escala !== 1) contexto.scale(escala, escala)
  contexto.font = `${cuerpo}px ${TIPOGRAFIA}`

  const tema = TEMAS[vista.tema]

  // --- El papel.
  camino(contexto, 0, 0, ancho, alto, radio)
  contexto.fillStyle = tema.papel
  contexto.fill()

  // --- El panel con sombra.
  contexto.save()
  if (vista.sombra && margen >= 8) {
    contexto.shadowColor = 'rgba(0, 0, 0, 0.35)'
    contexto.shadowBlur = Math.round(margen * 0.6)
    contexto.shadowOffsetY = Math.round(margen * 0.25)
  }
  camino(contexto, margen, margen, panelAncho, panelAlto, radio)
  contexto.fillStyle = tema.panel
  contexto.fill()
  contexto.restore()

  // --- La barra de título.
  if (barra > 0) {
    contexto.save()
    camino(contexto, margen, margen, panelAncho, panelAlto, radio)
    contexto.clip()
    contexto.fillStyle = tema.barra
    contexto.fillRect(margen, margen, panelAncho, barra)
    contexto.restore()

    if (tema.filo !== null) {
      contexto.fillStyle = tema.filo
      contexto.fillRect(margen, margen + barra - 1, panelAncho, 1)
    }

    if (vista.marco === 'mac') {
      const radioDelBoton = Math.max(3, Math.round(cuerpo * 0.37))
      const paso = Math.round(radioDelBoton * 3.2)
      const centro = margen + Math.round(barra / 2)
      let x = margen + relleno + radioDelBoton
      for (const color of BOTONES_MAC) {
        contexto.beginPath()
        contexto.arc(x, centro, radioDelBoton, 0, Math.PI * 2)
        contexto.fillStyle = color
        contexto.fill()
        x += paso
      }
    }

    if (vista.titulo !== '') {
      contexto.save()
      contexto.textAlign = 'center'
      contexto.textBaseline = 'middle'
      contexto.font = `${Math.round(cuerpo * 0.85)}px ${TIPOGRAFIA}`
      contexto.fillStyle = tema.tenue

      const botones = vista.marco === 'mac' ? Math.round(cuerpo * 3.4) : relleno
      const anchoDisponible = panelAncho - botones * 2
      const partes = parteTitulo(contexto, vista.titulo, anchoDisponible)
      const altoPorLinea = Math.round(cuerpo * 1.3)
      const altoTotal = partes.length * altoPorLinea
      const y0 = margen + Math.round((barra - altoTotal) / 2) + Math.round(altoPorLinea / 2)

      for (let i = 0; i < partes.length; i++) {
        contexto.fillText(partes[i]!, margen + panelAncho / 2, y0 + i * altoPorLinea)
      }

      contexto.restore()
    }
  }

  // --- Las etiquetas «Request» / «Response», centradas en cada mitad.
  const etiquetaY = margen + barra
  contexto.save()
  contexto.font = `bold ${Math.round(cuerpo * 0.75)}px ${TIPOGRAFIA}`
  contexto.textBaseline = 'middle'
  contexto.textAlign = 'center'
  contexto.fillStyle = tema.tenue
  contexto.fillText('Request', margen + mitadAncho / 2, etiquetaY + etiquetaAlto / 2)
  contexto.fillText(
    'Response',
    margen + mitadAncho + divisor + mitadAncho / 2,
    etiquetaY + etiquetaAlto / 2,
  )
  contexto.restore()

  // Línea bajo las etiquetas.
  contexto.fillStyle = tema.borde
  contexto.fillRect(margen, etiquetaY + etiquetaAlto - 1, panelAncho, 1)

  // --- Divisor vertical entre las dos mitades.
  contexto.fillStyle = tema.borde
  contexto.fillRect(margen + mitadAncho, etiquetaY, divisor, panelAlto - barra)

  // --- Borde exterior.
  contexto.save()
  camino(
    contexto,
    margen + 0.5,
    margen + 0.5,
    panelAncho - 1,
    panelAlto - 1,
    Math.max(0, radio - 0.5),
  )
  contexto.strokeStyle = tema.borde
  contexto.lineWidth = 1
  contexto.stroke()
  contexto.restore()

  // --- El código de cada mitad, con `pintaLineas`.
  const iguales = repartos.map((r) => ({
    ...r,
    ancho: mitadAncho,
    alto: mitadAlto,
    panel: { ...r.panel, ancho: mitadAncho, alto: mitadAlto },
  }))

  const codigoY = margen + barra + etiquetaAlto

  contexto.save()
  contexto.translate(margen, codigoY)
  pintaLineas(contexto, paneles[0]!.fragmento, paneles[0]!.lineas, iguales[0]!)
  contexto.restore()

  contexto.save()
  contexto.translate(margen + mitadAncho + divisor, codigoY)
  pintaLineas(contexto, paneles[1]!.fragmento, paneles[1]!.lineas, iguales[1]!)
  contexto.restore()

  return {
    ancho,
    alto,
    separacion: divisor,
    peticion: { x: margen, y: codigoY, reparto: iguales[0]! },
    respuesta: { x: margen + mitadAncho + divisor, y: codigoY, reparto: iguales[1]! },
  }
}
