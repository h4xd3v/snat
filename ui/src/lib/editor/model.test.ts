import { describe, expect, it } from 'vitest'

import {
  add,
  applyTransform,
  applyNodeTransform,
  hasMagnifierFrame,
  placeInset,
  resizeMagnifierSource,
  isPristine,
  contains,
  type Magnifier,
  baseOf,
  boxFrom,
  canRedo,
  canUndo,
  commit,
  createAnnotation,
  createStamp,
  extendDoc,
  cropDoc,
  defaultEffects,
  frameMargin,
  shadowOffset,
  tornEdge,
  defaultStyle,
  emptyDoc,
  MAX_FONT_SIZE,
  MIN_FONT_SIZE,
  find,
  isIrreversible,
  isMask,
  isSubstantial,
  nextId,
  noTransform,
  redo,
  remove,
  restingPlacement,
  replace,
  readableInk,
  replaceSketch,
  resizeDoc,
  rotateDoc,
  sketchAnnotations,
  sourceRegion,
  startHistory,
  stepCount,
  stepNumber,
  stampRadius,
  stepRadius,
  transformFromNode,
  visibleSize,
  ZOOM_RANGE,
  undo,
  clampViewZoom,
  stepViewZoom,
  MAX_VIEW_ZOOM,
  MIN_TEXT_WIDTH,
  type Annotation,
  type Doc,
} from './model'

const style = defaultStyle()

/** Documento con una flecha de (0,0) a (100,100), identificador «1». */
function withArrow(): Doc {
  return add(emptyDoc(), createAnnotation('arrow', style, { x: 0, y: 0 }, { x: 100, y: 100 }, '1'))
}

describe('boxFrom', () => {
  it('normaliza un arrastre hacia abajo y a la derecha', () => {
    expect(boxFrom({ x: 10, y: 20 }, { x: 40, y: 60 })).toEqual({
      x: 10,
      y: 20,
      width: 30,
      height: 40,
    })
  })

  it('normaliza un arrastre hacia arriba y a la izquierda', () => {
    // Es el caso que produce anchuras negativas si no se normaliza.
    expect(boxFrom({ x: 40, y: 60 }, { x: 10, y: 20 })).toEqual({
      x: 10,
      y: 20,
      width: 30,
      height: 40,
    })
  })

  it('nunca devuelve dimensiones negativas', () => {
    const box = boxFrom({ x: 0, y: 0 }, { x: -50, y: -80 })
    expect(box.width).toBeGreaterThanOrEqual(0)
    expect(box.height).toBeGreaterThanOrEqual(0)
  })
})

describe('nextId', () => {
  it('empieza en 1 sobre un documento vacío', () => {
    expect(nextId(emptyDoc())).toBe('1')
  })

  it('continúa por encima del identificador más alto', () => {
    expect(nextId(withArrow())).toBe('2')
  })

  it('no reutiliza el hueco que deja una anotación borrada', () => {
    // Reutilizar un identificador libre haría que deshacer resucitara la
    // anotación equivocada.
    const two = add(withArrow(), createAnnotation('rect', style, { x: 0, y: 0 }, { x: 9, y: 9 }, '2'))
    expect(nextId(remove(two, '1'))).toBe('3')
  })
})

describe('createAnnotation', () => {
  it('guarda los dos extremos de una flecha', () => {
    const arrow = createAnnotation('arrow', style, { x: 1, y: 2 }, { x: 3, y: 4 }, '1')
    expect(arrow).toMatchObject({ kind: 'arrow', from: { x: 1, y: 2 }, to: { x: 3, y: 4 } })
  })

  it('normaliza la caja de un rectángulo dibujado al revés', () => {
    const rect = createAnnotation('rect', style, { x: 30, y: 30 }, { x: 10, y: 10 }, '1')
    expect(rect).toMatchObject({ box: { x: 10, y: 10, width: 20, height: 20 } })
  })

  it('crea el texto vacío y anclado donde se hizo clic', () => {
    const note = createAnnotation('text', style, { x: 7, y: 8 }, { x: 90, y: 90 }, '1')
    expect(note).toMatchObject({ kind: 'text', at: { x: 7, y: 8 }, text: '' })
  })
})

describe('isSubstantial', () => {
  it('descarta una flecha de un solo clic', () => {
    const dot = createAnnotation('arrow', style, { x: 5, y: 5 }, { x: 5, y: 5 }, '1')
    expect(isSubstantial(dot)).toBe(false)
  })

  it('conserva una flecha con recorrido', () => {
    const arrow = createAnnotation('arrow', style, { x: 0, y: 0 }, { x: 50, y: 50 }, '1')
    expect(isSubstantial(arrow)).toBe(true)
  })

  it('descarta un rectángulo sin superficie', () => {
    const sliver = createAnnotation('rect', style, { x: 0, y: 0 }, { x: 40, y: 1 }, '1')
    expect(isSubstantial(sliver)).toBe(false)
  })

  it('descarta un texto en blanco', () => {
    const blank: Annotation = { id: '1', kind: 'text', style, at: { x: 0, y: 0 }, text: '   ' }
    expect(isSubstantial(blank)).toBe(false)
  })

  it('conserva un texto escrito aunque no ocupe nada', () => {
    const note: Annotation = { id: '1', kind: 'text', style, at: { x: 0, y: 0 }, text: 'Aquí' }
    expect(isSubstantial(note)).toBe(true)
  })
})

describe('operaciones sobre el documento', () => {
  it('add no muta el documento original', () => {
    const before = emptyDoc()
    add(before, createAnnotation('line', style, { x: 0, y: 0 }, { x: 9, y: 9 }, '1'))
    expect(before.annotations).toHaveLength(0)
  })

  it('add coloca la anotación nueva al frente', () => {
    const two = add(withArrow(), createAnnotation('rect', style, { x: 0, y: 0 }, { x: 9, y: 9 }, '2'))
    expect(two.annotations.at(-1)?.id).toBe('2')
  })

  it('remove quita solo la anotación pedida', () => {
    expect(remove(withArrow(), '1').annotations).toHaveLength(0)
  })

  it('remove ignora un identificador desconocido', () => {
    expect(remove(withArrow(), 'inexistente').annotations).toHaveLength(1)
  })

  it('replace sustituye conservando la posición', () => {
    const doc = add(withArrow(), createAnnotation('rect', style, { x: 0, y: 0 }, { x: 9, y: 9 }, '2'))
    const moved: Annotation = { id: '1', kind: 'line', style, from: { x: 5, y: 5 }, to: { x: 6, y: 6 } }

    const after = replace(doc, moved)

    expect(after.annotations[0]).toEqual(moved)
    expect(after.annotations[1]?.id).toBe('2')
  })

  it('find devuelve null cuando no hay selección', () => {
    expect(find(withArrow(), null)).toBeNull()
  })

  it('find localiza por identificador', () => {
    expect(find(withArrow(), '1')?.kind).toBe('arrow')
  })
})

