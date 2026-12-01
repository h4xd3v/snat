/**
 * Los nombres de las dos caras de Nerd Fonts en Snat (ADR 0022).
 *
 * Van en un módulo sin más dependencias a propósito: lo importa el dibujo de
 * las imágenes de código, que se prueba en Node, y `nerd-mono.ts` arrastra la
 * fuente de 2,5 MB como recurso del bundle, que ahí no pinta nada.
 */

/** El recorte de la interfaz, declarado en `nerd.css`. */
export const FAMILIA_NERD_UI = 'Symbols Nerd Font UI'

/** La fuente entera, monoespaciada, que cargan las imágenes de código. */
export const FAMILIA_NERD_MONO = 'Symbols Nerd Font Mono'
