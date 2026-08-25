# ADR 0013 — La cámara se compone al escribir, sobre el fotograma más reciente

- **Fecha:** 2026-08-25
- **Estado:** aceptado
- **Fase:** 4 (HU-09)

## Contexto

HU-09 pide superponer la cámara web a la grabación, y pone dos condiciones: que
**no se desincronice**, y que se pueda **mover y cambiar de tamaño antes de
empezar**.

La grabación ya tenía tres hebras (ADR 0004): la captura de pantalla deja el
último fotograma en un hueco compartido, y un escritor los va soltando a FFmpeg a
cadencia constante. La cámara es una cuarta fuente, con su propio ritmo y sin
forma de acompasarse a las otras dos.

## Decisión

### El último fotograma, no una cola

La cámara y la pantalla van a cadencias distintas y no se pueden sincronizar: una
entrega cuando el sensor termina, la otra cuando el escritorio cambia. Encolar
los fotogramas de la cámara para emparejarlos uno a uno con los del vídeo
acabaría con una cola que crece —o que se vacía— y con la cara cada vez más
retrasada respecto a lo que se enseña. Que es justo el riesgo que la historia
nombra.

Se guarda **solo el último**. Cada fotograma del vídeo compone el que haya en ese
momento, o sea como mucho uno de cámara de antigüedad: a 30 fps, 33 ms. Por
debajo de lo que nadie nota, y sin acumular retraso por larga que sea la
grabación.

Es exactamente el trato que la captura de pantalla ya le daba a los suyos, así
que no hay una segunda idea que entender.

### Se compone en el escritor, no en la captura

Poner la cara sobre el fotograma según llega parece lo natural, pero la captura
entrega a la cadencia del escritorio —que puede ser 60 o 120 Hz— y el vídeo se
escribe a 30. Componer en la captura sería dibujar el doble o el cuádruple de
veces para el mismo resultado.

En el escritor se dibuja una vez por fotograma **escrito**. Y va detrás de la
comprobación de tamaño: componer sobre un fotograma que se va a descartar es
trabajo tirado.

### El sitio y el tamaño se guardan en porcentaje

La anchura de la cámara se guarda como porcentaje de la del vídeo, no en píxeles:
así el ajuste vale igual en un monitor 4K que en uno de portátil. Y entero en vez
de decimal porque es lo que enseña la interfaz, y un decimal en un archivo de
configuración acaba con ruido detrás de la coma que nadie pidió.

Hay un mínimo en píxeles además del porcentaje. Con una región recortada a mano
de doscientos píxeles, el veinte por ciento son cuarenta, y por debajo de eso no
se distingue una cara: no se compone, porque dibujar algo que no se ve cuesta
tiempo por fotograma a cambio de nada.

## La composición se puede probar sin cámara

El equipo donde se escribió esto no tiene ninguna conectada. Y aun teniéndola,
una prueba que dependa de lo que enfoque una webcam no puede afirmar nada sobre
los píxeles del resultado.

Lo que de verdad puede romperse no es el controlador, sino la línea del escritor
que mezcla las dos imágenes: basta escribir un byte de más para que FFmpeg parta
los fotogramas siguientes por donde no toca y el vídeo entero salga torcido.

Por eso la fuente de fotogramas está detrás de un rasgo, `camera::Feed`. La
cámara es una implementación; una que entregue un color plano es otra. Con ella
se graba la pantalla de verdad, se compone, y se miran los píxeles del MP4
resultante: que el recuadro está en su esquina, que mide lo que se pidió, que el
círculo no llena su cuadrado, y que sin cámara no aparece.

Queda sin cubrir la llamada al controlador, que sin hardware no hay forma de
ejercitar. Lo que sí se ejercita es la enumeración —`available()` habla con Media
Foundation de verdad— y que abrir una cámara que no existe falle rápido y con un
motivo, en vez de colgarse.

## Consecuencias

- La cámara **no se enciende sola**: hay que marcarla. Encender una webcam sin
  que se haya pedido es de las cosas que más asustan de un programa.
- Si la cámara no se puede abrir —lo habitual, que la tenga cogida una
  videollamada— se anota el motivo y se graba sin ella. Lo que el usuario pidió
  sigue siendo grabar la pantalla.
- Se le pide 720p a 30 fps y no lo máximo que dé el sensor: la cámara se ve a un
  quinto de la anchura, así que pedir 4K sería decodificarlo entero por fotograma
  para tirar el 96 % al reducirlo.
- La posición y el tamaño se eligen **antes** de grabar y no cambian durante. Es
  lo que pide la historia, y evita tener que reconciliar un cambio a mitad con
  los fotogramas ya escritos.
- El apartamento COM se sostiene igual que para el audio, y por el mismo motivo;
  ver el ADR 0012 y [`crate::com`].

## Medido

Grabando la pantalla real con una fuente de color plano superpuesta, y mirando un
fotograma extraído del MP4:

| Comprobación | Resultado |
| --- | --- |
| El recuadro está en la esquina pedida | sí, en (1417, 798) de 1610×920 |
| Cambiar de esquina lo mueve | sí, y deja vacía la anterior |
| El ancho es el pedido | 636 px medidos sobre 644 pedidos |
| El círculo no llena su cuadrado | sí: centro pintado, esquina no |
| Sin cámara no aparece nada | 0 píxeles del color de la fuente |