describe('historial', () => {
  const first = withArrow()
  const second = add(first, createAnnotation('rect', style, { x: 0, y: 0 }, { x: 9, y: 9 }, '2'))

  it('nace sin nada que deshacer ni rehacer', () => {
    const history = startHistory(emptyDoc())
    expect(canUndo(history)).toBe(false)
    expect(canRedo(history)).toBe(false)
  })

  it('deshacer vuelve al estado anterior', () => {
    const history = commit(startHistory(emptyDoc()), first)
    expect(undo(history).present.annotations).toHaveLength(0)
  })

  it('rehacer recupera lo deshecho', () => {
    const history = commit(startHistory(emptyDoc()), first)
    expect(redo(undo(history)).present).toEqual(first)
  })

  it('deshacer sobre un historial nuevo no rompe nada', () => {
    const history = startHistory(first)
    expect(undo(history)).toEqual(history)
  })

  it('rehacer sin futuro no rompe nada', () => {
    const history = commit(startHistory(emptyDoc()), first)
    expect(redo(history)).toEqual(history)
  })

  it('encadena varios deshacer', () => {
    let history = commit(commit(startHistory(emptyDoc()), first), second)
    history = undo(undo(history))
    expect(history.present.annotations).toHaveLength(0)
  })

  it('editar después de deshacer descarta la rama abandonada', () => {
    const history = undo(commit(startHistory(emptyDoc()), first))
    const other = add(emptyDoc(), createAnnotation('ellipse', style, { x: 0, y: 0 }, { x: 9, y: 9 }, '1'))

    const branched = commit(history, other)

    expect(canRedo(branched)).toBe(false)
  })

  it('deshacer no muta el historial que recibe', () => {
    const history = commit(startHistory(emptyDoc()), first)
    undo(history)
    expect(history.present).toEqual(first)
  })

  it('el historial no tiene tope: aguanta cien ediciones', () => {
    let history = startHistory(emptyDoc())
    for (let index = 1; index <= 100; index += 1) {
      const doc = add(history.present, createAnnotation('line', style, { x: 0, y: 0 }, { x: 9, y: 9 }, String(index)))
      history = commit(history, doc)
    }

    expect(history.present.annotations).toHaveLength(100)

    for (let index = 0; index < 100; index += 1) history = undo(history)
    expect(history.present.annotations).toHaveLength(0)
  })
})

describe('applyTransform', () => {
  const drag = { dx: 10, dy: -5, scaleX: 1, scaleY: 1 }

  it('la transformación neutra no cambia nada', () => {
    const arrow = createAnnotation('arrow', style, { x: 0, y: 0 }, { x: 10, y: 10 }, '1')
    expect(applyTransform(arrow, noTransform())).toEqual(arrow)
  })

  it('mueve los dos extremos de una flecha a la vez', () => {
    const arrow = createAnnotation('arrow', style, { x: 0, y: 0 }, { x: 10, y: 10 }, '1')
    expect(applyTransform(arrow, drag)).toMatchObject({
      from: { x: 10, y: -5 },
      to: { x: 20, y: 5 },
    })
  })

  it('mueve la caja de un rectángulo sin cambiar su tamaño', () => {
    const rect = createAnnotation('rect', style, { x: 0, y: 0 }, { x: 40, y: 20 }, '1')
    expect(applyTransform(rect, drag)).toMatchObject({
      box: { x: 10, y: -5, width: 40, height: 20 },
    })
  })

  it('escala un rectángulo desde su esquina superior izquierda', () => {
    const rect = createAnnotation('rect', style, { x: 10, y: 10 }, { x: 30, y: 20 }, '1')
    const scaled = applyTransform(rect, { dx: 0, dy: 0, scaleX: 2, scaleY: 3 })

    expect(scaled).toMatchObject({ box: { x: 10, y: 10, width: 40, height: 30 } })
  })

  it('escala un segmento respecto a su primer extremo', () => {
    const line = createAnnotation('line', style, { x: 100, y: 100 }, { x: 110, y: 100 }, '1')
    const scaled = applyTransform(line, { dx: 0, dy: 0, scaleX: 3, scaleY: 1 })

    expect(scaled).toMatchObject({ from: { x: 100, y: 100 }, to: { x: 130, y: 100 } })
  })

  it('mueve el texto', () => {
    const note: Annotation = { id: '1', kind: 'text', style, at: { x: 4, y: 4 }, text: 'Hola' }
    expect(applyTransform(note, drag)).toMatchObject({ at: { x: 14, y: -1 } })
  })

  // --- Cuerpo de letra al escalar ---
  //
  // Aquí había una prueba llamada «el texto no cambia de cuerpo aunque se
  // escale», que **afirmaba el defecto**: decía que estirar un texto no debía
  // hacer nada, apoyándose en que el cuerpo se elegía en la barra. Ese control
  // de la barra nunca llegó a existir, así que lo que la prueba protegía era un
  // texto imposible de agrandar por ningún camino.

  it('estirar un texto cambia su cuerpo de letra', () => {
    const note: Annotation = { id: '1', kind: 'text', style, at: { x: 0, y: 0 }, text: 'Hola' }
    const scaled = applyTransform(note, { dx: 0, dy: 0, scaleX: 2, scaleY: 2 })

    expect(scaled.style.fontSize).toBe(style.fontSize * 2)
  })

  it('encoger un texto también le baja el cuerpo', () => {
    const note: Annotation = { id: '1', kind: 'text', style, at: { x: 0, y: 0 }, text: 'Hola' }
    const scaled = applyTransform(note, { dx: 0, dy: 0, scaleX: 0.5, scaleY: 0.5 })

    expect(scaled.style.fontSize).toBe(style.fontSize / 2)
  })

  it('una marca de paso se escala igual que el texto', () => {
    const step: Annotation = { id: '1', kind: 'step', style, at: { x: 0, y: 0 } }
    const scaled = applyTransform(step, { dx: 0, dy: 0, scaleX: 3, scaleY: 3 })

    expect(scaled.style.fontSize).toBe(style.fontSize * 3)
  })

  it('un sello se escala igual que el texto', () => {
    const stamp: Annotation = { id: '1', kind: 'stamp', style, at: { x: 0, y: 0 }, glyph: 'tick' }
    const scaled = applyTransform(stamp, { dx: 0, dy: 0, scaleX: 2, scaleY: 2 })

    expect(scaled.style.fontSize).toBe(style.fontSize * 2)
  })

  it('con las dos escalas distintas manda la mayor', () => {
    // Los tiradores van con proporción atada, pero un gesto torcido puede
    // entregar dos factores distintos. Quedarse con el mayor evita que la letra
    // encoja mientras el usuario la está agrandando.
    const note: Annotation = { id: '1', kind: 'text', style, at: { x: 0, y: 0 }, text: 'Hola' }
    const scaled = applyTransform(note, { dx: 0, dy: 0, scaleX: 2, scaleY: 1.2 })

    expect(scaled.style.fontSize).toBe(style.fontSize * 2)
  })

  it('el cuerpo de letra se redondea a un entero', () => {
    // Un `fontSize` de 23,4 px se acabaría escribiendo en el archivo exportado;
    // los tamaños de letra son enteros en todo lo demás.
    const note: Annotation = { id: '1', kind: 'text', style, at: { x: 0, y: 0 }, text: 'Hola' }
    const scaled = applyTransform(note, { dx: 0, dy: 0, scaleX: 1.13, scaleY: 1.13 })

    expect(Number.isInteger(scaled.style.fontSize)).toBe(true)
  })

  it('encoger sin límite no deja una letra inagarrable', () => {
    const note: Annotation = { id: '1', kind: 'text', style, at: { x: 0, y: 0 }, text: 'Hola' }
    const scaled = applyTransform(note, { dx: 0, dy: 0, scaleX: 0.001, scaleY: 0.001 })

    expect(scaled.style.fontSize).toBe(MIN_FONT_SIZE)
  })

  it('agrandar sin límite tampoco se dispara', () => {
    const note: Annotation = { id: '1', kind: 'text', style, at: { x: 0, y: 0 }, text: 'Hola' }
    const scaled = applyTransform(note, { dx: 0, dy: 0, scaleX: 1000, scaleY: 1000 })

    expect(scaled.style.fontSize).toBe(MAX_FONT_SIZE)
  })

  it('mover un texto sin escalarlo no le toca el cuerpo', () => {
    const note: Annotation = { id: '1', kind: 'text', style, at: { x: 0, y: 0 }, text: 'Hola' }

    expect(applyTransform(note, drag).style.fontSize).toBe(style.fontSize)
  })

  it('no muta la anotación que recibe', () => {
    const rect = createAnnotation('rect', style, { x: 0, y: 0 }, { x: 40, y: 20 }, '1')
    applyTransform(rect, drag)

    expect(rect).toMatchObject({ box: { x: 0, y: 0 } })
  })

  it('conserva el identificador y el estilo', () => {
    const rect = createAnnotation('rect', style, { x: 0, y: 0 }, { x: 40, y: 20 }, '7')
    const moved = applyTransform(rect, drag)

    expect(moved.id).toBe('7')
    expect(moved.style).toEqual(style)
  })
})

