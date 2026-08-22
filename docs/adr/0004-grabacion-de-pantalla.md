# ADR 0004 — La grabación bombea fotogramas a un FFmpeg externo

- **Fecha:** 2026-08-21
- **Estado:** aceptado
- **Fase:** 4a (HU-08)

## Contexto

Grabar la pantalla es capturar muchas veces por segundo y comprimir el resultado
a un formato que se pueda reproducir. Las dos mitades tienen problemas distintos.

**La captura.** El motor de imagen fija (`xcap`, ver [ADR 0001](0001-motor-de-captura.md))
monta y desmonta una sesión de Windows Graphics Capture en cada llamada. Medido
en la máquina de desarrollo: **77 ms por fotograma, o sea 13 fps**. Suficiente
para una captura suelta, inservible para vídeo.

**La compresión.** H.264 en tiempo real no es algo que se improvise, y las
bibliotecas que lo hacen bien son de C.

Hay además un problema que no es evidente hasta que se prueba: **Windows
Graphics Capture no entrega fotogramas a cadencia fija**. Solo avisa cuando algo
cambia en pantalla. Un escritorio quieto no produce ninguno.

## Decisión

Tres piezas y tres hebras:

1. **Captura**: `windows-capture` mantiene la sesión abierta y entrega
   fotogramas por callback, en BGRA, cuando el escritorio cambia.
2. **Bombeo**: una hebra de Snat toma cada `1/fps` el último fotograma recibido
   y lo empuja, repitiendo el anterior si no llegó ninguno nuevo.
3. **Codificación**: FFmpeg como **proceso acompañante**, comiendo píxeles
   crudos por su entrada estándar y escribiendo el MP4.

La hebra intermedia es la pieza no obvia y la razón de que exista este ADR: sin
ella, diez segundos de pantalla quieta simplemente no existirían en el vídeo, y
todo lo demás iría acelerado. Convertir un flujo irregular en uno de cadencia
constante es lo único que un MP4 sabe reproducir a la velocidad correcta.

## Alternativas descartadas

- **Enlazar FFmpeg como biblioteca.** En Windows obliga a arrastrar toda su
  cadena de compilación, y sus licencias pasarían a afectar al binario de Snat.
  Como proceso aparte, lo único que cruza es un flujo de píxeles por una tubería.
- **El codificador que trae `windows-capture`.** Existe y es cómodo, pero cierra
  la puerta a lo que viene en esta misma fase: mezclar audio (HU-10), componer
  la cámara (HU-09), recortar y exportar a GIF (HU-11, HU-12). Todo eso es
  precisamente lo que FFmpeg hace de serie.
- **Seguir con `xcap` y aceptar 13 fps.** El número lo decide, no la opinión.
- **Dejar que FFmpeg deduzca la cadencia** con marcas de tiempo por fotograma
  en vez de bombear a ritmo fijo. Es más elegante sobre el papel, pero exige que
  el reloj de la captura y el del contenedor coincidan; el bombeo a cadencia
  constante da el mismo resultado con una hebra que se entiende de un vistazo.

## Consecuencias

**A favor.** Todo lo que venga después de esta fase —audio, cámara, GIF,
recorte— es añadir argumentos a una orden que ya funciona, no reescribir el
codificador.

**En contra.** Snat depende de un binario externo de unos ochenta megas que no
se versiona en el repositorio. Se resuelve la primera vez que hace falta: si el
sistema ya tiene FFmpeg en el `PATH` se usa ese, y si no, se descarga. Sin
conexión y sin FFmpeg no hay grabación, y eso hay que decirlo en la interfaz.

**Lo que la pausa significa.** Pausar deja de bombear y la captura sigue. El
tramo pausado **no llega a FFmpeg y por tanto no sale en el vídeo**: reanudar
continúa justo donde se dejó. Es lo que se espera de una pausa —no una
congelación grabada— y por eso el cronómetro que ve el usuario descuenta ese
tiempo.

## Lo que se aprendió al probarlo

- **El borde de captura no siempre se puede quitar.** El ADR 0001 lo anticipaba
  para «Windows 10 anterior a 20H1», pero la máquina de desarrollo (10.0.19043)
  también rechaza `SetIsBorderRequired`, y no con un aviso: hace fallar la sesión
  entera. Ahora se intenta quitarlo y, si el sistema se niega, se graba con
  borde. Grabar con borde es peor que sin él e infinitamente mejor que no
  grabar.
- **`yuv420p` hay que pedirlo explícitamente.** Sin fijarlo, x264 puede elegir
  `yuv444p`, que produce un archivo válido que muchos reproductores no abren.
- **Las dimensiones impares tumban la codificación.** `yuv420p` submuestrea el
  color a la mitad en ambos ejes, y una ventana puede medir 1063 px de ancho. Se
  recorta al par inferior con un filtro.
