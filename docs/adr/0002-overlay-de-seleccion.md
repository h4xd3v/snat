# ADR 0002 — El overlay de selección congela el escritorio

- **Fecha:** 2026-08-20
- **Estado:** aceptado
- **Fase:** 1 (HU-02, HU-03)

## Contexto

HU-02 y HU-03 necesitan que el usuario elija *qué* capturar antes de capturarlo:
arrastrar un rectángulo o señalar una ventana. Eso exige una superficie a
pantalla completa sobre la que dibujar el encuadre.

El planteamiento evidente es una ventana transparente siempre-encima —un cristal
sobre el escritorio vivo— y capturar la región cuando el usuario suelta el ratón.
Tiene tres problemas que no se arreglan ajustando parámetros:

1. **El overlay sale en la captura.** Windows Graphics Capture fotografía la
   composición final, incluida la ventana transparente y su velo oscuro. Habría
   que ocultarla, esperar un fotograma y capturar, con un parpadeo visible.
2. **Lo que se ve no es lo que se obtiene.** Entre encuadrar y disparar pasan
   cientos de milisegundos; un menú que se cierre o un vídeo que avance cambian
   el contenido bajo la selección.
3. **La lupa de precisión es imposible.** Ampliar los píxeles de debajo exige
   tenerlos, y a través de un cristal transparente no se tienen.

## Decisión

El overlay es **opaco** y muestra una captura del escritorio virtual tomada un
instante *antes* de abrirlo. El recorte final sale de esa imagen ya en memoria,
no de una captura nueva.

La secuencia es: ocultar la ventana principal → esperar 120 ms a que el
compositor la retire → capturar el escritorio completo → guardarlo en
`AppState::pending` y escribir un PNG en `%TEMP%\snat` → abrir la ventana del
overlay con ese PNG de fondo → el usuario elige → `crop_to` recorta el pendiente
→ entregar y cerrar.

En modo ventana, la enumeración de ventanas se congela en el mismo instante, de
modo que el z-order resaltado es el que el usuario tiene delante.

## Consecuencias

**A favor.** Los tres problemas desaparecen: el overlay no puede salir en la
imagen, lo encuadrado es exactamente lo obtenido, y la lupa es un simple
`background-size` ampliado sobre el PNG de fondo. Además el recorte es
instantáneo, porque no hay captura que esperar.

**En contra.**

- El escritorio se congela: si algo se mueve mientras el usuario elige, no lo
  verá. Es el comportamiento de Snagit y el Recortes de Windows, y es el que la
  gente espera de una herramienta de captura.
- Se paga una captura completa del escritorio virtual aunque el usuario acabe
  cancelando. En 4K son unos 30 MB y ~60 ms; aceptable para una acción que el
  usuario acaba de pedir explícitamente.
- El escritorio congelado vive en `AppState` hasta que el overlay se cierra.
  `take_pending()` lo consume, y `close()` lo suelta pase lo que pase, para que
  un overlay abandonado no deje 30 MB retenidos ni sirva un recorte obsoleto.

**Sobre las coordenadas.** El overlay trabaja en dos sistemas: píxeles físicos
del escritorio (lo que entiende el backend, con origen posiblemente negativo) y
píxeles CSS (lo que ve el ratón, ya divididos por el escalado de Windows).
`toDesktop` y `toCss` en `Overlay.svelte` son el único puente; confundirlos es
la fuente de prácticamente cualquier error de encuadre.

## Alternativas descartadas

- **Cristal transparente sobre el escritorio vivo.** Los tres problemas de
  arriba.
- **Una ventana de overlay por monitor.** Simplificaría el escalado por pantalla,
  pero complica el arrastre entre monitores —el caso que más falla en otras
  herramientas— y multiplica el estado a sincronizar.
- **Capturar la región en vivo al soltar el ratón.** Es lo que hace
  `snat_capture::capture_region`, que se conserva como API pública del crate por
  ser útil y comprobable, pero la aplicación no la usa para HU-02.