describe('transformFromNode', () => {
  const shapes: Annotation[] = [
    createAnnotation('arrow', style, { x: 10, y: 10 }, { x: 90, y: 40 }, '1'),
    createAnnotation('line', style, { x: 0, y: 0 }, { x: 50, y: 50 }, '2'),
    createAnnotation('rect', style, { x: 20, y: 30 }, { x: 80, y: 70 }, '3'),
    createAnnotation('ellipse', style, { x: 20, y: 30 }, { x: 80, y: 70 }, '4'),
    { id: '5', kind: 'text', style, at: { x: 12, y: 34 }, text: 'Nota' },
  ]

  it.each(shapes)('un nodo en reposo no describe ningún cambio ($kind)', (annotation) => {
    const transform = transformFromNode(annotation, restingPlacement(annotation))
    expect(transform).toEqual(noTransform())
  })

  it.each(shapes)('ida y vuelta sin tocar nada deja la anotación igual ($kind)', (annotation) => {
    const transform = transformFromNode(annotation, restingPlacement(annotation))
    expect(applyTransform(annotation, transform)).toEqual(annotation)
  })

  it('un rectángulo arrastrado informa del desplazamiento', () => {
    const rect = createAnnotation('rect', style, { x: 20, y: 30 }, { x: 80, y: 70 }, '1')
    const transform = transformFromNode(rect, { x: 25, y: 38, scaleX: 1, scaleY: 1 })

    expect(transform).toEqual({ dx: 5, dy: 8, scaleX: 1, scaleY: 1 })
  })

  it('una elipse escalada mantiene su borde izquierdo donde Konva lo deja', () => {
    // Caja 20..80 de ancho 60; al duplicar, Konva deja el centro en 20 + 60 = 80.
    const ellipse = createAnnotation('ellipse', style, { x: 20, y: 30 }, { x: 80, y: 70 }, '1')
    const placement = { x: 20 + 60, y: 30 + 40, scaleX: 2, scaleY: 2 }

    const moved = applyTransform(ellipse, transformFromNode(ellipse, placement))

    expect(moved).toMatchObject({ box: { x: 20, y: 30, width: 120, height: 80 } })
  })

  it('un segmento arrastrado mueve sus dos extremos por igual', () => {
    const arrow = createAnnotation('arrow', style, { x: 10, y: 10 }, { x: 90, y: 40 }, '1')
    const moved = applyTransform(arrow, transformFromNode(arrow, { x: 7, y: -3, scaleX: 1, scaleY: 1 }))

    expect(moved).toMatchObject({ from: { x: 17, y: 7 }, to: { x: 97, y: 37 } })
  })
})

describe('ocultaciones (HU-17)', () => {
  const boxes = ['blur', 'pixelate', 'redact'] as const

  it.each(boxes)('%s se crea con la caja del arrastre', (kind) => {
    const mask = createAnnotation(kind, style, { x: 30, y: 30 }, { x: 10, y: 10 }, '1')
    expect(mask).toMatchObject({ kind, box: { x: 10, y: 10, width: 20, height: 20 } })
  })

  it.each(boxes)('%s cuenta como ocultación', (kind) => {
    expect(isMask(createAnnotation(kind, style, { x: 0, y: 0 }, { x: 9, y: 9 }, '1'))).toBe(true)
  })

  it('un rectángulo normal no es una ocultación', () => {
    const rect = createAnnotation('rect', style, { x: 0, y: 0 }, { x: 9, y: 9 }, '1')
    expect(isMask(rect)).toBe(false)
  })

  it('solo tapar garantiza que no se recupere lo de debajo', () => {
    // Es la distinción que la interfaz advierte; si esto cambia, el aviso miente.
    const of = (kind: 'blur' | 'pixelate' | 'redact') =>
      isIrreversible(createAnnotation(kind, style, { x: 0, y: 0 }, { x: 9, y: 9 }, '1'))

    expect(of('redact')).toBe(true)
    expect(of('blur')).toBe(false)
    expect(of('pixelate')).toBe(false)
  })

  it.each(boxes)('%s de un solo clic se descarta', (kind) => {
    const dot = createAnnotation(kind, style, { x: 5, y: 5 }, { x: 5, y: 5 }, '1')
    expect(isSubstantial(dot)).toBe(false)
  })

  it.each(boxes)('%s con superficie se conserva', (kind) => {
    const mask = createAnnotation(kind, style, { x: 0, y: 0 }, { x: 40, y: 20 }, '1')
    expect(isSubstantial(mask)).toBe(true)
  })

  it.each(boxes)('%s se mueve como cualquier caja', (kind) => {
    const mask = createAnnotation(kind, style, { x: 0, y: 0 }, { x: 40, y: 20 }, '1')
    const moved = applyTransform(mask, { dx: 10, dy: -5, scaleX: 1, scaleY: 1 })

    expect(moved).toMatchObject({ box: { x: 10, y: -5, width: 40, height: 20 } })
  })

  it.each(boxes)('%s vuelve entera de su nodo en reposo', (kind) => {
    const mask = createAnnotation(kind, style, { x: 12, y: 8 }, { x: 60, y: 40 }, '1')
    const transform = transformFromNode(mask, restingPlacement(mask))

    expect(applyTransform(mask, transform)).toEqual(mask)
  })

  it('la intensidad viaja en el estilo, como el color', () => {
    const strong = { ...style, maskStrength: 28 }
    const mask = createAnnotation('blur', strong, { x: 0, y: 0 }, { x: 40, y: 20 }, '1')

    expect(mask.style.maskStrength).toBe(28)
  })

  it('el estilo por defecto trae una intensidad utilizable', () => {
    expect(defaultStyle().maskStrength).toBeGreaterThan(0)
  })
})

