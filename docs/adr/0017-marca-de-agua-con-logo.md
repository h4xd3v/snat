# ADR 0017 — La marca de agua sale de una biblioteca de logos, y viene apagada

- **Fecha:** 2026-08-28
- **Estado:** aceptado
- **Fase:** 1 (HU-32)

## Contexto

Pedido por el usuario: una opción que estampe un logo en cada captura, que se
pueda dejar encendida o apagar, y que permita **subir varios logos, que
persistan, borrar uno y quedarse con otro**, eligiendo entre los guardados.

O sea: dos cosas que se parecen pero no lo son. Un almacén de logos —que es
gestión de archivos— y una opción de captura que consume uno de ellos.

## Decisión

### Viene apagada

Estampar el logo de alguien en sus capturas sin que lo haya pedido sería tomar
una decisión que no es del programa. La opción existe; encenderla es del usuario.

Y activada **sin logo elegido no estampa nada**, sin fallar: es un ajuste a medio
hacer, no un error, y una captura sin marca es mejor respuesta que una captura
perdida.

### Los logos se copian, no se referencian

Al subir un logo se copia a `%APPDATA%\snat\logos`. Referenciar el archivo donde
estaba haría que la marca dejara de salir el día que el usuario moviera esa
carpeta, y sin decir por qué.

La carpeta **es** la lista: no hay índice ni base de datos. Un logo se llama como
su archivo. Un índice aparte solo traería la posibilidad de que dejara de
coincidir con el disco.

De ahí sale una consecuencia que hubo que resolver: subir dos archivos distintos
llamados igual no puede pisar al primero, porque el usuario tendría dos logos en
la cabeza y uno solo en el disco. Se numeran, como hace el Explorador.

### La configuración guarda el nombre, no la ruta

`watermark.logo` es un nombre de archivo simple, y se rechaza cualquier cosa con
separadores —`..\..\config.json`, `C:\Windows\notepad.exe`, `sub/logo.png`—.

Sin esa comprobación, un nombre manipulado sacaría la lectura de su carpeta: es
el paso de directorio de toda la vida. Se valida **dos veces**, en la
configuración y en el módulo de logos, porque este último es quien toca el disco
y su seguridad no puede depender de que quien le llame se acordara de validar.

### La marca se pone antes de entregar, y una sola vez

En `flow::deliver`, antes de la vista previa, del archivo y del portapapeles.
Ponerla en uno solo de los tres dejaría al usuario con tres versiones distintas
de la misma captura.

Y **lo que sale del editor no se marca**. Una edición viene de una captura que ya
pasó por ahí, así que ya lleva la suya; volver a estamparla pondría dos logos,
uno encima de otro y ligeramente desplazados. Se distingue por su origen
(`CaptureSource::Edited`).

### Borrar el logo elegido apaga la marca

Dejarla encendida apuntando a algo que ya no existe haría que cada captura
escribiera un aviso en el registro que el usuario no vería nunca, y que la marca
simplemente no saliera sin explicación.

### La colocación va aparte del pintado

`place` es aritmética pura —dadas dos medidas y unos ajustes, dónde cae el
recuadro— y `stamp` mueve píxeles. Así se pueden comprobar todos los casos raros
—el logo más ancho que la captura, un margen que lo empuja fuera, una captura de
un píxel— sin construir imágenes de verdad para cada uno.

El alto sale siempre de la proporción del logo y nunca de un segundo porcentaje:
un logo estirado deja de ser el logo de nadie.

## Consecuencias

**A favor.** La marca sale igual en el archivo, en el portapapeles y en la vista
previa. Los logos sobreviven a que el usuario mueva sus carpetas.

**En contra.** Cada captura con la marca activa lee y decodifica el logo. Es un
PNG pequeño frente a una captura 4K, así que no se nota, pero es trabajo que
antes no se hacía.

**Sin cubrir.** El vídeo. La grabación tiene su propia composición (HU-09) y la
marca de agua no entra ahí; si se quiere, es otro trabajo.

## Lo que costó comprobarlo

El código funcionó a la primera; la **prueba** tardó cinco intentos, y los cinco
fallos fueron míos. Vale la pena dejarlos escritos porque son la misma familia:
*medir antes de que lo que se mide exista*.

1. **El lienzo contaminado.** Leer los píxeles del `<img>` de la vista previa da
   `SecurityError`: llega por el protocolo `asset:`, que es otro origen. Hay que
   recargarla con `crossOrigin`, que es justo lo que hace el editor.
2. **`espera('true', 1)` no espera.** Devuelve al primer intento. Se usaba como
   pausa entre dos clics, y no pausaba nada.
3. **Dos cambios encadenados se pisan.** Elegir el logo y encender la marca son
   dos escrituras de la misma configuración, y cada una copia la que el
   componente tiene en ese momento. Sin esperar entre medias, la segunda
   escribía encima con el logo anterior.
4. **La casilla marcada no significa guardado.** La interfaz asigna el valor y
   *luego* lo manda; la captura la hace el backend con la suya. Había que
   esperar a que el backend lo confirmara, no a que la casilla se pintara.
5. **La vista previa vieja.** Esperar a que exista un `.preview img` se cumple al
   instante si quedó una captura anterior en pantalla: se acababan mirando los
   píxeles de una imagen sin marca y culpando al estampado.

Y uno que no era de espera sino de mirar la pantalla equivocada: **el editor
abierto tapa la aplicación entera**, así que la sonda medía una pantalla sin
pestañas y concluía que la lista de logos estaba vacía. Preguntarle al backend
—que respondía correctamente— fue lo que lo destapó.

La comprobación final no repite la aritmética de la colocación: busca píxeles
azules en el cuarto inferior derecho. Repetirla haría que la prueba pasara por
acompañar al código en vez de por comprobarlo.

Verificada al revés, desactivando el estampado: **0 píxeles azules**, frente a
los miles que hay con él.
