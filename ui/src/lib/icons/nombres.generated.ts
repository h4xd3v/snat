/*
 * Generado por tools/fluent-gen. NO EDITAR: se sobrescribe en la siguiente
 * ejecución. Los cambios van en assets/icons/fluent/iconos.lista.
 */

/** Los iconos disponibles, en el vocabulario de Snat. */
export type NombreDeIcono =
  | 'abrir'
  | 'agregar'
  | 'agregar-chico'
  | 'ajustes'
  | 'atajo'
  | 'biblioteca'
  | 'biblioteca-grande'
  | 'borrar'
  | 'buscar'
  | 'buscar-grande'
  | 'capturar'
  | 'capturar-grande'
  | 'carpeta'
  | 'cerrar'
  | 'chevron-abajo'
  | 'codigo'
  | 'copiar'
  | 'copiar-ruta'
  | 'deshacer'
  | 'difuminar'
  | 'editar'
  | 'elipse'
  | 'error'
  | 'etiqueta'
  | 'favorito-chico'
  | 'filtrar-chico'
  | 'flecha'
  | 'girar'
  | 'grabar'
  | 'guardar'
  | 'hecho'
  | 'imagen-chico'
  | 'linea'
  | 'lupa'
  | 'monitores'
  | 'ocr'
  | 'ocultar'
  | 'pagina-completa'
  | 'panoramica'
  | 'pantalla'
  | 'pantalla-grande'
  | 'parar'
  | 'pasos'
  | 'pausa'
  | 'pixelar'
  | 'presets'
  | 'quitar'
  | 'reanudar'
  | 'recargar'
  | 'rectangulo'
  | 'region'
  | 'rehacer'
  | 'resaltar'
  | 'revertir'
  | 'seleccionar'
  | 'sello'
  | 'simplificar'
  | 'sin-imagen'
  | 'temporizador-chico'
  | 'texto'
  | 'ventana'

/**
 * Tamaño con el que está dibujado cada icono.
 *
 * `Icono` lo usa como tamaño por omisión, y eso es deliberado: cada tamaño de
 * Fluent es un dibujo distinto, redibujado para su rejilla de píxeles, así que
 * pintar el de 24 a 16 px da trazos de 1,33 px que salen grises y sucios al
 * lado del texto. Con esto, acertar es lo que no cuesta trabajo.
 */
export const TAMANYO_NATIVO: Record<NombreDeIcono, number> = {
  'abrir': 20,
  'agregar': 20,
  'agregar-chico': 16,
  'ajustes': 20,
  'atajo': 20,
  'biblioteca': 20,
  'biblioteca-grande': 28,
  'borrar': 20,
  'buscar': 20,
  'buscar-grande': 28,
  'capturar': 20,
  'capturar-grande': 28,
  'carpeta': 20,
  'cerrar': 20,
  'chevron-abajo': 16,
  'codigo': 20,
  'copiar': 20,
  'copiar-ruta': 20,
  'deshacer': 20,
  'difuminar': 24,
  'editar': 20,
  'elipse': 24,
  'error': 20,
  'etiqueta': 16,
  'favorito-chico': 16,
  'filtrar-chico': 16,
  'flecha': 24,
  'girar': 20,
  'grabar': 20,
  'guardar': 20,
  'hecho': 20,
  'imagen-chico': 16,
  'linea': 24,
  'lupa': 24,
  'monitores': 20,
  'ocr': 20,
  'ocultar': 24,
  'pagina-completa': 20,
  'panoramica': 20,
  'pantalla': 20,
  'pantalla-grande': 28,
  'parar': 20,
  'pasos': 24,
  'pausa': 20,
  'pixelar': 24,
  'presets': 20,
  'quitar': 20,
  'reanudar': 20,
  'recargar': 20,
  'rectangulo': 24,
  'region': 20,
  'rehacer': 20,
  'resaltar': 24,
  'revertir': 20,
  'seleccionar': 24,
  'sello': 24,
  'simplificar': 20,
  'sin-imagen': 20,
  'temporizador-chico': 16,
  'texto': 24,
  'ventana': 20,
}

/**
 * Los que tienen variante rellena, para el estado activo.
 *
 * Rellenar el icono es como Snat marca «esto está seleccionado» sin usar el
 * rojo, que la guía de marca reserva para lo accionable.
 */
export const TIENE_RELLENO: ReadonlySet<NombreDeIcono> = new Set([
  'ajustes',
  'biblioteca',
  'capturar',
  'codigo',
  'favorito-chico',
  'grabar',
  'pausa',
  'presets',
])