describe('recorte (HU-18)', () => {
  const full = { width: 800, height: 600 }

  /** Documento con una flecha de (100,100) a (300,200). */
  function withMarkedArrow(): Doc {
    return add(
      emptyDoc(),
      createAnnotation('arrow', style, { x: 100, y: 100 }, { x: 300, y: 200 }, '1'),
    )
  }

  it('un documento nuevo se ve entero', () => {
    expect(emptyDoc().crop).toBeNull()
    expect(visibleSize(emptyDoc(), full)).toEqual(full)
  })

  it('sin recorte, la región de origen es la captura entera', () => {
    expect(sourceRegion(emptyDoc(), full)).toEqual({ x: 0, y: 0, width: 800, height: 600 })
  })

  it('recortar guarda la región y el tamaño visible pasa a ser el suyo', () => {
    const cropped = cropDoc(emptyDoc(), { x: 50, y: 20, width: 400, height: 300 })

    expect(cropped.crop).toEqual({ x: 50, y: 20, width: 400, height: 300 })
    expect(visibleSize(cropped, full)).toEqual({ width: 400, height: 300 })
  })

  it('las anotaciones se desplazan con la imagen', () => {
    // La flecha señalaba (100,100); tras recortar desde (40,30) debe seguir
    // señalando lo mismo, que ahora está en (60,70).
    const cropped = cropDoc(withMarkedArrow(), { x: 40, y: 30, width: 400, height: 300 })

    expect(cropped.annotations[0]).toMatchObject({
      from: { x: 60, y: 70 },
      to: { x: 260, y: 170 },
    })
  })

  it('nada se descarta por quedar fuera del recorte', () => {
    // Si se descartara, deshacer el recorte devolvería un documento incompleto.
    const cropped = cropDoc(withMarkedArrow(), { x: 500, y: 400, width: 200, height: 150 })
    expect(cropped.annotations).toHaveLength(1)
  })

  it('dos recortes se componen contra la captura original', () => {
    // El segundo va en coordenadas del primero, pero lo guardado es absoluto.
    const once = cropDoc(emptyDoc(), { x: 100, y: 50, width: 400, height: 300 })
    const twice = cropDoc(once, { x: 20, y: 10, width: 100, height: 80 })

    expect(twice.crop).toEqual({ x: 120, y: 60, width: 100, height: 80 })
  })

  it('la región de origen tras dos recortes apunta al sitio correcto', () => {
    const once = cropDoc(emptyDoc(), { x: 100, y: 50, width: 400, height: 300 })
    const twice = cropDoc(once, { x: 20, y: 10, width: 100, height: 80 })

    expect(sourceRegion(twice, full)).toEqual({ x: 120, y: 60, width: 100, height: 80 })
  })

  it('las anotaciones acumulan los dos desplazamientos', () => {
    const once = cropDoc(withMarkedArrow(), { x: 40, y: 30, width: 400, height: 300 })
    const twice = cropDoc(once, { x: 10, y: 20, width: 200, height: 150 })

    expect(twice.annotations[0]).toMatchObject({ from: { x: 50, y: 50 } })
  })

  it('recortar no muta el documento que recibe', () => {
    const before = withMarkedArrow()
    cropDoc(before, { x: 40, y: 30, width: 400, height: 300 })

    expect(before.crop).toBeNull()
    expect(before.annotations[0]).toMatchObject({ from: { x: 100, y: 100 } })
  })

  it('deshacer un recorte devuelve la imagen entera y las anotaciones a su sitio', () => {
    // Es la razón de que el recorte viva en el documento y no aparte.
    const start = withMarkedArrow()
    const history = commit(startHistory(start), cropDoc(start, { x: 40, y: 30, width: 400, height: 300 }))

    const back = undo(history).present

    expect(back.crop).toBeNull()
    expect(back.annotations[0]).toMatchObject({ from: { x: 100, y: 100 } })
  })

  it('añadir una anotación conserva el recorte', () => {
    const cropped = cropDoc(emptyDoc(), { x: 40, y: 30, width: 400, height: 300 })
    const drawn = add(cropped, createAnnotation('rect', style, { x: 0, y: 0 }, { x: 9, y: 9 }, '1'))

    expect(drawn.crop).toEqual(cropped.crop)
  })

  it('borrar una anotación conserva el recorte', () => {
    const cropped = cropDoc(withMarkedArrow(), { x: 40, y: 30, width: 400, height: 300 })
    expect(remove(cropped, '1').crop).toEqual(cropped.crop)
  })

  it('reemplazar una anotación conserva el recorte', () => {
    const cropped = cropDoc(withMarkedArrow(), { x: 40, y: 30, width: 400, height: 300 })
    const moved = applyTransform(cropped.annotations[0]!, { dx: 5, dy: 5, scaleX: 1, scaleY: 1 })

    expect(replace(cropped, moved).crop).toEqual(cropped.crop)
  })
})

describe('marcas de paso (HU-16)', () => {
  /** Documento con `count` marcas puestas en fila. */
  function withSteps(count: number): Doc {
    let doc = emptyDoc()
    for (let index = 0; index < count; index += 1) {
      doc = add(
        doc,
        createAnnotation('step', style, { x: index * 40, y: 50 }, { x: 0, y: 0 }, String(index + 1)),
      )
    }
    return doc
  }

  it('la primera marca es el paso uno', () => {
    expect(stepNumber(withSteps(1), '1')).toBe(1)
  })

  it('las marcas se numeran en el orden en que se pusieron', () => {
    const doc = withSteps(3)
    expect([stepNumber(doc, '1'), stepNumber(doc, '2'), stepNumber(doc, '3')]).toEqual([1, 2, 3])
  })

  it('borrar una marca renumera las siguientes', () => {
    // Es la razón de derivar el número en vez de guardarlo: al quitar el paso
    // dos, el tres pasa a ser el dos sin que nadie tenga que acordarse.
    const doc = remove(withSteps(3), '2')

    expect(stepNumber(doc, '1')).toBe(1)
    expect(stepNumber(doc, '3')).toBe(2)
  })

  it('una marca borrada ya no tiene número', () => {
    expect(stepNumber(remove(withSteps(2), '1'), '1')).toBeNull()
  })

  it('lo que no es una marca no tiene número', () => {
    const doc = add(
      withSteps(1),
      createAnnotation('rect', style, { x: 0, y: 0 }, { x: 9, y: 9 }, '9'),
    )
    expect(stepNumber(doc, '9')).toBeNull()
  })

  it('las demás anotaciones no cuentan para la numeración', () => {
    let doc = emptyDoc()
    doc = add(doc, createAnnotation('arrow', style, { x: 0, y: 0 }, { x: 9, y: 9 }, '1'))
    doc = add(doc, createAnnotation('step', style, { x: 0, y: 0 }, { x: 0, y: 0 }, '2'))

    expect(stepNumber(doc, '2')).toBe(1)
    expect(stepCount(doc)).toBe(1)
  })

  it('deshacer devuelve la numeración anterior', () => {
    const three = withSteps(3)
    const history = commit(startHistory(three), remove(three, '1'))

    expect(stepNumber(history.present, '2')).toBe(1)
    expect(stepNumber(undo(history).present, '2')).toBe(2)
  })

  it('una marca siempre se conserva: nace completa de un clic', () => {
    const mark = createAnnotation('step', style, { x: 5, y: 5 }, { x: 5, y: 5 }, '1')
    expect(isSubstantial(mark)).toBe(true)
  })

  it('una marca se mueve como el texto', () => {
    const mark = createAnnotation('step', style, { x: 10, y: 10 }, { x: 0, y: 0 }, '1')
    const moved = applyTransform(mark, { dx: 5, dy: -3, scaleX: 1, scaleY: 1 })

    expect(moved).toMatchObject({ at: { x: 15, y: 7 } })
  })

  it('el radio crece con el cuerpo de letra', () => {
    // Si no creciera, un número de dos cifras se saldría del disco.
    expect(stepRadius({ ...style, fontSize: 48 })).toBeGreaterThan(
      stepRadius({ ...style, fontSize: 16 }),
    )
  })

  it('el radio nunca baja de un mínimo legible', () => {
    expect(stepRadius({ ...style, fontSize: 1 })).toBeGreaterThanOrEqual(10)
  })

  it('sobre un fondo claro el número va en tinta oscura', () => {
    expect(readableInk('#F1FAEE')).toBe('#0D1B2A')
  })

  it('sobre un fondo oscuro el número va en tinta clara', () => {
    expect(readableInk('#0D1B2A')).toBe('#F1FAEE')
  })

  it('sobre el rojo de marca el número se lee en claro', () => {
    expect(readableInk('#E63946')).toBe('#F1FAEE')
  })

  it('un color que no se entiende no deja el número invisible', () => {
    expect(readableInk('rgb(1,2,3)')).toBe('#F1FAEE')
  })
})

