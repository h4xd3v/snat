# Incidencia 0004 — Las figuras se dibujaban pero no se movían

- **Abierta:** 2026-08-27
- **Estado:** cerrada, con la prueba verificada al revés
- **Reportado por:** el usuario: «puedo generar figuras en anotar pero no puedo
  moverlas, se queda fijo».

## Lo que había pasado antes

En la incidencia 0003 se arregló que seleccionar no hiciera nada. La prueba que
se escribió entonces comprobaba que el botón «Borrar» se habilitaba al pulsar una
figura, y **se dejó fuera la comprobación de que se moviera**: la medida salía
inestable y se quitó el aserto en vez de arreglarlo.

Justo eso era lo que seguía roto.

Es la peor forma de fallar una prueba: no que no exista, sino que exista, pase, y
no mire lo que importa.

## La causa

Pulsar una figura marcaba la selección. La selección era una dependencia del
efecto que **reconstruye la escena entera**, y `render()` empieza por
`shapeLayer.destroyChildren()`.

O sea que el nodo que el usuario tenía bajo el ratón desaparecía en mitad del
`mousedown`, y Konva se quedaba sin nada que arrastrar. Trazado:

```
con el botón pulsado: {"mismoNodo":false,"conservaMarca":false,"arrastrando":false,
                       "eventos":["mousemove","mousedown target=Rect"]}
a mitad del arrastre:  {"arrastrando":false,"x":743,"eventos":[... sin dragstart]}
al final:              {"x":743}
```

Ni un `dragstart`. La figura se quedaba exactamente donde estaba.

Tras separar reconstruir de marcar la selección:

```
con el botón pulsado: {"mismoNodo":true,"conservaMarca":true,...}
a mitad del arrastre:  {"arrastrando":true,"x":1040,"eventos":[...,"dragstart","dragmove",...]}
al final:              {"x":1040,"eventos":[...,"dragend"]}
```

### El arreglo, y el intento fallido

Se separó en dos efectos: uno rehace la escena cuando cambia lo que hay que
dibujar; otro solo marca qué está seleccionado y qué se puede arrastrar, sin
tocar los nodos.

El primer intento **no funcionó**, y merece quedar escrito: el efecto de
reconstrucción llamaba al final a `syncSelection()`, y esa función lee `selected`,
que se deriva de `selectedId`. Con eso la selección volvía a ser una dependencia
de la reconstrucción y el defecto seguía igual. Los dos efectos tienen que estar
de verdad separados, no encadenados.

## Por qué la prueba no lo vio

Esta es la parte que más enseña. La prueba escrita en 0003, además de no
comprobar el movimiento, hacía esto:

1. Elegir «Seleccionar».
2. **Pulsar la figura** para seleccionarla.
3. Arrastrarla.

Ese camino **funciona incluso con el defecto**: el clic del paso 2 provoca la
reconstrucción, y en el paso 3 la selección ya no cambia, así que no se rehace
nada y el arrastre sobrevive.

Una persona no hace eso. Pulsa y arrastra de una vez.

Comprobado: con la prueba escrita así, volver a juntar los efectos —es decir,
reintroducir el defecto— la dejaba **en verde**. Reescrita para pulsar y
arrastrar en un solo gesto, dice:

```
arrastrar la figura no la movió: sigue en (120, 90)
```

Una prueba de uso que no reproduce el gesto del usuario no es una prueba de uso.

## De paso

El puntero pasa a «mover» al pasar por encima de una figura arrastrable. Sin eso
no había forma de saber que se podía coger: una figura se ve igual en modo
selección que dibujando.

## Un segundo defecto, encontrado por el camino

El manejador del evento «captura hecha» hacía `editing = config.output.openEditor`.
Con esa opción desactivada —que es como viene—, **una captura que llegara mientras
se estaba anotando cerraba el editor** y se perdía lo hecho. Basta con pulsar
Impr Pant sin acordarse.

Ahora solo abre: `if (config?.output.openEditor) editing = true`. Cerrarlo es cosa
del usuario, con su botón.

## Y una lección sobre medir

Durante un buen rato pareció que dibujar estaba roto: la prueba decía «no hay
ninguna anotación» tres intentos seguidos, y una traza manual lo confirmaba.

No lo estaba. `Konva.stages` **acumula todos los escenarios que se han creado**, y
el editor crea uno cada vez que se abre. Todo lo que se estaba midiendo salía de
`stages[0]`, que para entonces era un escenario muerto de una sesión anterior:

```
{"antes":2,"despues":2,"vivos":[false,true]}
```

La medida hay que tomarla del escenario cuyo contenedor sigue en el documento.
Un buen rato persiguiendo un defecto que estaba en el instrumento, no en lo
medido.

## Lo que queda

Las pruebas de uso siguen siendo inestables: alrededor de la mitad de las pasadas
falla en algún caso del editor. Los reintentos, las esperas por tamaño, el
enfoque explícito y el escenario vivo lo han mejorado mucho y **no lo han
resuelto**.

Sirven para lo que se escribieron —reproducen los defectos y los cazan al
revertir el arreglo— pero **no son todavía una puerta de calidad fiable**: un
fallo aislado merece una segunda pasada antes de creérselo. Dejarlo dicho es más
útil que seguir puliéndolas indefinidamente.
