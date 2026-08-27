# Incidencia 0005 — No se podía cambiar el tamaño de las figuras

- **Abierta:** 2026-08-27
- **Estado:** cerrada, con prueba de uso verificada al revés
- **Reportado por:** el usuario: «no puedo cambiar de tamaño a las figuras cuando
  estoy en la sección de anotar».

## La causa

El manejador de selección vive en el escenario y decide así:

```js
const anotacion = golpeado !== target && golpeado.name() === 'annotation'
  ? golpeado.id()
  : null
selectedId = anotacion
```

O sea: **todo lo que no sea una anotación se toma por un clic en el fondo**, y el
fondo deselecciona.

Los tiradores del transformador no son anotaciones. Se llaman, por ejemplo,
`bottom-right _anchor`. Así que pulsar uno soltaba la selección, el transformador
se despegaba, y el arrastre para estirar no llegaba a empezar.

Medido antes del arreglo:

```
2. seleccionada:  {"ancho":546,"alto":422,"seleccionados":1}
3. tirador:       {"nombre":"bottom-right _anchor"}
4. tras estirar:  {"ancho":546,"alto":422,"seleccionados":0}
```

Ni cambió de tamaño ni quedó nada seleccionado. Después:

```
4. tras estirar:  {"ancho":799,"alto":618,"seleccionados":1}
```

## El arreglo

Una salida temprana: si lo pulsado está en la capa de interfaz —donde vive el
transformador— el manejador no toca la selección. Pulsar un tirador es empezar a
redimensionar, no elegir otra cosa.

Es el tercer defecto seguido del mismo manejador, y conviene decirlo: concentrar
la selección en un solo sitio fue lo correcto —antes había dos que discrepaban—
pero ese sitio ve **todos** los clics del escenario, y cada cosa que no es una
anotación hay que tratarla a propósito.

## La prueba

`tools/pruebas-de-uso.mjs` gana un caso: dibujar, seleccionar, arrastrar el
tirador de la esquina y comprobar que el tamaño cambia. Verificada al revés:
quitando la salida temprana dice

```
arrastrar el tirador no cambió el tamaño: sigue en 640x385
```

## Y la batería dejó de ser inestable

Escribiendo este caso salió por fin la causa del ruido que arrastraban las
pruebas del editor: **se medía el lienzo antes de que terminara de dimensionarse**.
Aparece pequeño y crece en varios pasos; cogiendo un tamaño intermedio, todas las
coordenadas salen mal —el rectángulo se dibuja diminuto, el tirador cae donde no
toca— y el fallo que sale no habla de la aplicación.

Ahora se espera a que el ancho **deje de cambiar** en vez de a que supere un
umbral. Con eso, tres pasadas seguidas de las nueve pruebas en verde, donde antes
fallaba la mitad.