describe('simplificar (HU-19)', () => {
  const sketch = {
    background: '#f0f0f0',
    blocks: [
      { x: 10, y: 12, width: 40, height: 8, color: '#202020' },
      { x: 10, y: 30, width: 60, height: 8, color: '#3050c0' },
    ],
  }

  it('el primer rectángulo tapa todo lo visible con el color de fondo', () => {
    const [fondo] = sketchAnnotations(sketch, { width: 800, height: 600 }, 1)

    expect(fondo?.kind).toBe('rect')
    expect(fondo).toMatchObject({ box: { x: 0, y: 0, width: 800, height: 600 } })
    expect(fondo?.style.fill).toBe('#f0f0f0')
  })

  it('cada bloque llega como un rectángulo con su color', () => {
    const anotaciones = sketchAnnotations(sketch, { width: 800, height: 600 }, 1)

    expect(anotaciones).toHaveLength(3)
    expect(anotaciones[1]).toMatchObject({
      kind: 'rect',
      box: { x: 10, y: 12, width: 40, height: 8 },
    })
    expect(anotaciones[2]?.style.fill).toBe('#3050c0')
  })

  it('los bloques no llevan trazo', () => {
    // Un borde por bloque convertiría el esquema en una cuadrícula y competiría
    // con las anotaciones de verdad.
    for (const anotacion of sketchAnnotations(sketch, { width: 80, height: 60 }, 1)) {
      expect(anotacion.style.strokeWidth).toBe(0)
    }
  })

  it('los identificadores siguen a los que ya había', () => {
    // Repetir un identificador rompería seleccionar y borrar.
    const ids = sketchAnnotations(sketch, { width: 80, height: 60 }, 7).map((a) => a.id)

    expect(ids).toEqual(['7', '8', '9'])
    expect(new Set(ids).size).toBe(ids.length)
  })

  it('el orden en que llegan los bloques se respeta', () => {
    // El backend los devuelve con cada superficie antes de su interior; darles
    // la vuelta escondería lo que hay dentro de las ventanas.
    const anotaciones = sketchAnnotations(sketch, { width: 80, height: 60 }, 1)

    expect(anotaciones.map((a) => a.id)).toEqual(['1', '2', '3'])
  })

  it('un esquema sin bloques deja solo el fondo', () => {
    expect(sketchAnnotations({ background: '#fff', blocks: [] }, { width: 10, height: 10 }, 1))
      .toHaveLength(1)
  })

  it('volver a simplificar sustituye el esquema anterior', () => {
    // Cambiar el nivel y repetir es el uso normal; si se apilara, la pasada
    // nueva quedaría debajo y el usuario no vería ningún cambio.
    const primero = sketchAnnotations(sketch, { width: 80, height: 60 }, 1)
    const conEsquema = { ...emptyDoc(), annotations: primero }
    const segundo = sketchAnnotations(sketch, { width: 80, height: 60 }, 10)

    const despues = replaceSketch(
      conEsquema,
      primero.map((a) => a.id),
      segundo,
    )

    expect(despues.annotations.map((a) => a.id)).toEqual(['10', '11', '12'])
  })

  it('el esquema nuevo se queda debajo de lo que dibujó el usuario', () => {
    const flecha = createAnnotation('arrow', defaultStyle(), { x: 0, y: 0 }, { x: 9, y: 9 }, '99')
    const doc = { ...emptyDoc(), annotations: [flecha] }
    const blocks = sketchAnnotations(sketch, { width: 80, height: 60 }, 1)

    const despues = replaceSketch(doc, [], blocks)

    expect(despues.annotations.at(-1)?.id).toBe('99')
  })

  it('el esquema no toca la imagen de fondo', () => {
    // Simplificar dibuja encima; quitar un objeto (HU-20) es lo único que
    // cambia los píxeles de debajo.
    const doc = { ...emptyDoc(), base: 'retocada.png' }
    const blocks = sketchAnnotations(sketch, { width: 80, height: 60 }, 1)

    expect(replaceSketch(doc, [], blocks).base).toBe('retocada.png')
  })

  it('quitar un esquema que ya no está no toca el documento', () => {
    // Pasa al simplificar después de deshacer: los identificadores recordados
    // apuntan a anotaciones que ya no existen.
    const flecha = createAnnotation('arrow', defaultStyle(), { x: 0, y: 0 }, { x: 9, y: 9 }, '99')
    const doc = { ...emptyDoc(), annotations: [flecha] }

    expect(replaceSketch(doc, ['1', '2', '3'], []).annotations).toEqual([flecha])
  })
})

describe('quitar objetos (HU-20)', () => {
  it('sin retoques se dibuja la captura original', () => {
    expect(baseOf(emptyDoc(), 'original.png')).toBe('original.png')
  })

  it('con un retoque se dibuja la imagen retocada', () => {
    // Es lo que hace que deshacer devuelva la imagen anterior sin código
    // aparte: el documento del historial ya dice cuál era.
    const doc = { ...emptyDoc(), base: 'retocada.png', effects: defaultEffects() }

    expect(baseOf(doc, 'original.png')).toBe('retocada.png')
  })

  it('recortar después de retocar conserva el retoque', () => {
    // Sin esto, recortar devolvería el objeto que el usuario acababa de quitar.
    const doc = { ...emptyDoc(), base: 'retocada.png', effects: defaultEffects() }

    expect(cropDoc(doc, { x: 5, y: 5, width: 20, height: 20 }).base).toBe('retocada.png')
  })
})

describe('acabado de la imagen (HU-22)', () => {
  it('sin acabado no se reserva ningún margen', () => {
    // Con margen cero el escenario mide exactamente lo que la captura, igual
    // que antes de existir los efectos.
    expect(frameMargin(defaultEffects())).toBe(0)
  })

  it('el borde y la sombra reservan sitio', () => {
    // Sin margen, el borde se cortaría por la mitad y la sombra no se vería:
    // lo que se sale del escenario no se exporta.
    expect(frameMargin({ ...defaultEffects(), border: 8 })).toBeGreaterThanOrEqual(8)
    expect(frameMargin({ ...defaultEffects(), shadow: 10 })).toBeGreaterThanOrEqual(10)
  })

  it('la sombra cae hacia abajo en vez de rodear la imagen', () => {
    // Con desplazamiento cero se lee como un halo, no como relieve.
    expect(shadowOffset({ ...defaultEffects(), shadow: 20 })).toBeGreaterThan(0)
    expect(shadowOffset(defaultEffects())).toBe(0)
  })

  it('sin rasgado el contorno son las cuatro esquinas', () => {
    expect(tornEdge({ width: 100, height: 60 }, 0)).toEqual([
      { x: 0, y: 0 },
      { x: 100, y: 0 },
      { x: 100, y: 60 },
      { x: 0, y: 60 },
    ])
  })

  it('el rasgado siempre muerde hacia dentro y no se sale de la imagen', () => {
    // Morder hacia fuera dejaría picos flotando sobre el margen, y pasarse de
    // la amplitud se comería contenido.
    const puntos = tornEdge({ width: 200, height: 120 }, 10)

    for (const punto of puntos) {
      expect(punto.x).toBeGreaterThanOrEqual(0)
      expect(punto.x).toBeLessThanOrEqual(200)
      expect(punto.y).toBeGreaterThanOrEqual(0)
      expect(punto.y).toBeLessThanOrEqual(120)
    }
  })

  it('el rasgado es el mismo en cada redibujado', () => {
    // El lienzo se reconstruye en cada cambio del documento; si el borde
    // dependiera del azar, bailaría con cada trazo.
    expect(tornEdge({ width: 200, height: 120 }, 10)).toEqual(
      tornEdge({ width: 200, height: 120 }, 10),
    )
  })

  it('el rasgado da más vértices que un rectángulo', () => {
    expect(tornEdge({ width: 200, height: 120 }, 10).length).toBeGreaterThan(8)
  })

  it('el resaltador se crea y se mueve como cualquier caja', () => {
    const marca = createAnnotation(
      'highlight',
      defaultStyle(),
      { x: 10, y: 10 },
      { x: 60, y: 30 },
      '1',
    )

    expect(marca).toMatchObject({ kind: 'highlight', box: { x: 10, y: 10, width: 50, height: 20 } })
    expect(isSubstantial(marca)).toBe(true)
    expect(applyTransform(marca, { dx: 5, dy: 0, scaleX: 1, scaleY: 1 })).toMatchObject({
      box: { x: 15, y: 10 },
    })
  })

  it('el resaltador no cuenta como ocultación', () => {
    // Resaltar no tapa nada; confundirlo con una máscara haría que la barra
    // ofreciera la intensidad de difuminado y avisara de un riesgo que no hay.
    const marca = createAnnotation(
      'highlight',
      defaultStyle(),
      { x: 0, y: 0 },
      { x: 10, y: 10 },
      '1',
    )

    expect(isMask(marca)).toBe(false)
    expect(isIrreversible(marca)).toBe(false)
  })
})

