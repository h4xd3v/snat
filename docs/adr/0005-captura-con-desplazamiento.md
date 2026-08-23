# ADR 0005 — El cosido se guía por firmas de fila dentro de la zona que se mueve

- **Fecha:** 2026-08-21
- **Estado:** aceptado
- **Fase:** 5 (HU-04, y la base de HU-05)

## Contexto

Capturar una página entera es tomar varios fotogramas mientras el contenido se
desplaza y reconstruir el original sin repetir ni perder nada. El problema es
averiguar **cuánto se movió** entre dos fotogramas.

Comparar píxel a píxel todas las posiciones posibles de un fotograma dentro de
otro son, para 1080p, más de dos mil millones de operaciones por par. Y hay que
hacerlo entre cada dos fotogramas de una serie que puede tener decenas.

## Decisión

**Cada fila se resume en un número** y se buscan coincidencias entre las dos
listas de números. El problema pasa a un millón de comparaciones de enteros.

Funciona porque las capturas de pantalla no llevan ruido: dos fotogramas del
mismo contenido dan filas idénticas bit a bit. Con fotos o vídeo comprimido
haría falta correlación tolerante; aquí sería gastar por nada.

Sobre esa base hay tres afinados, y **los tres salieron de probar contra
ventanas reales**, no de pensarlos por adelantado:

### 1. Solo cuentan las filas informativas

Una fila de un solo color —el margen blanco de un documento— coincide con
cualquier otra del mismo color. Aceptarla como prueba daría desplazamientos
falsos en cuanto la página tuviera márgenes. Solo se cuentan como prueba las
filas con más de un color.

### 2. Solo se mira la zona que se mueve

Una ventana no se desplaza entera. Al probar contra el Explorador de Windows,
la lista de archivos bajaba mientras la cinta, la barra lateral y la de estado
se quedaban quietas. Como cada fila mezcla contenido que se movió con marco que
no, **ninguna fila coincidía en ningún desplazamiento** y la detección fallaba
justo en el caso que importa.

La zona se deduce comparando dos fotogramas: lo que cambia es el contenido, lo
que no, el marco. Y el resultado del cosido es esa zona, no la ventana: nadie
quiere una página con cincuenta copias de la barra de herramientas.

### 3. Solo se mira la franja central de cada fila

Con la zona ya acotada seguía fallando, y la culpable era la **barra de
desplazamiento**: está dentro de la zona, aparece en todas sus filas y se mueve
a su propio ritmo. Como las firmas son exactas, una sola columna que cambie
invalida la fila entera.

Ceñir la firma al 70 % central deja fuera las barras de ambos bordes y conserva
de sobra lo que distingue una fila de otra.

## Alternativas descartadas

- **Correlación tolerante entre filas** (distancia por píxeles en vez de
  igualdad exacta). Resolvería lo de la barra sin recortar la franja, pero
  cuesta un orden de magnitud más y no hace falta: las capturas son exactas.
- **Preguntarle a la aplicación** por su posición de desplazamiento mediante UI
  Automation. Es lo correcto cuando la aplicación coopera, y no lo es cuando no:
  habría que mantener un camino distinto por familia de aplicaciones. El cosido
  por imagen funciona igual para todas.
- **Coser la ventana entera** en vez de solo la zona móvil. Repetiría el marco
  en cada fotograma.

## Consecuencias

**A favor.** El cosido no sabe nada de qué aplicación produjo los fotogramas, así
que sirve igual para HU-04 (desplazamiento automático) y para HU-05 (el usuario
desplaza a mano). La detección de la zona móvil da además el recorte correcto
sin que el usuario tenga que encuadrar nada.

**En contra.** Al ser exacto, cualquier animación dentro de la zona —un cursor
que parpadea, un GIF— rompe las filas que la contengan. El umbral del 90 % de
coincidencia absorbe algo de eso, pero no una animación a pantalla completa.

**El límite grande: desplazar no siempre se puede.** Snat manda `WM_MOUSEWHEEL`
a la ventana, bajando por el árbol de hijas hasta la que contiene el punto,
porque el mensaje al nivel superior no llega al contenido. Eso funciona en el
Explorador y en las aplicaciones con desplazamiento clásico. **No funciona en
los navegadores basados en Chromium**, que componen todo en una sola ventana y
procesan la entrada por su propia vía: probado contra Brave, no se mueve.

Es lo contrario de lo que preveía el plan, que daba por hecho que los
navegadores serían el caso fácil. La mitigación que el propio plan apuntaba
resultó ser la buena: **la variante manual de HU-05**, donde el usuario
desplaza y Snat solo cose. Usa exactamente este mismo motor y ya está hecha;
verificada cosiendo 2675 px de una ventana de Brave, la misma que aquí no se
mueve.

Cuando la ventana no responde, la captura se detiene en el primer fotograma que
no aporta nada y devuelve lo visible, que es el peor caso aceptable.
