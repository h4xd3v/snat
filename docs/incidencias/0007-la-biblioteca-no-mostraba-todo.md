# Incidencia 0007 — La biblioteca no mostraba el historial completo

- **Abierta:** 2026-09-30
- **Estado:** cerrada
- **Reportado por:** el usuario: «en la sección de biblioteca se evidenció que
  no muestra el historial completo de las capturas».

## La causa

El backend acota cada consulta a la biblioteca, y con razón: una sola llamada
no debe traerse miles de fichas por el puente. El límite por defecto es de 60
(`snat_library::DEFAULT_LIMIT`) y el tope absoluto de 500.

La galería hacía **una sola consulta** sin límite ni desplazamiento, así que
recibía las 60 más recientes y ahí acababa. No había botón, ni aviso, ni nada
que dijera que faltaban: con menos de 60 capturas la biblioteca parecía
completa, y a partir de la sexagésima las antiguas simplemente no estaban. Era
un defecto de la interfaz; el índice las tenía todas.

## El arreglo

La galería va ahora por **páginas de 60**:

- Al bajar hasta el final de la rejilla se pide la página siguiente sola, con
  un centinela y un `IntersectionObserver`. Hay además un botón «Mostrar más»
  para quien prefiera pedirla, y para cuando la rejilla cabe entera en pantalla.
- El pie de la rejilla dice cuántas se ven, y «hasta aquí» mientras pueda
  haber más detrás. La única señal de que queda algo es que la última página
  vino llena: el backend no cuenta con filtros, y contar aparte sería una
  consulta más por cada tecla de búsqueda.
- Cambiar los filtros vuelve a la primera página. **Releer con los mismos
  filtros** —tras guardar una edición, tras etiquetar— vuelve a traer todo lo
  que ya se veía, no solo la primera página: si no, cada acción devolvía al
  usuario arriba del todo con lo demás desaparecido.

El centinela va **dentro** de la rejilla, que es lo que se desplaza. Fuera de
ella estaría siempre a la vista y pediría todas las páginas de golpe nada más
abrir la galería, que es traer la biblioteca entera por otro camino.

## Lo que no se tocó

El límite del backend. Sigue siendo la protección contra traerse la biblioteca
entera de una vez; lo que faltaba era que la interfaz supiera pedir la siguiente.
