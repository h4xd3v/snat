# ADR 0007 — Quitar un objeto rellena por difusión y deja una imagen nueva

- **Fecha:** 2026-08-22
- **Estado:** aceptado
- **Fase:** 5 (HU-20)

## Contexto

Una captura buena se tira muchas veces por una sola cosa: un aviso del sistema
que saltó, un nombre de usuario, un icono que sobra. Quitar eso es la última
historia de la fase 5.

Es distinta de todo lo que hay en el editor hasta ahora: las anotaciones se
dibujan **encima** y por eso son no destructivas. Aquí hay que cambiar los
píxeles de debajo, porque el resultado tiene que parecerse a lo que había detrás
del objeto, no a un parche.

## Decisión

### El relleno se deduce de los cuatro bordes

Cada píxel de la zona se calcula mezclando los cuatro píxeles del borde que le
tocan —el de su fila a izquierda y derecha, el de su columna arriba y abajo—,
pesados por lo cerca que están.

Se prefiere a rellenar con el «color dominante» del entorno, que era la otra
opción del plan, porque:

- sobre un fondo liso los cuatro bordes coinciden y el resultado es **ese color
  exacto**, que es literalmente el criterio de aceptación;
- sobre un degradado —las superficies de Windows llevan muchos— interpola en vez
  de estampar un tono plano, que es donde el color dominante se delata.

Lo que no hace es inventar textura: sobre una fotografía queda un manchón suave.
Clonar de otra parte o un modelo darían más, y ninguno cabe en lo que se pedía.

### El borde se mide con la mediana de una ventana, no píxel a píxel

La primera versión tomaba el píxel de al lado tal cual. Probándolo en la
aplicación sobre una consola, el relleno salió **a rayas**: el rectángulo que el
usuario arrastra corta renglones de texto, y los píxeles de letra que quedan
justo en el borde se estiran por toda la columna.

Ahora cada punto del borde es la mediana de trece píxeles a lo largo de ese
borde. Un trazo de letra ocupa uno o dos de trece y pierde la votación; un
degradado, que cambia poco a poco, la gana en cada punto. Las rayas
desaparecieron.

### Deja una imagen nueva, y el documento dice cuál

El comando escribe una copia retocada en `%TEMP%\snat` y devuelve su ruta. El
documento del editor gana un campo `base` que dice qué imagen hay que pintar
debajo.

Con eso, deshacer no necesita **nada**: el documento anterior del historial ya
apunta a la imagen anterior, que sigue en su sitio porque no se sobrescribe
ninguna. Es la misma propiedad que ya daba guardar documentos enteros en vez de
operaciones inversas (ver [ADR 0003](0003-editor-de-anotaciones.md)), extendida a
los píxeles.

La alternativa —modificar la vista previa en el sitio— habría exigido guardar
copias de seguridad a mano y una operación inversa que se puede implementar mal.

### Recortar y quitar comparten el modo de elegir zona

Las dos piden lo mismo: arrastra un rectángulo sobre la imagen. Sólo se
diferencian en qué pasa al confirmar, así que comparten estado en vez de
duplicar el arrastre.

Lo que **no** comparten es el velo: al recortar va por fuera, porque lo que hay
que ver con claridad es lo que se queda; al quitar va por dentro, porque lo que
hay que ver es lo que se va.

## Consecuencias

- Cada «quitar» deja un PNG más en `%TEMP%\snat`. Se limpian al arrancar, como
  el resto de vistas previas.
- Quitar dos veces seguidas encadena: la segunda parte de la imagen que dejó la
  primera. Deshacer las va desandando una a una.
- Sobre texto denso el relleno es bueno pero no perfecto: si el borde corta una
  línea horizontal larga —una regla, un subrayado—, esa línea sí se estira,
  porque a lo largo del borde es mayoría y la mediana la elige. Arrastrar un
  poco más ancho lo resuelve.
- Al vivir la imagen en el documento, cualquier operación futura que necesite
  cambiar píxeles —efectos, lienzo extendido— ya tiene dónde apoyarse.
