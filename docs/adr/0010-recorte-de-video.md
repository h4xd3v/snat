# ADR 0010 — Recortar copia los flujos, y para eso hay que grabar con más fotogramas clave

- **Fecha:** 2026-08-24
- **Estado:** aceptado
- **Fase:** 4 (HU-12)

## Contexto

HU-12 pide recortar una grabación por los extremos y quitarle tramos de en
medio, y añade una condición: **por los extremos no debe recodificar**.

Tiene razón de ser. Recodificar un H.264 ya comprimido añade otra capa de
pérdida sobre una imagen que ya la tiene, y tarda lo que dure el vídeo en vez de
lo que tarde el disco.

## Decisión

### Se copian los flujos

Las dos operaciones usan `-c copy`: FFmpeg lee los paquetes y los escribe sin
tocarlos. No hay pérdida y el recorte es prácticamente instantáneo.

### Y por eso se graba con un fotograma clave cada dos segundos

Copiar tiene un precio: **solo se puede cortar en un fotograma clave**, porque
los demás se describen a partir de otro anterior y sin él no significan nada.

Por omisión x264 pone uno cada doscientos cincuenta fotogramas, que a 30 por
segundo son más de ocho segundos. Con eso, pedir un corte en el segundo 5 podía
dar el 0 o el 8, y el recorte dejaba de parecer un recorte.

Así que el codificador de Snat pasa a escribir uno cada dos segundos (`-g`).
Cuesta unos pocos por ciento de tamaño y hace que el mando de HU-12 signifique
algo. Medido después del cambio: pedir del segundo 10 al 20 dio 10,07 s.

Es una decisión de HU-08 tomada por HU-12, y merece estar escrita: quien vea el
`-g` en el codificador no adivinaría de dónde sale.

### Quitar un tramo de en medio es cortar dos veces y pegar

No hay una opción de FFmpeg para «quita del 5 al 9». Se saca el trozo de antes,
el de después y se pegan con el demuxer `concat`, que junta archivos sin
recodificar siempre que compartan códec y parámetros —y aquí los comparten,
porque salen del mismo vídeo—.

Si el tramo llega a un extremo no hay nada que pegar y basta con quedarse con el
otro lado, sin archivos intermedios.

### El original nunca se toca

El resultado sale al lado, con sufijo `_recorte` o `_cortado`. Un recorte mal
hecho sin poder volver atrás es peor que no tener recorte.

## El fallo que apareció al montar la línea de tiempo

El control se acotaba con la duración que ya devolvía la grabación, y en la
primera prueba real la línea llegaba hasta **40,25 s** sobre un vídeo de
**30,17 s**.

La duración que devolvía era la de la sesión: reloj de pared menos pausas. Pero
si el codificador no sigue el ritmo de la pantalla, los fotogramas que no llegan
no se escriben, y el archivo dura menos. Un cuarto de los fotogramas se habían
quedado por el camino.

Enseñar el reloj era mentir sobre el archivo, y acotar la línea de tiempo con él
daba un extremo que no existe: seleccionar del 35 al 40 no habría producido nada.

Ahora la duración se **mide sobre el archivo** con `ffprobe`, y cuando difiere de
la sesión en más de un segundo queda un aviso en el registro, porque eso es
exactamente lo que significa perder fotogramas.

## Consecuencias

- Los recortes son exactos hasta el fotograma clave más cercano, es decir hasta
  unos dos segundos en el peor caso. Para ser exactos al fotograma habría que
  recodificar, que es justo lo que la historia pide no hacer.
- Las grabaciones ocupan algo más que antes del cambio de `-g`. Es el precio de
  que recortar funcione.
- La duración que enseña Snat puede ser menor que el tiempo que el usuario
  estuvo grabando. Es incómodo de leer y es lo cierto: describe el archivo.
- Un corte interior lanza FFmpeg tres veces y escribe dos archivos temporales,
  que se borran solos aunque una de las tres falle.
