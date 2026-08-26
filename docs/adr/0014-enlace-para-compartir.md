# ADR 0014 — El enlace usa un servicio que configura el usuario, y no viene ninguno puesto

- **Fecha:** 2026-08-26
- **Estado:** aceptado
- **Fase:** 6 (HU-28)

## Contexto

HU-28 pide un enlace para compartir: subir la captura a algún sitio y dejar la
URL en el portapapeles.

Es **la única función de Snat que saca las capturas del equipo del usuario**.
Todo lo demás —las anotaciones, el OCR, la grabación, incluso los destinos de
«Enviar a» de HU-27— ocurre en su máquina y no habla con nadie.

## Decisión

### No viene ningún servicio configurado

Elegir por el usuario a qué servidor van sus capturas sería tomar una decisión
que no es del programa. Puede tener un S3 propio, una instancia self-hosted, o
ninguna gana de subir nada a ninguna parte. Y elegir uno «por comodidad» lo
convertiría en el sitio donde acaban las capturas de todo el que no se pare a
mirar los ajustes.

Así que la dirección viene vacía y **hasta que alguien escriba una, la función no
existe**: el botón no aparece en «Enviar a». Ver [`share::offered`].

### Es genérico, no una lista de servicios

Casi todos los servicios de imágenes hablan el mismo idioma: un
`multipart/form-data` por POST y una respuesta JSON con el enlace dentro. Lo que
cambia entre uno y otro son tres datos:

- cómo se llama el campo que lleva el archivo (`file`, `image`, `upload`…),
- qué cabecera de autenticación pide,
- dónde queda el enlace en la respuesta.

Con esos tres configurables, apuntar Snat a un servicio nuevo es rellenar un
formulario en vez de esperar a que alguien escriba código. Es la misma idea que
el catálogo de destinos de HU-27: añadir uno no obliga a tocar el resto.

La ruta del enlace admite claves e índices separados por puntos —`data.link`,
`files.0.url`— y, vacía, significa «la respuesta **es** el enlace», que es lo que
devuelven los servicios más sencillos.

### Encaja como un destino más de «Enviar a»

HU-27 dejó montado un catálogo donde cada destino trae lo suyo dentro. El enlace
es una entrada más, con dos particularidades:

- **Se filtra**: no aparece mientras no haya servicio. Es lo que impide que una
  captura salga del equipo por un clic distraído.
- **Pregunta antes**: al pulsarlo, un diálogo dice a qué servidor va y que la
  captura saldrá del equipo. Los demás destinos copian, guardan o abren algo en
  la propia máquina y no tienen nada que advertir.

### Las cabeceras no se escriben en el registro

Ahí va la clave del usuario, y el registro es lo que se adjunta al informar de un
fallo. Se anota el servidor y el tamaño; nada más. Por la misma razón, el enlace
tampoco: puede apuntar a una captura privada.

## Cómo se comprueba sin subir nada a ningún sitio

Las dos piezas que de verdad pueden fallar son puras: armar el formulario y sacar
el enlace de la respuesta. Esas se comprueban con datos inventados.

Lo que queda —que Snat **manda lo que dice mandar** y **lee lo que le contestan**—
no se puede comprobar contra un servicio real: haría falta una cuenta, dejaría
basura en el servidor de alguien, y fallaría el día que ese servicio cambiara.

Así que las pruebas levantan un servidor mínimo en `localhost`, miran la petición
que llega y contestan lo que les apetece. Son cuarenta líneas de `TcpListener` en
vez de una dependencia, no sale nada del equipo, y no dependen de la red: corren
solas, sin marcar como ignoradas.

## Consecuencias

- Sin configurar, HU-28 no hace nada y no se ve. Es lo correcto: la mayoría de
  la gente no quiere subir sus capturas a ninguna parte.
- El usuario tiene que saber tres cosas de su servicio para configurarlo. La
  interfaz las explica con ejemplos, pero sigue siendo más trabajo que pulsar
  «conectar con X». Es el precio de no elegir por él.
- No hay OAuth. Un servicio que lo exija no se puede configurar así; añadirlo
  sería un flujo entero por servicio, que es justo lo que este diseño evita.
- El enlace se copia al portapapeles además de enseñarse: lo que se quiere de un
  enlace es pegarlo, no leerlo.

## Medido

Contra un servidor de mentira en `localhost`, desde la aplicación en marcha:

| Comprobación | Resultado |
| --- | --- |
| Sin configurar, «Enlace» no aparece | 5 destinos locales, ninguno más |
| Configurado, aparece | los 5 y «Enlace» |
| El archivo llega íntegro | 230 774 bytes, mismo hash que el original |
| Con el campo configurado | `image`, no el de fábrica |
| Con su tipo | `image/png` |
| El enlace sale de la ruta configurada | `data.link` → la URL |
| Y acaba en el portapapeles | sí |