describe('transformar la imagen (HU-18)', () => {
  const lienzo = { width: 800, height: 600 }

  it('sin tocar nada, lo visible es la captura entera', () => {
    expect(visibleSize(emptyDoc(), lienzo)).toEqual(lienzo)
  })

  it('un cuarto de vuelta intercambia los lados', () => {
    const girado = rotateDoc(emptyDoc(), lienzo)

    expect(girado.turns).toBe(1)
    expect(visibleSize(girado, lienzo)).toEqual({ width: 600, height: 800 })
  })

  it('media vuelta deja los lados como estaban', () => {
    const dos = rotateDoc(rotateDoc(emptyDoc(), lienzo), { width: 600, height: 800 })

    expect(dos.turns).toBe(2)
    expect(visibleSize(dos, lienzo)).toEqual(lienzo)
  })

  it('cuatro cuartos vuelven al principio', () => {
    let doc = emptyDoc()
    let size = lienzo
    for (let i = 0; i < 4; i++) {
      doc = rotateDoc(doc, size)
      size = visibleSize(doc, lienzo)
    }

    expect(doc.turns).toBe(0)
    expect(visibleSize(doc, lienzo)).toEqual(lienzo)
  })

  it('las anotaciones giran con la imagen', () => {
    // Una flecha que señalaba algo tiene que seguir señalándolo.
    const flecha = createAnnotation('arrow', defaultStyle(), { x: 0, y: 0 }, { x: 100, y: 0 }, '1')
    const doc = rotateDoc({ ...emptyDoc(), annotations: [flecha] }, lienzo)

    // La esquina superior izquierda pasa a ser la superior derecha.
    expect(doc.annotations[0]).toMatchObject({
      from: { x: 600, y: 0 },
      to: { x: 600, y: 100 },
    })
  })

  it('una caja girada sigue siendo una caja bien formada', () => {
    // Al girar, la esquina que era superior izquierda deja de serlo; sin
    // normalizar saldrían anchuras negativas.
    const caja = createAnnotation('rect', defaultStyle(), { x: 10, y: 20 }, { x: 60, y: 50 }, '1')
    const doc = rotateDoc({ ...emptyDoc(), annotations: [caja] }, lienzo)

    // Los lados se intercambian y la caja sigue teniendo medidas positivas.
    expect(doc.annotations[0]).toMatchObject({ kind: 'rect', box: { width: 30, height: 50 } })
  })

  it('redimensionar cambia lo visible', () => {
    const medio = resizeDoc(emptyDoc(), 0.5)

    expect(medio.zoom).toBe(0.5)
    expect(visibleSize(medio, lienzo)).toEqual({ width: 400, height: 300 })
  })

  it('el tamaño no se sale de lo razonable', () => {
    // Ni desaparecer ni reventar la memoria.
    expect(resizeDoc(emptyDoc(), 0).zoom).toBe(ZOOM_RANGE.min)
    expect(resizeDoc(emptyDoc(), 1000).zoom).toBe(ZOOM_RANGE.max)
  })

  it('las anotaciones se escalan con la imagen', () => {
    const caja = createAnnotation('rect', defaultStyle(), { x: 100, y: 100 }, { x: 200, y: 200 }, '1')
    const doc = resizeDoc({ ...emptyDoc(), annotations: [caja] }, 0.5)

    expect(doc.annotations[0]).toMatchObject({ box: { x: 50, y: 50, width: 50, height: 50 } })
  })

  it('redimensionar dos veces no acumula el factor', () => {
    // El zoom es absoluto, no relativo: pedir 0,5 dos veces deja 0,5.
    const caja = createAnnotation('rect', defaultStyle(), { x: 100, y: 100 }, { x: 200, y: 200 }, '1')
    const doc = resizeDoc(resizeDoc({ ...emptyDoc(), annotations: [caja] }, 0.5), 0.5)

    expect(doc.zoom).toBe(0.5)
    expect(doc.annotations[0]).toMatchObject({ box: { x: 50, y: 50 } })
  })

  it('el lienzo extendido crece por los cuatro lados', () => {
    const ancho = extendDoc(emptyDoc(), 40)

    expect(visibleSize(ancho, lienzo)).toEqual({ width: 880, height: 680 })
  })

  it('al ampliar el lienzo la imagen se queda centrada', () => {
    // Las anotaciones se desplazan con ella; si no, se despegarían de lo que
    // señalaban.
    const paso = createAnnotation('step', defaultStyle(), { x: 10, y: 10 }, { x: 10, y: 10 }, '1')
    const doc = extendDoc({ ...emptyDoc(), annotations: [paso] }, 40)

    expect(doc.annotations[0]).toMatchObject({ at: { x: 50, y: 50 } })
  })

  it('volver a poner el margen a cero lo deshace', () => {
    const paso = createAnnotation('step', defaultStyle(), { x: 10, y: 10 }, { x: 10, y: 10 }, '1')
    const doc = extendDoc(extendDoc({ ...emptyDoc(), annotations: [paso] }, 40), 0)

    expect(doc.margin).toBe(0)
    expect(doc.annotations[0]).toMatchObject({ at: { x: 10, y: 10 } })
  })

  it('un margen negativo no encoge el lienzo', () => {
    expect(extendDoc(emptyDoc(), -50).margin).toBe(0)
  })

  it('girar, escalar y ampliar se combinan', () => {
    // Los tres viven en el documento a la vez y el tamaño tiene que salir de
    // los tres.
    let doc = rotateDoc(emptyDoc(), lienzo)
    doc = resizeDoc(doc, 0.5)
    doc = extendDoc(doc, 10)

    // 800×600 girado es 600×800, a la mitad 300×400, con 10 de margen 320×420.
    expect(visibleSize(doc, lienzo)).toEqual({ width: 320, height: 420 })
  })
})

