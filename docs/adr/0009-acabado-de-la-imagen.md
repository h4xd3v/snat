# ADR 0009 — El acabado vive en el documento, y el fondo comparte capa con las anotaciones

- **Fecha:** 2026-08-24
- **Estado:** aceptado
- **Fase:** 2 (HU-22)

## Contexto

HU-22 pide cinco cosas que a primera vista no se parecen: borde, sombra,
esquinas redondeadas, recorte con borde rasgado y resaltador. Las cuatro
primeras se aplican a la imagen entera; la quinta es una herramienta de dibujo
como las demás.

## Decisión

### El acabado no es una anotación

Borde, sombra, esquinas y rasgado no se colocan en un sitio ni se seleccionan:
definen el **marco** de la captura. Así que son un campo del documento
(`Doc.effects`) y no elementos de la lista de anotaciones.

A cambio entran gratis en el historial —cambiar el borde se deshace como se
deshace una flecha— y no hay que inventar una anotación que no se puede mover.

El resaltador sí es una anotación: se arrastra, se selecciona y se borra como un
rectángulo. Es un tipo más, no un caso especial.

### El escenario crece moviendo su origen, no sus capas

El borde y la sombra se salen de la imagen, y lo que se sale del escenario no se
exporta. Hace falta margen alrededor.

Se consigue **desplazando el origen del escenario** (`stage.offset`), no las
capas. Es la diferencia entre que el puntero siga hablando en coordenadas de la
imagen —que es lo que esperan todas las anotaciones ya escritas— o tener que
restar el margen en cada sitio que lee la posición del ratón.

Sin acabado el margen es cero y el escenario mide exactamente lo que la captura,
igual que antes de que existiera esta historia.

### La sombra necesita algo opaco que la proyecte

Una sombra se calcula a partir de lo que se pinta, y recortar una imagen contra
una silueta no pinta nada que la proyecte. Por eso, cuando hay sombra, primero se
rellena la silueta con un color opaco —una «hoja»— y encima se dibuja la imagen.

La hoja no se ve salvo que la captura tenga zonas transparentes, y ahí es lo
correcto: una sombra la proyecta algo opaco. Sin sombra no se rellena, para no
meter blanco donde la captura era transparente.

### El fondo va en la misma capa que las anotaciones

Esto no se decidió sobre el papel: se descubrió midiendo.

El resaltador se dibuja con `globalCompositeOperation: 'multiply'`, que es lo que
hace que el texto de debajo se siga leyendo en vez de quedar tapado por una
mancha de color. Con el fondo en su propia capa **no multiplicaba nada**: cada
capa de Konva es un lienzo aparte, y un modo de fusión solo alcanza a lo que ya
hay en el lienzo donde se dibuja. El resaltador tenía debajo un lienzo vacío.

Se vio comparando el píxel exportado con los dos resultados posibles: salía
exactamente el de superponer, no el de multiplicar. Con el fondo y las
anotaciones en la misma capa, el píxel medido pasó a coincidir con el de
multiplicar.

## Consecuencias

- El fondo se reconstruye en cada redibujado en vez de mutarse, porque su silueta
  la dibuja un `sceneFunc` que depende del recorte (HU-18), del retoque (HU-20) y
  del acabado. Es un nodo por redibujado: nada al lado de las decenas de
  anotaciones que ya se reconstruían.
- El rasgado y las esquinas redondeadas son excluyentes: las dos definen el
  contorno, y combinarlas daría un papel roto con las esquinas limadas. Manda el
  rasgado.
- El rasgado se calcula a partir de la posición de cada vértice, no del azar. Si
  dependiera de `Math.random`, el borde bailaría en cada cambio del documento,
  que es cuando se redibuja.
- El acabado se exporta solo, sin código aparte: la exportación es una foto del
  escenario, y el acabado está en el escenario.
