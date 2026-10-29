# Incidencia 0008 — Una franja a la izquierda del overlay por la que se escapaba el ratón

- **Abierta:** 2026-10-06
- **Estado:** cerrada
- **Reportado por:** el usuario: «cuando se activa la funcionalidad de región o
  el atajo, genera la ventana para seleccionar; sin embargo en la parte
  izquierda de la pantalla existe una franja vertical donde el mouse se puede
  escapar y no permite seleccionar esa región».

## La causa

El overlay es una ventana sin decoración, y Tauri en Windows le pone **sombra**
por defecto. Para que una ventana sin marco tenga sombra, Windows le deja un
marco invisible y lo atiende como si fuera el borde de redimensionar: en esa
franja el puntero ya no es del WebView, así que ni se pintaba la selección ni
se podía empezar una. La ventana del lápiz de pantalla (HU-13) ya desactivaba
la sombra, por otro motivo —la transparencia—, y por eso ahí no se notaba.

El efecto se concentraba en el lado izquierdo, que es donde ese marco queda
dentro de la pantalla: el de la derecha y el de abajo caen fuera del monitor.

## El arreglo

Dos cosas, porque la segunda vale aunque la primera no fuera la única causa:

1. **Sin sombra** en la ventana del overlay (`shadow(false)`). Desaparece el
   marco y el WebView cubre la pantalla entera.
2. **El arrastre captura el puntero** (`setPointerCapture`) hasta que se suelta.
   Si el ratón se sale del overlay —por un borde de la pantalla, o por
   cualquier franja que otra ventana tenga encima, como una barra de tareas
   lateral— los eventos siguen llegando, las coordenadas se recortan al
   escritorio y la selección se cierra donde se suelte. Antes, salir apagaba la
   selección y la dejaba colgada a medias.

## Lo que no se tocó

La geometría del overlay: posición y tamaño en píxeles físicos, como estaban.
El problema no era dónde estaba la ventana sino qué parte de ella atendía el
ratón.