describe('sellos gráficos (HU-16)', () => {
  const sello = () => createStamp(defaultStyle(), { x: 30, y: 40 }, 'warning', '1')

  it('un sello nace donde se pulsa y con el icono elegido', () => {
    expect(sello()).toMatchObject({ kind: 'stamp', at: { x: 30, y: 40 }, glyph: 'warning' })
  })

  it('la calavera es un sello más, el signo común de peligro', () => {
    const peligro = createStamp(defaultStyle(), { x: 1, y: 2 }, 'skull', '9')

    expect(peligro).toMatchObject({ kind: 'stamp', glyph: 'skull' })
    expect(isSubstantial(peligro)).toBe(true)
  })

  it('un sello cuenta desde el primer clic', () => {
    // Nace completo, como una marca de paso; no hay que arrastrarlo para que
    // tenga tamaño.
    expect(isSubstantial(sello())).toBe(true)
  })

  it('un sello no entra en la numeración de los pasos', () => {
    // No forma parte de una secuencia: ni se autoincrementa ni renumera.
    const paso = createAnnotation('step', defaultStyle(), { x: 0, y: 0 }, { x: 0, y: 0 }, '2')
    const doc = { ...emptyDoc(), annotations: [sello(), paso] }

    expect(stepCount(doc)).toBe(1)
    expect(stepNumber(doc, '2')).toBe(1)
    expect(stepNumber(doc, '1')).toBeNull()
  })

  it('un sello se mueve como cualquier anotación anclada en un punto', () => {
    expect(applyTransform(sello(), { dx: 5, dy: -10, scaleX: 1, scaleY: 1 })).toMatchObject({
      at: { x: 35, y: 30 },
    })
  })

  it('un sello gira con la imagen', () => {
    const doc = rotateDoc({ ...emptyDoc(), annotations: [sello()] }, { width: 800, height: 600 })

    expect(doc.annotations[0]).toMatchObject({ at: { x: 560, y: 30 } })
  })

  it('un sello no es una ocultación', () => {
    expect(isMask(sello())).toBe(false)
    expect(isIrreversible(sello())).toBe(false)
  })

  it('el sello y la marca de paso crecen juntos', () => {
    // Son dos marcas del mismo tamaño aparente; si una creciera sola, una guía
    // con las dos quedaría desigual.
    const grande = { ...defaultStyle(), fontSize: 48 }

    expect(stampRadius(grande)).toBe(stepRadius(grande))
  })
})

describe('caja de texto redimensionable (HU-37)', () => {
  const note: Annotation = { id: '1', kind: 'text', style, at: { x: 10, y: 10 }, text: 'Hola' }

  it('estirar un lado fija el ancho de la caja sin tocar la letra', () => {
    // Un tirador lateral deja la escala vertical en 1. La nota nunca tuvo
    // ancho, así que el nuevo sale de lo que medía la línea, que trae el
    // lienzo en `boxWidth`.
    const resized = applyTransform(note, { dx: 0, dy: 0, scaleX: 2, scaleY: 1, boxWidth: 80 })

    expect(resized).toMatchObject({ width: 160, style: { fontSize: style.fontSize } })
  })

  it('el ancho fijado se estira desde el que ya tenía', () => {
    const boxed: Annotation = { ...note, width: 100 }
    const resized = applyTransform(boxed, { dx: 0, dy: 0, scaleX: 1.5, scaleY: 1, boxWidth: 100 })

    expect(resized).toMatchObject({ width: 150 })
  })

  it('el tirador izquierdo mueve el ancla además de cambiar el ancho', () => {
    const boxed: Annotation = { ...note, width: 100 }
    const resized = applyTransform(boxed, { dx: -50, dy: 0, scaleX: 1.5, scaleY: 1 })

    expect(resized).toMatchObject({ at: { x: -40, y: 10 }, width: 150 })
  })

  it('encoger un lado no deja una caja inagarrable', () => {
    const boxed: Annotation = { ...note, width: 100 }
    const resized = applyTransform(boxed, { dx: 0, dy: 0, scaleX: 0.01, scaleY: 1 })

    expect(resized).toMatchObject({ width: MIN_TEXT_WIDTH })
  })

  it('sin ancho conocido, un gesto lateral solo mueve', () => {
    // No debería pasar —el lienzo siempre trae el ancho—, pero si pasa, mover
    // es lo único que se puede hacer sin inventarse un número.
    const resized = applyTransform(note, { dx: 5, dy: 5, scaleX: 2, scaleY: 1 })

    expect(resized).toEqual({ ...note, at: { x: 15, y: 15 } })
  })

  it('una esquina escala la letra y la caja a la vez', () => {
    const boxed: Annotation = { ...note, width: 100 }
    const scaled = applyTransform(boxed, { dx: 0, dy: 0, scaleX: 2, scaleY: 2, boxWidth: 100 })

    expect(scaled).toMatchObject({ width: 200, style: { fontSize: style.fontSize * 2 } })
  })

  it('una esquina sobre una nota sin ancho sigue sin fijárselo', () => {
    const scaled = applyTransform(note, { dx: 0, dy: 0, scaleX: 2, scaleY: 2, boxWidth: 80 })

    expect(scaled.kind === 'text' && scaled.width).toBeUndefined()
    expect(scaled.style.fontSize).toBe(style.fontSize * 2)
  })

  it('el ancho del nodo viaja en la transformación', () => {
    const transform = transformFromNode(note, { x: 10, y: 10, scaleX: 1, scaleY: 1, width: 80 })

    expect(transform.boxWidth).toBe(80)
  })
})

describe('ampliar la vista (HU-36)', () => {
  it('acerca y aleja por pasos que se deshacen entre sí', () => {
    const closer = stepViewZoom(1, 'in')

    expect(closer).toBeGreaterThan(1)
    expect(stepViewZoom(closer, 'out')).toBe(1)
  })

  it('no se aleja más que la imagen entera', () => {
    expect(stepViewZoom(1, 'out')).toBe(1)
  })

  it('no se acerca más allá del máximo', () => {
    expect(stepViewZoom(MAX_VIEW_ZOOM, 'in')).toBe(MAX_VIEW_ZOOM)
    expect(clampViewZoom(1000)).toBe(MAX_VIEW_ZOOM)
  })

  it('un valor por debajo de la imagen entera vuelve a ella', () => {
    expect(clampViewZoom(0.2)).toBe(1)
  })
})

