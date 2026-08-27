# Incidencia 0006 — El marco de la última captura no encajaba con la imagen

- **Abierta:** 2026-08-27
- **Estado:** cerrada, con prueba de uso verificada al revés
- **Reportado por:** el usuario: «la sección de última captura tiene un
  rectángulo que no va acorde con la imagen que se toma, el rectángulo está fijo
  y la imagen que se toma abarca más de ese tamaño».

## La causa

El marco llevaba `flex: 1`:

```css
.frame {
  display: flex;
  flex: 1;
  min-height: 0;
}
```

`flex: 1` reparte el **hueco sobrante** del contenedor, y para que sobre algo el
contenedor necesita una altura definida. Aquí la cadena entera —`.panel`,
`.result`, `.preview`— es columna flexible sin ninguna altura propia, así que no
hay hueco que repartir: el marco se queda en su base, que con `min-height: 0` es
cero, más el relleno.

Resultado medido en la aplicación, tras una captura:

```json
{"marco":{"w":1021,"h":26,"x":32,"y":585},
 "img":  {"w":748,"h":374,"x":168,"y":411}}
```

Una tira de 26 px de alto, con la imagen de 374 px empezando 174 px por encima
del marco y terminando muy por debajo. De ahí la descripción exacta del usuario:
un rectángulo fijo, y la imagen abarcando más.

## El arreglo

Que el marco se ajuste a lo que enmarca, en vez de a lo que sobre:

```css
.frame {
  flex: none;
  align-self: center;
  max-width: 100%;
}
```

Con `flex: none` el marco mide su contenido —la imagen más el relleno— sea cual
sea el tamaño de la captura, y `align-self: center` evita que se estire a lo
ancho de la columna. La imagen sigue limitada por `max-height: 52vh`, así que el
marco crece y encoge con ella pero nunca desborda la ventana.

## Lo que falló en la verificación

Esto es una recaída, y conviene decirlo con claridad.

La imagen no se veía —salía a cero de alto— y lo arreglé poniéndole
`max-height: 52vh`. La prueba de uso que escribí entonces comprobaba que la
imagen midiera más de 50 px de alto y de ancho. Pasaba. Y el defecto seguía ahí,
porque **medía la imagen sola y nunca miró su relación con el marco**.

Es el mismo error que el usuario ya había señalado: la prueba comprueba que algo
existe, no que se vea bien. Un elemento puede estar dibujado, tener el tamaño
correcto, y estar en el sitio equivocado.

La prueba nueva mide las dos cajas y compara:

- la imagen tiene que estar **contenida** en el marco (con 1 px de tolerancia);
- y el marco tiene que **ceñirse** a ella —si es mucho más alto, es el mismo
  defecto por el otro lado.

## Verificación

Con el arreglo, medido en la aplicación tras una captura:

```json
{"marco":{"x":155,"y":585,"w":774,"h":400},
 "img":  {"x":168,"y":598,"w":748,"h":374}}
```

774 × 400 alrededor de 748 × 374: trece píxeles de relleno por lado, que es
`--space-3`. Y desplazando el panel hasta abajo, marco (223–623) e imagen
(236–610) caben enteros en una ventana de 720: no hay nada recortado.

Al revés, restaurando `flex: 1` y `min-height: 0`, falla ese caso y solo ese:

```
FALLA la última captura se ve en su marco
      la imagen (400x300 en 343,448) se sale del marco (1021x26 en 32,585)
```

Restaurado el arreglo, las nueve pasan.

## Una trampa de la verificación, para quien la repita

Restaurar el archivo con `cp` **no despertó al vigilante de Vite**. El servidor
servía el CSS nuevo —comprobado pidiéndoselo— y el navegador seguía con el
viejo, incluso tras recargar ignorando la caché. La prueba seguía fallando y la
lectura fácil era «el arreglo no sirve».

Lo que lo destapó fue comparar las dos puntas en vez de creerse una:

```
servidor:  flex: none
navegador: flex: 1 1 0%   (CSSOM, regla .frame.svelte-1doblao)
```

Si no coinciden, lo que falla es el recargado y no el código. Un `touch` sobre
el archivo disparó el HMR y la regla pasó a `flex: 0 0 auto`. Los cambios
hechos con `sed -i` y con una escritura normal sí lo dispararon; solo el `cp`
no.

Ver `tools/pruebas-de-uso.mjs`, caso «la última captura se ve en su marco».
