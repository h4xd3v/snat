# ADR 0008 — Los destinos de «Enviar a» son una tabla, y la interfaz sale de ella

- **Fecha:** 2026-08-23
- **Estado:** aceptado
- **Fase:** 6 (HU-27)

## Contexto

HU-27 pide mandar una captura a varios sitios —portapapeles, carpeta, correo, y
en el futuro servicios con API— y añade un criterio poco habitual: **añadir un
destino nuevo no debe obligar a tocar el resto**.

Es un criterio de diseño, no de comportamiento, y por eso merece decidirse a
propósito en vez de salir por accidente.

## Decisión

Cada destino es una entrada de una tabla estática con **todo lo suyo dentro**:
identificador, etiqueta, descripción, si necesita que se le pida una carpeta, y
la función que lo lleva a cabo.

```rust
Destination {
    id: "clipboard",
    label: "Portapapeles",
    hint: "Copia la imagen para pegarla en cualquier sitio",
    needs_folder: false,
    send: to_clipboard,
}
```

La alternativa evidente —un `enum` de destinos y un `match` que los ejecuta—
reparte cada destino entre tres sitios: la lista que ve la interfaz, la rama que
lo ejecuta y el texto que lo describe. Añadir uno obliga a acordarse de los
tres, y olvidarse de uno no da error de compilación en el que importa: la lista.

Con la tabla, añadir un destino es escribir una entrada y quitarlo es borrarla.

### La interfaz se dibuja a partir de la tabla

El frontend **no tiene su propia lista**: pide el catálogo por IPC y pinta un
botón por entrada, con su descripción como título. Un destino nuevo aparece solo.

Es la mitad que hace verdad al criterio: si el frontend repitiera los nombres, se
seguiría tocando «el resto» en cada alta.

### Cada destino redacta su propio mensaje

`send` devuelve el texto que se le enseña al usuario. «Copiada al portapapeles»,
«Guardada en C:\…», «Mensaje abierto; pégala con Ctrl+V» dicen cosas distintas y
solo el destino sabe cuál toca.

### El diálogo lo abre el frontend

Los destinos que necesitan una carpeta lo declaran con `needs_folder`, y es la
interfaz quien abre el selector antes de llamar. Los demás diálogos de Snat ya
viven ahí; abrir uno desde Rust habría metido una segunda forma de hacer lo
mismo.

## Consecuencias

- **Solo destinos locales, y a propósito.** Los cinco de salida —portapapeles,
  carpeta, abrir con, Explorador y correo— funcionan sin cuenta ni credenciales,
  que es la otra mitad del criterio de la historia. Slack, Drive y la subida de
  HU-28 sacan datos del usuario de su equipo, y eso es una decisión suya, no del
  diseño.
- **El correo no adjunta, y se dice.** `mailto:` no admite adjuntos —el esquema
  no lo contempla y los clientes que lo aceptaban dejaron de hacerlo por
  seguridad—. Snat abre el mensaje y deja la imagen en el portapapeles, y el
  mensaje que devuelve lo explica en vez de aparentar que la adjuntó.
- **Copiar a una carpeta nunca sobrescribe.** Si el nombre está ocupado se añade
  ` (2)`. Pisar un archivo que ya estaba sería destruir algo que el usuario no ha
  dicho de tirar.
- Un destino con API tendrá que resolver dónde guardar sus credenciales; la tabla
  no lo impide, pero tampoco lo resuelve. Cuando llegue el primero habrá que
  añadirle un sitio de configuración, y esa será otra decisión.
