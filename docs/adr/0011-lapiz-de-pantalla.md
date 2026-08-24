# ADR 0011 — El lápiz de pantalla son dos ventanas, y la del trazo deja pasar los clics

- **Fecha:** 2026-08-24
- **Estado:** aceptado
- **Fase:** 4 (HU-13)

## Contexto

HU-13 pide dibujar sobre la pantalla mientras se graba, y pone tres condiciones:
el trazo tiene que **aparecer en el vídeo**, **no bloquear el uso del resto del
escritorio**, y salirse con Esc.

La segunda es la que manda el diseño. Una ventana transparente a pantalla
completa que reciba el ratón bloquea el escritorio entero: mientras esté ahí no
se puede pulsar nada de lo que hay debajo, que es justo lo que se está enseñando
en el vídeo.

## Decisión

### La ventana del trazo deja pasar los clics, salvo mientras se dibuja

Windows tiene la pieza exacta: `WS_EX_TRANSPARENT`, que Tauri expone como
`set_ignore_cursor_events`. Con ella la ventana existe para los ojos y no para el
ratón: los clics van a lo que hay debajo como si no estuviera.

El lápiz se enciende y se apaga. Apagado —que es como se abre— el escritorio se
usa con normalidad y lo dibujado se sigue viendo hasta que se desvanece.

### Y por eso los mandos van en otra ventana

Una ventana que deja pasar los clics tampoco recibe los suyos: sus botones
dejarían de responder en cuanto se apagara el lápiz, y no habría forma de volver
a encenderlo.

Así que los mandos —encender, color, grosor, borrar, salir— viven en una segunda
ventana pequeña que nunca pasa los clics. Es lo que permite que el interruptor
siga estando al alcance con el lápiz apagado.

### Los trazos se desvanecen solos

Dibujar sobre la pantalla sirve para señalar algo *ahora*. Si el trazo se
quedara, a los diez segundos la pantalla sería una maraña de marcas viejas
tapando lo que se explica, y el usuario tendría que acordarse de borrar.

Cada trazo se queda entero un segundo y medio y se va en dos. Un trazo que aún se
está dibujando no se desvanece por mucho que se tarde en soltarlo.

### Sale en el vídeo sin hacer nada

La grabación captura el monitor con Windows Graphics Capture, y estas ventanas
están en el monitor. No hace falta componer nada ni avisar al grabador.

Comprobado sobre el MP4: extrayendo un fotograma por segundo, el trazo aparece en
tres de ellos —51, 88 y 101 de 101 puntos muestreados a lo largo de la recta— y
desaparece después, que es exactamente el desvanecido.

## Consecuencias

- Hay que encender el lápiz antes de dibujar. Es un clic de más y es lo que hace
  que el escritorio siga siendo usable, que era el criterio.
- **El comando que abre las ventanas tiene que ser asíncrono.** Crear una ventana
  desde un comando síncrono bloquea el hilo principal de Tauri y la llamada no
  vuelve nunca; se vio colgando la aplicación en la primera prueba. Al overlay de
  selección le pasa lo mismo y por eso también lo es.
- Los mandos tapan una franja de la pantalla. Van centrados abajo, algo por
  encima de la barra de tareas, que es donde menos estorban; y salen en el vídeo,
  igual que el trazo.
- El trazo no se guarda en ninguna parte: existe mientras se ve. Quien quiera
  conservarlo tiene el vídeo.
