# ADR 0012 — El audio se graba aparte y se une al final, y el del sistema sale del modo escucha de WASAPI

- **Fecha:** 2026-08-25
- **Estado:** aceptado
- **Fase:** 4 (HU-10, HU-14)

## Contexto

HU-10 pide grabar el micrófono y el sonido del sistema, poder activarlos por
separado, y que **el audio no se desincronice en grabaciones largas**.

El grabador ya empujaba fotogramas crudos a un FFmpeg por la entrada estándar
(ADR 0004). Lo más corto habría sido decirle a ese mismo FFmpeg que abriera
además los dispositivos de audio y lo mezclara todo de una pasada.

## Decisión

### El sonido del sistema sale de WASAPI en modo escucha, no de un dispositivo

FFmpeg sabe grabar audio en Windows por DirectShow, y para el micrófono
bastaría. Pero **el sonido del sistema no es un dispositivo**: existe solo si el
fabricante dejó activado un «Stereo Mix». Enumerando los dispositivos en el
equipo de desarrollo aparece exactamente uno:

```
"Microphone (High Definition Audio Device)" (audio)
```

No hay más. Sin un cable virtual instalado a mano, por DirectShow la historia no
se puede cumplir.

Lo que sí existe siempre es el *modo escucha* de WASAPI: abrir el punto de
**reproducción** como si fuera de captura y recibir lo que se está mandando a los
altavoces. Es software puro, no necesita hardware ni permisos especiales, y
funciona en cualquier Windows 10 o posterior.

Puestos a hablar WASAPI, el micrófono sale gratis: es la misma secuencia sobre el
punto de captura, sin la bandera de escucha. Una ruta de código y no dos.

### Cada fuente va a su WAV y se une al vídeo al cerrar

El audio no viaja por la tubería de los fotogramas. Cada fuente se escribe a su
propio WAV mientras dura la sesión y, al parar, se juntan con el vídeo en una
pasada de multiplexado con `-c:v copy`.

Cuesta un archivo intermedio y una pasada más, y a cambio:

- **La sincronía se arregla al final, no durante.** Al cerrar ya se sabe cuánto
  dura de verdad el vídeo y cuánto el audio. En una sola pasada habría que
  acertar a la primera.
- **Un fallo del audio no se lleva el vídeo.** Si el micrófono desaparece a
  mitad, queda su WAV a medias y la grabación entera; con una sola pasada FFmpeg
  se cae y no queda nada. Por eso una fuente que no abre se anota y se sigue: lo
  que el usuario pidió era grabar la pantalla.
- **El vídeo no se recodifica.** `-c:v copy` copia el flujo tal y como salió del
  grabador: no hay una segunda pérdida encima de la primera.

## Lo que costó que no se desincronizara

El criterio de aceptación no se demuestra con asertos sobre argumentos de FFmpeg.
Hicieron falta cuatro arreglos, y los cuatro salieron de **medir el archivo**, no
de leer el código.

### El silencio no viene solo

Un punto de reproducción en modo escucha **no entrega nada** mientras no suena
nada: no manda ceros, manda cero paquetes. Concatenar lo que llega daría diez
segundos de audio en una grabación de treinta con diez de música, y todo lo
demás sonaría adelantado.

Por eso el bucle no escribe «lo que llega» sino «lo que toca»: mide el tiempo
transcurrido, calcula cuántos instantes debería haber y rellena el hueco con
silencio. Medido: doce segundos de grabación sin que sonara nada dan 11,95 s de
archivo.

### El reloj arranca al pedirlo, no al obtenerlo

Abrir un micrófono tarda cerca de un segundo. Con el reloj puesto después, al
archivo le faltaba ese trozo por delante: 10,95 s de audio en 12,25 s de reloj.
Anclando el reloj al momento en que se pide grabar, el hueco lo tapa el mismo
relleno de silencio.

### Las dos fuentes no van a la misma frecuencia

