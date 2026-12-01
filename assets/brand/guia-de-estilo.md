# Snat — Guía de estilo

Una página. Si algo no está aquí, no forma parte de la marca.

## Marca

La «S» es el único elemento gráfico. Va siempre en rojo carmín sobre un fondo
oscuro, con las terminaciones redondeadas y el trazo constante. No lleva
degradados, ni sombras, ni contorno, ni versión «plana con relleno».

| Archivo | Uso |
|---|---|
| `snat-logo.svg` | Icono de la aplicación, instalador, escritorio. Fondo navy. |
| `snat-mark.svg` | La «S» sola, sobre fondo transparente. Para documentación y web. |
| `snat-tray.svg` | Bandeja del sistema. Fondo negro y trazo más grueso para 16–24 px. |

Los PNG e ICO de `src-tauri/icons/` se **generan**, no se editan a mano:

```
cargo run --release --manifest-path tools/icon-gen/Cargo.toml
```

Área de respeto: como mínimo el 12 % del lado del icono por cada costado.
Tamaño mínimo del logotipo con fondo: 16 px. Por debajo, usar solo la marca.

## Color

| Rol | Hex | Uso |
|---|---|---|
| Rojo carmín | `#E63946` | Acción primaria, foco, marca. Nunca como fondo de superficies grandes. |
| Navy | `#0D1B2A` | Fondo de la aplicación. |
| Gris azulado | `#8D99AE` | Texto secundario, etiquetas, bordes activos. |
| Blanco roto | `#F1FAEE` | Texto principal sobre oscuro. |
| Negro tray | `#0B0B0D` | Exclusivo del icono de bandeja. |

Superficies derivadas del navy, de más profunda a más elevada: `#0D1B2A`,
`#122335`, `#16293C`, `#1E3448`. Líneas: `#22344A` y `#2F4661`.

El rojo se reserva para lo accionable. Un rojo que no se puede pulsar es ruido,
y en una herramienta de captura además se confunde con el testigo de grabación.

### Contraste

El rojo de marca sobre navy da **4.17:1**. Eso basta para bordes, marcos y
anillos de foco —AA exige 3:1 en componentes— pero **no para texto pequeño**,
que exige 4.5:1. Por eso la paleta operativa incluye dos derivaciones:

| Token | Hex | Sobre | Ratio | Uso |
|---|---|---|---|---|
| `--snat-red` | `#E63946` | navy | 4.17:1 | Marca, foco, escuadras, bordes. Nunca texto. |
| `--snat-red-text` | `#F2717A` | navy | 6.1:1 | Texto rojo sobre fondo oscuro. |
| `--action` | `#BE2D39` | — | 5.4:1 con hueso | Fondo del botón primario. |
| `--action-hover` | `#C92F3B` | — | 5.0:1 con hueso | Estado hover. |
| `--action-press` | `#A62731` | — | 6.6:1 con hueso | Estado pulsado. |

Resto de combinaciones: blanco roto sobre navy **16.3:1**, gris azulado sobre
navy **6.0:1**. El blanco roto directamente sobre `#E63946` da 3.9:1 y por eso
**no se usa**: el botón primario va sobre `--action`, no sobre el rojo de marca.

## Tipografía

**Inter** para toda la interfaz; SemiBold (600) para el logotipo y los títulos.
Alternativa aceptada: Manrope. Mientras Inter no se empaquete con la app, la
cascada cae a `Segoe UI Variable Text` → `Segoe UI` → `system-ui`, que comparte
proporciones y evita un salto visible.

**Cascadia Mono** (o Consolas) para cifras: dimensiones, coordenadas, tamaños de
archivo y horas. Siempre con `font-variant-numeric: tabular-nums`, para que los
números no bailen al actualizarse.

Escala: 12 / 13 / 15 / 20 / 28 px. Interlineado 1.5 en texto corrido.
Las etiquetas de sección van en versalitas, 12 px, peso 600, `letter-spacing:
0.14em`.

## Iconografía

Dos familias, una regla (ADR 0022):

- **Fluent UI System Icons** para las acciones y el mobiliario: lo que se pulsa,
  lo que navega, los estados vacíos. Sprite SVG, `<Icono>`, trazo `regular` y
  `filled` para el estado activo. Ver `assets/icons/fluent/iconos.lista`.
- **Nerd Fonts Symbols** para lo que es un logotipo o un símbolo que Fluent no
  tiene: lenguajes, aplicaciones, marcas, destinos externos, y los glifos de
  terminal dentro de las imágenes de código. `<Nerd>`, con la fuente recortada a
  lo que se usa. Ver `assets/fonts/nerd/glifos.lista`.

Si Fluent tiene un dibujo bueno para la idea, va Fluent. Los dos van siempre en
el color del texto que acompañan y con `aria-hidden`: ningún icono es la única
forma de entender una acción.

## Voz

Frases cortas, en indicativo, sin exclamaciones. Los botones dicen lo que va a
pasar: «Capturar pantalla completa», no «Aceptar». Un mismo acto conserva su
nombre en todo el flujo: si el botón dice «Guardar», el aviso dice «Guardado».

Los errores explican qué pasó y qué hacer, en la voz de la aplicación y sin
disculpas: «Sin monitores detectados. Conecta una pantalla y vuelve a detectar».
Nunca «¡Ups! Algo salió mal».

## Movimiento

Transiciones de 120 ms con `ease` para cambios de color y borde. Nada de
animaciones de entrada en listas ni de rebotes. `prefers-reduced-motion` las
anula todas: está implementado en `ui/src/app.css` y no se debe sobrescribir.
