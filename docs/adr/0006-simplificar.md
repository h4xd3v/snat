# ADR 0006 — Simplificar separa por diferencia con el fondo, y el fondo es local

- **Fecha:** 2026-08-22
- **Estado:** aceptado
- **Fase:** 5 (HU-19)

## Contexto

Simplificar es sustituir el contenido de una captura por bloques de color: la
maqueta se reconoce, pero no se lee ni un dato. Sirve para ilustrar un flujo con
datos reales sin publicarlos, y para que la ilustración no envejezca cada vez
que cambia un icono.

Detectar «qué hay» en una imagen tiene mucha literatura —segmentación por
bordes, agrupamiento de colores, redes— y casi toda está pensada para
fotografías: con ruido de sensor, iluminación variable y bordes difusos.

## Decisión

Sobre capturas de pantalla nada de eso hace falta. Una interfaz es **superficie
lisa con cosas encima**, sin ruido y sin degradados fuertes, así que basta con:

1. tomar como fondo el color que más se repite,
2. marcar como contenido lo que se aparta de él más de un umbral,
3. coser los tramos horizontales separados por poco —así una palabra sale
   entera y no letra a letra—,
4. unir los tramos de filas consecutivas que se solapan.

El coste es lineal en píxeles: 2250 × 1280 se resuelven en décimas de segundo.

### El fondo no es uno, son varios

La primera versión funcionaba salvo en un caso que salta a la vista: una ventana
del Explorador clara sobre un escritorio oscuro salía como **un único bloque
morado** que se tragaba su contenido. Y es correcto según la regla: comparado con
el fondo del escritorio, la ventana entera es contenido.

Una captura no tiene un fondo, sino varios anidados: escritorio → ventana →
panel. Así que un bloque suficientemente grande se vuelve a analizar **con el
color de fondo que mande dentro de él**, hasta dos niveles. Con eso la ventana
recupera su barra de herramientas y su lista.

Solo se sustituye el bloque por su interior si dentro sale más de una cosa; si
no, un botón liso se convertiría en un botón liso con un botón liso dentro.

### El nivel se ajusta por tamaño mínimo, no agrupando más

Se ofrecen tres niveles —fino, medio y solo bultos— y un solo mando, porque los
cuatro números por separado son fáciles de dejar en una combinación que no
produce nada.

El primer intento hacía «solo bultos» **agrupando más**: hueco horizontal de 18
píxeles y cuatro filas de tolerancia vertical. Sobre una captura real el
resultado fue un rectángulo verde del tamaño del terminal: al tolerar cuatro
filas vacías, todos los renglones de texto se funden en un bloque, y ese bloque
ya no se puede analizar por dentro porque cubre casi todo su propio recorte.
De 587 bloques se pasaba a 19, casi todos inútiles.

Lo que hace falta para «solo bultos» es **descartar lo pequeño**, no fundir lo
grande: mismo agrupamiento, área mínima de 900 px en vez de 40. Medido sobre la
misma captura, los tres niveles dan 676, 587 y 44 bloques, y en los tres se
sigue reconociendo la maqueta.

El contraste no cambia entre niveles: decide qué es contenido, y eso no depende
de lo fino que se quiera el resultado. Mezclarlo haría que subir el detalle
hiciera *desaparecer* el texto gris claro.

### Devuelve bloques, no una imagen

El comando devuelve rectángulos y el editor los añade como anotaciones normales.
Se pueden mover, recolorear o borrar uno a uno, y deshacer la simplificación
entera de una vez. Si devolviera una imagen ya simplificada no habría vuelta
atrás salvo repetir la captura. Es la misma línea que [ADR 0003](0003-editor-de-anotaciones.md).

Los bloques van al **fondo** de la pila de anotaciones: el esquema sustituye a la
imagen, no a las flechas y notas que el usuario ya hubiera puesto encima.

## Consecuencias

- Una captura de 2250 × 1280 da del orden de 700 bloques y tarda ~1,5 s desde
  que se pulsa el botón hasta que el lienzo los enseña. Se ha medido con la
  aplicación delante, no estimado.
- Sobre una **fotografía** no hay fondo que valga: ningún color gana de largo y
  todo se aparta de él. Sin más, saldría un solo bloque del tamaño de la imagen;
  se descarta por tamaño, de modo que el resultado es pobre pero no absurdo.
  Simplificar es para interfaces.
- El umbral de contraste es un compromiso: bajarlo convierte los degradados
  suaves de Windows en bloques, subirlo hace desaparecer el texto gris claro.
  Está expuesto en `SimplifyOptions` por si alguna vez merece un control en la
  interfaz.
- No hay detección de formas: un botón redondeado sale como rectángulo. Es lo
  que se quiere —el esquema es más legible cuanto menos intenta imitar—, pero
  cierra la puerta a distinguir tipos de control sin cambiar el enfoque.