En este mismo equipo el micrófono va a 44,1 kHz y el punto de reproducción a 48.
`amix` rechaza entradas que no coinciden, así que la cadena remuestrea cada pista
antes de mezclarlas. Se descubrió porque una prueba daba por hecha la frecuencia
y acusó de un desfase de un segundo a un audio que estaba en hora.

### El vídeo también iba corto

El escritor de fotogramas repartía la puesta al día en tandas de un segundo pero
**descartaba lo que no cabía**: cuarenta segundos de reloj daban treinta de
vídeo. Sin audio eso solo se notaba en el contador; con audio separa el sonido de
la imagen, porque el sonido sí llega en tiempo real. Ahora la deuda se conserva,
y solo se suelta —con un aviso— si el retraso pasa de dos segundos, que es
cuando el equipo ya no da para codificar en tiempo real.

## El apartamento COM no puede atarse a la hebra del audio

Lo evidente es que la hebra de captura llame a `CoInitializeEx` y a
`CoUninitialize` al terminar. Rompe el programa: **la grabación siguiente se cae
con una violación de acceso**, reproducible, y también si se omite el cierre. El
fallo solo aparece cuando la hebra del audio vive a la vez que una sesión de
captura de pantalla y muere después; ni el audio solo ni la captura sola lo
provocan.

`CoIncrementMTAUsage` es la pieza que Windows ofrece para esto: declara que el
proceso quiere un apartamento multihebra y lo mantiene en pie sin atarlo al ciclo
de vida de ninguna hebra. Se pide una vez y no se deshace.

## En una narración manda el vídeo, no el más corto

HU-14 reutiliza estas mismas piezas —la captura WASAPI y el multiplexado— para
grabar la voz sobre un montaje ya hecho. El encaje, en cambio, es el contrario.

En una grabación de pantalla la imagen y el sonido empiezan a la vez: si uno se
queda corto es que algo falló, y se recorta al más corto. En una narración el
vídeo ya existe y **manda**. Quien narra puede callarse a mitad, y con un
`-shortest` a secas el montaje se quedaría en los segundos que se habló: se
perderían las últimas imágenes por haber dejado de hablar.

Por eso [`mux::Fit`] tiene dos modos. En el de narración se añade `apad`, que
alarga el sonido con silencio sin límite, y es `-shortest` quien pone el final
por donde acaba el vídeo. Medido en la aplicación: cortando la narración en el
segundo 1,73 de un montaje de seis, el archivo sigue durando 6,000 s.

El multiplexado solo se queda con el flujo de imagen del original, así que
narrar por segunda vez **sustituye** la toma anterior en vez de acumular pistas.
Es lo que se espera: si no ha salido bien, se repite.

## Consecuencias

- Grabar con sonido deja dos archivos temporales junto al vídeo mientras dura la
  sesión. Se borran al multiplexar, y también si el multiplexado falla.
- Con las dos fuentes marcadas el resultado lleva **una sola pista** mezclada, no
  dos. Un reproductor corriente solo suena la primera, así que dejarlas separadas
  perdería una.
- El sonido no se graba salvo que se pida: una grabación de pantalla que capte
  sin avisar lo que se dice delante del portátil sería una sorpresa desagradable.
- La mezcla usa `normalize=0`. Sin eso `amix` reparte el volumen entre las
  entradas y la narración se oiría a la mitad.

## Medido

Con una grabación de un minuto, comprobada con `ffprobe`:

| Caso | Vídeo | Audio |
| --- | --- | --- |
| Sonido del sistema | 59,90 s | 59,88 s |
| Micrófono y sistema (una pista) | 59,90 s | 59,88 s |
| Pausando cinco segundos a mitad | 10,00 s | 9,98 s |
| Sin marcar ninguna fuente | sí | no hay pista |

Y sobre un montaje de seis segundos narrado solo durante los dos primeros:
imagen 6,000 s, voz 5,995 s en una única pista.
