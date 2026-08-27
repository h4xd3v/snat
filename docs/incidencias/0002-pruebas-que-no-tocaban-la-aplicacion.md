# Incidencia 0002 — 847 pruebas en verde y cinco defectos al primer uso

- **Abierta:** 2026-08-26
- **Estado:** los cinco defectos cerrados; añadida una capa de pruebas que los
  habría visto
- **Reportado por:** el usuario, con una frase que resume el problema mejor que
  este documento: «las pruebas realizadas con los criterios de aceptación son de
  muy bajo estándar».

## Qué se encontró usando la aplicación

Cinco defectos, todos visibles en los primeros minutos de uso:

1. La galería no mostraba ninguna miniatura.
2. No había forma de anotar una captura ya guardada.
3. Al recortar una región, la ventana desaparecía y parecía que Snat se cerraba.
4. El botón rojo de capturar decía «Capturar Unknown Monitor 65537».
5. Capturar → anotar → guardar fallaba siempre: «se esperaba la imagen en el
   cuerpo de la petición».

El día anterior se había ejecutado la batería completa: **847 pruebas, 847 en
verde, las 30 historias cubiertas**. Ninguna vio nada.

## Por qué no las vieron

No fue descuido en una prueba concreta. Fue el mismo error repetido en todas:
**paraban en el límite del módulo**.

| Lo que se comprobaba | Lo que hacía falta comprobar |
| --- | --- |
| `export::validate` acepta un PNG | que la imagen **llegue** al backend |
| `MonitorInfo` tiene un campo `name` | que ese nombre **se pueda leer** |
| El catálogo tiene una entrada «Enlace» | que el **botón aparezca** |
| `Fingerprint::of` resume una imagen | que capturar una región **no esconda la ventana** |
| La miniatura se escribe en disco | que la galería **la enseñe** |

Cuatro de los cinco vivían justo en las costuras que ningún módulo posee:

- La **política de seguridad** del WebView.
- El **ámbito** del protocolo `asset:`.
- Quién vuelve a **mostrar** una ventana que otro escondió.

Sitios donde no hay una función que probar, solo una aplicación que usar.

### El caso que más enseña

El defecto 5 no era del editor ni del backend: la CSP declarada en
`tauri.conf.json` no incluía `ipc: http://ipc.localhost`. Sin eso, el `fetch`
interno con el que Tauri manda cuerpos binarios se bloquea, la biblioteca cae a
`postMessage` —que serializa el cuerpo como texto— y los bytes dejan de ser
bytes. **Guardar una edición no había funcionado nunca** en una compilación de
distribución.

Y había una prueba de `export::validate` que aceptaba un PNG correctamente.
Estaba bien escrita. Comprobaba lo que no importaba.

### El punto ciego que lo hizo invisible

Toda la verificación de la sesión —incluida la que se hizo conduciendo la
aplicación de verdad, historia por historia— se hizo con `npm run tauri dev`.

**En modo desarrollo no hay CSP.** La página la sirve Vite desde
`http://localhost:1420`, y la política de `tauri.conf.json` solo se aplica a la
compilación empaquetada, servida desde `tauri.localhost`. Comprobado:

```
{"origen":"http://localhost:1420","csp":null}
```

O sea que el método de verificación —que parecía sólido, porque tocaba la
aplicación real— era estructuralmente incapaz de ver esta clase de defecto.

## Una prueba que afirmaba que el fallo existía

Aparte, revisando el estándar salió esta, escrita el mismo día:

```rust
fn un_formato_sin_canales_no_se_acepta() {
    let cero = Format { channels: 0, ... };
    assert_eq!(cero.frame_bytes(), 0);
}
```

El nombre dice «no se acepta». El cuerpo comprueba que `frame_bytes()` vale
cero, que es **la condición que provoca la división por cero**. Habría seguido en
verde con el defecto dentro. Reescrita para comprobar que `read_format` rechaza
el formato, y verificada al revés: desactivando la guarda, las dos pruebas
fallan.

## Qué se ha hecho

### Los cinco defectos

Cerrados, cada uno con su arreglo en el sitio que le corresponde:

1. El ámbito del protocolo `asset:` se declara **en código**, desde
   `snat_core::paths::thumbnails_dir`. Estaba en el JSON como
   `$APPDATA/snat/miniaturas/**`, y en Tauri v2 `$APPDATA` ya es la carpeta de la
   aplicación, no `%APPDATA%`: apuntaba a una carpeta que no existe. Ahora la
   ruta sale de un único sitio y no pueden volver a separarse.
2. Botón «Anotar» en el detalle de la biblioteca, con un comando que prepara la
   captura como si acabara de hacerse.
3. El overlay recuerda si la ventana estaba a la vista y la devuelve al cerrarse.
   Antes la escondía y nadie la mostraba: Snat seguía vivo en la bandeja, pero
   desde fuera eso es indistinguible de un cierre.
4. Un nombre de monitor que el sistema no sabe se sustituye por «Pantalla
   principal» o «Pantalla N».
5. La CSP incluye `connect-src 'self' ipc: http://ipc.localhost`. De paso,
   `media-src` con `asset:`, que la narración de HU-14 necesita y que tenía el
   mismo problema esperando.

### La capa que faltaba

`tools/pruebas-de-uso.mjs` conduce la aplicación y comprueba criterios de
aceptación, no funciones:

- La galería enseña las miniaturas —que se hayan **decodificado**, no que haya
  un `<img>`—.
- Se puede anotar una captura de la biblioteca.
- El botón de capturar dice qué pantalla es.
- Tras recortar una región la ventana sigue ahí.
- Guardar una edición escribe un archivo.

**Se ejecutan contra la compilación de distribución**, no contra `tauri dev`. Es
la mitad que faltaba: en dev no hay CSP, y media clase de defectos no se puede
ver desde ahí.

## Lo que queda por hacer

Cinco casos no son suficientes. Cubren los cinco defectos que se encontraron, no
los treinta criterios de aceptación del plan. La forma de cerrar esa distancia es
ir añadiendo un caso por criterio, empezando por los que se tocan más.

Lo que no debería repetirse es la conclusión de ayer: «847 pruebas, todas pasan»
como si eso dijera algo sobre si la aplicación funciona. El número contaba
funciones comprobadas. No contaba nada de lo que el usuario hace.