describe('lupa (HU-38)', () => {
  const lupa = () => createAnnotation('magnify', style, { x: 10, y: 20 }, { x: 50, y: 40 }, '1')
  /** La misma lupa, con el tipo estrecho que piden las funciones de lupa. */
  const unaLupa = () => lupa() as Magnifier

  it('nace con la zona encuadrada y su copia al doble, a la derecha', () => {
    expect(lupa()).toMatchObject({
      kind: 'magnify',
      box: { x: 10, y: 20, width: 40, height: 20 },
      inset: { x: 66, y: 20, width: 80, height: 40 },
    })
  })

  it('una zona de un clic no cuenta', () => {
    const punto = createAnnotation('magnify', style, { x: 5, y: 5 }, { x: 6, y: 6 }, '1')
    expect(isSubstantial(punto)).toBe(false)
    expect(isSubstantial(lupa())).toBe(true)
  })

  it('cogida por la copia, se mueve solo la copia', () => {
    // Es lo que permite llevársela al lado que quepa cuando la zona está al
    // filo de la imagen.
    const moved = applyNodeTransform(lupa(), { dx: 100, dy: 50, scaleX: 1, scaleY: 1 }, 'copy')
    expect(moved).toMatchObject({
      box: { x: 10, y: 20, width: 40, height: 20 },
      inset: { x: 166, y: 70, width: 80, height: 40 },
    })
  })

  it('cogida por la zona, se mueve la lupa entera', () => {
    const moved = applyNodeTransform(lupa(), { dx: 100, dy: 50, scaleX: 1, scaleY: 1 }, 'whole')
    expect(moved).toMatchObject({
      box: { x: 110, y: 70, width: 40, height: 20 },
      inset: { x: 166, y: 70, width: 80, height: 40 },
    })
  })

  it('la copia nace a la derecha cuando cabe', () => {
    expect(placeInset({ x: 10, y: 20, width: 40, height: 20 }, { width: 400, height: 300 })).toEqual(
      { x: 66, y: 20, width: 80, height: 40 },
    )
  })

  it('pegada al borde derecho, la copia nace a la izquierda', () => {
    // Antes iba siempre a la derecha y se perdía fuera de la imagen.
    const box = { x: 340, y: 20, width: 40, height: 20 }
    expect(placeInset(box, { width: 400, height: 300 })).toEqual({ x: 244, y: 20, width: 80, height: 40 })
  })

  it('sin sitio a los lados, la copia nace debajo', () => {
    // Una zona ancha cerca del borde: a la derecha no cabe y a la izquierda
    // tampoco, así que baja.
    const box = { x: 100, y: 20, width: 120, height: 20 }
    expect(placeInset(box, { width: 400, height: 300 })).toEqual({ x: 100, y: 56, width: 240, height: 40 })
  })

  it('si no cabe en ningún lado, se queda dentro de la imagen', () => {
    const box = { x: 10, y: 10, width: 180, height: 130 }
    const inset = placeInset(box, { width: 400, height: 300 })
    expect(inset.x).toBeGreaterThanOrEqual(0)
    expect(inset.y).toBeGreaterThanOrEqual(0)
    expect(inset.x + inset.width).toBeLessThanOrEqual(400)
    expect(inset.y + inset.height).toBeLessThanOrEqual(300)
  })

  it('contains sabe si un punto cae en una caja', () => {
    const box = { x: 10, y: 10, width: 20, height: 20 }
    expect(contains(box, { x: 15, y: 15 })).toBe(true)
    expect(contains(box, { x: 31, y: 15 })).toBe(false)
  })

  it('el marco va puesto de fábrica y se puede quitar', () => {
    expect(hasMagnifierFrame(defaultStyle())).toBe(true)
    expect(hasMagnifierFrame({ ...defaultStyle(), magnifierFrame: false })).toBe(false)
  })

  it('una edición guardada antes del marco cuenta como con marco', () => {
    const { magnifierFrame: _, ...viejo } = defaultStyle()
    expect(hasMagnifierFrame(viejo)).toBe(true)
  })

  it('la zona se estira solo a lo ancho y la copia la sigue', () => {
    // Lo reportado: «solo aumenta todo el cuadro sin poder aumentar solo el
    // ancho o el alto». La zona nace de 40x20 con la copia al doble: doblarle
    // solo el ancho tiene que dejar la copia en 160x40, no en 160x80.
    const ancha = resizeMagnifierSource(unaLupa(), { x: 10, y: 20, width: 80, height: 20 })
    expect(ancha).toMatchObject({
      box: { x: 10, y: 20, width: 80, height: 20 },
      inset: { x: 66, y: 20, width: 160, height: 40 },
    })
  })

  it('la copia conserva la forma de la zona, para no deformar lo ampliado', () => {
    const alta = resizeMagnifierSource(unaLupa(), { x: 0, y: 0, width: 30, height: 90 })
    expect(alta.inset.width / alta.inset.height).toBeCloseTo(30 / 90)
  })

  it('cambiar la zona no mueve la copia de su sitio', () => {
    // Lo que cambia es qué se amplía, no dónde se ve ampliado: la copia se
    // queda donde el usuario la dejó.
    const otra = resizeMagnifierSource(unaLupa(), { x: 200, y: 150, width: 40, height: 20 })
    expect(otra.inset).toMatchObject({ x: 66, y: 20 })
  })

  it('una zona sin lados se queda en un píxel', () => {
    // Con un lado de cero no hay nada que recortar de la imagen y el aumento
    // siguiente se quedaría sin divisor.
    const plana = resizeMagnifierSource(unaLupa(), { x: 0, y: 0, width: 0, height: 0 })
    expect(plana.box).toMatchObject({ width: 1, height: 1 })
  })

  it('estirar la copia es ampliar más, y la zona sigue igual', () => {
    const bigger = applyNodeTransform(lupa(), { dx: 0, dy: 0, scaleX: 2, scaleY: 2 })
    expect(bigger).toMatchObject({
      box: { width: 40, height: 20 },
      inset: { width: 160, height: 80 },
    })
  })

  it('el nodo de la lupa es su copia', () => {
    const transform = transformFromNode(lupa(), restingPlacement(lupa()))
    expect(transform).toEqual({ ...noTransform(), boxWidth: undefined })
    expect(restingPlacement(lupa())).toMatchObject({ x: 66, y: 20 })
  })

  it('recortar la imagen desplaza la zona y la copia a la vez', () => {
    const doc = add(emptyDoc(), lupa())
    const cropped = cropDoc(doc, { x: 10, y: 10, width: 300, height: 300 })
    expect(cropped.annotations[0]).toMatchObject({
      box: { x: 0, y: 10 },
      inset: { x: 56, y: 10 },
    })
  })

  it('cambiar el tamaño de la imagen escala las dos cajas', () => {
    const doc = add(emptyDoc(), lupa())
    const doubled = resizeDoc(doc, 2)
    expect(doubled.annotations[0]).toMatchObject({
      box: { x: 20, y: 40, width: 80, height: 40 },
      inset: { x: 132, y: 40, width: 160, height: 80 },
    })
  })

  it('girar la imagen gira las dos cajas', () => {
    const doc = add(emptyDoc(), lupa())
    const turned = rotateDoc(doc, { width: 200, height: 100 })
    // Un cuarto de vuelta a la derecha: (x, y) pasa a (alto - y, x).
    expect(turned.annotations[0]).toMatchObject({
      box: { x: 60, y: 10, width: 20, height: 40 },
      inset: { x: 40, y: 66, width: 40, height: 80 },
    })
  })
})

describe('qué cuenta como edición (HU-15)', () => {
  it('un documento recién abierto no tiene nada que guardar', () => {
    expect(isPristine(emptyDoc())).toBe(true)
  })

  it('recortar es edición, aunque no haya ni un dibujo', () => {
    // Lo reportado: «al recortar imagen luego no me aparece guardar editado».
    // Con la cuenta de anotaciones por medida, un recorte no contaba y el botón
    // de guardar se quedaba inactivo.
    const recortado = cropDoc(emptyDoc(), { x: 10, y: 10, width: 50, height: 40 })
    expect(isPristine(recortado)).toBe(false)
  })

  it('cada campo del documento cuenta como edición', () => {
    // Se recorre el documento campo por campo. Si algún día `Doc` crece y nadie
    // se acuerda de `isPristine`, el campo nuevo sale aquí: su valor distinto
    // seguiría contando como «sin editar».
    const distinto: { [K in keyof Doc]: Doc[K] } = {
      annotations: [createAnnotation('rect', style, { x: 0, y: 0 }, { x: 10, y: 10 }, '1')],
      base: 'curada.png',
      crop: { x: 0, y: 0, width: 10, height: 10 },
      turns: 1,
      zoom: 2,
      margin: 24,
      effects: { ...defaultEffects(), border: 4 },
    }

    for (const campo of Object.keys(distinto) as (keyof Doc)[]) {
      expect(isPristine({ ...emptyDoc(), [campo]: distinto[campo] }), campo).toBe(false)
    }
  })
})
