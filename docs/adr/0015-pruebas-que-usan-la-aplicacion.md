# ADR 0015 — Hay un tercer nivel de pruebas que usa la aplicación construida, y cuenta aparte

- **Fecha:** 2026-08-27
- **Estado:** aceptado
- **Fase:** transversal

## Contexto

El proyecto tenía 847 pruebas y las 30 historias en verde cuando el usuario
empezó a reportar defectos usando el programa:

- la última captura no se veía;
- la vista previa tenía un marco que no encajaba con la imagen;
- las figuras del editor no se podían mover;
- ni cambiar de tamaño;
- el campo de texto no dejaba escribir;
- guardar tras anotar fallaba siempre;
- el monitor se llamaba «Unknown Monitor 65537»;
- capturar una región parecía cerrar el programa.

Ninguna prueba falló por ninguno de esos ocho. Su juicio sobre la calidad de las
pruebas —«de muy bajo estándar»— era correcto, y merece una explicación
estructural y no una disculpa.

Las 847 pruebas comprobaban **funciones**. `createAnnotation` devuelve la figura
correcta; `applyTransform` aplica la escala; el comando de guardado escribe los
bytes que recibe. Todas ciertas. Y todos los defectos vivían en el hueco entre
ellas: un selector de Konva que no encontraba el nodo, un `blur` que mataba el
campo recién creado, una directiva CSP que hacía que los bytes dejaran de ser
bytes al cruzar la frontera, un `flex: 1` sin altura contra la que resolverse.

El hueco no es un descuido puntual. Es lo que una prueba unitaria **no puede**
ver por definición: la unidad funciona, el montaje no.

## Decisión

### Un tercer nivel, que abre la aplicación

`tools/pruebas-de-uso.mjs` arranca contra la aplicación ya construida, con su
ventana abierta y en primer plano, y la conduce por el protocolo de depuración
de Chrome: pulsa botones de verdad, arrastra el ratón de verdad, y mide lo que
queda dibujado.

No sustituye a las otras dos. Son pocas y lentas —nueve casos frente a
ochocientas y pico— y cubren exactamente lo que las otras no pueden.

### Se ejecutan contra el `.exe`, no contra `tauri dev`

Todo lo de la sesión en que aparecieron estos defectos se había verificado en
modo desarrollo, **donde no hay CSP**. Medido: `{"origen":"http://localhost:1420",
"csp":null}`. El fallo de guardar tras anotar solo existía en la versión
construida, y no había forma de verlo desde donde se estaba mirando.

### Cada caso declara su criterio de aceptación

```js
prueba(
  'una figura seleccionada se puede redimensionar',
  'HU-15: cada anotación se puede seleccionar, mover y borrar',
  async (app) => { … },
)
```

De ahí sale la historia, sin tabla intermedia que mantener.

### Cuentan en una columna propia del libro

`tools/trazabilidad.py` las lee como una tercera fuente y el libro las saca en
«Pruebas de uso», separadas del recuento general.

Juntarlas habría sido peor que no tenerlas: una historia con 120 pruebas
unitarias y ninguna de uso quedaría indistinguible de una con 111 y 9, y esa
diferencia es justo la que importa. En ámbar cuando el número es cero, porque es
una deuda conocida y no un fallo.

### Cada caso nuevo se verifica al revés

Un caso que pasa no demuestra nada hasta que se ha visto fallar. Antes de darlo
por bueno se revierte el arreglo y se comprueba que la prueba lo dice, con el
mensaje que dice.

Esto salió de dos errores propios, y los dos habrían pasado el filtro sin él:

- una prueba que afirmaba `assert_eq!(cero.frame_bytes(), 0)` —o sea, que
  aseguraba que el defecto seguía ahí—;
- una prueba de movimiento que pulsaba para seleccionar y **luego** arrastraba,
  que es el camino que sí funcionaba, y por eso pasaba en verde con el defecto
  delante.

## Consecuencias

**A favor.** Los ocho defectos tienen ahora una prueba que los ve. La batería
encontró además, escribiéndola, la causa de la inestabilidad que arrastraban las
pruebas del editor: se medía el lienzo antes de que terminara de dimensionarse.

**En contra.** Necesitan una ventana abierta, así que no se encadenan solas en
`tools/valida-todo.sh`: si no hay ninguna escuchando, el guion avisa y sigue. Un
libro construido sin ellas dice la verdad —cero en la columna de uso— pero es
una verdad más pobre.

**Pendiente, y conviene tenerlo escrito.** Medido en la primera ejecución con la
columna puesta: nueve casos que cubren **cuatro** historias de treinta.

    HU-01 (2)  HU-02 (1)  HU-15 (5)  HU-25 (1)

Las otras veintiséis salen en ámbar. No es casualidad que las cuatro cubiertas
sean donde el usuario encontró defectos: la batería se escribió persiguiéndolos.
Es por dónde empezar y no donde tiene que quedarse; el objetivo es un caso por
criterio de aceptación.
