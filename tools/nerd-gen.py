"""Convierte la lista de glifos de Nerd Fonts en una fuente recortada y una tabla tipada.

Se ejecuta con:

    python tools/nerd-gen.py

y escribe:

    ui/src/lib/icons/nerd-ui.woff        la fuente, solo con los glifos de la lista
    ui/src/lib/icons/nerd.generated.ts   nombre de Snat → carácter, tipado

Lee `assets/fonts/nerd/glifos.lista` y resuelve cada nombre contra la tabla
`cmap` de `assets/fonts/nerd/SymbolsNerdFont-Regular.ttf`. Un nombre que no
exista en la fuente **detiene el generador**: el punto de código de un glifo no
se adivina, y una tabla con un hueco pintaría un cuadrado en la interfaz.

# Por qué se recorta la fuente

La fuente completa pesa 2,5 MB y trae diez mil glifos; la interfaz usa unas
decenas. Recortarla deja unos pocos KB, que se cargan con el documento sin
parpadeo (`font-display: block` en `nerd.css`) y sin que importe que el usuario
no la tenga instalada. La fuente completa sigue en el repositorio porque es de
donde se recorta, y porque las imágenes de código la usan entera —ahí el texto
lo pega el usuario y puede traer cualquier glifo— cargándola aparte y solo al
entrar en esa pantalla (`nerd-mono.ts`).

# Por qué WOFF y no WOFF2

WOFF2 necesita Brotli, que no viene con fontTools y en los equipos restringidos
no se puede instalar. WOFF comprime con zlib, que sí viene, y para unos pocos
KB la diferencia no se nota.
"""

from __future__ import annotations

import io
import re
import sys
from pathlib import Path

try:
    from fontTools import subset
    from fontTools.ttLib import TTFont
except ImportError:  # pragma: no cover - depende del equipo
    print("hace falta fontTools: pip install fonttools", file=sys.stderr)
    sys.exit(1)

RAIZ = Path(__file__).resolve().parent.parent
LISTA = RAIZ / "assets" / "fonts" / "nerd" / "glifos.lista"
FUENTE = RAIZ / "assets" / "fonts" / "nerd" / "SymbolsNerdFont-Regular.ttf"
WOFF = RAIZ / "ui" / "src" / "lib" / "icons" / "nerd-ui.woff"
TABLA = RAIZ / "ui" / "src" / "lib" / "icons" / "nerd.generated.ts"

NOMBRE_VALIDO = re.compile(r"^[a-z][a-z0-9-]*$")


def lee_lista(ruta: Path) -> list[tuple[str, str]]:
    """Las parejas (nombre de Snat, nombre de Nerd), en el orden del archivo."""
    parejas: list[tuple[str, str]] = []
    vistos: set[str] = set()
    for numero, linea in enumerate(ruta.read_text(encoding="utf-8").splitlines(), start=1):
        texto = linea.split("#", 1)[0].strip()
        if not texto:
            continue
        partes = texto.split()
        if len(partes) != 2:
            sys.exit(f"{ruta.name}:{numero}: se esperaban dos columnas, hay {len(partes)}")
        nombre, nerd = partes
        if not NOMBRE_VALIDO.match(nombre):
            sys.exit(f"{ruta.name}:{numero}: «{nombre}» no es kebab-case ASCII")
        if nombre in vistos:
            sys.exit(f"{ruta.name}:{numero}: «{nombre}» está repetido")
        vistos.add(nombre)
        parejas.append((nombre, nerd))
    return parejas


def resuelve(fuente: TTFont, parejas: list[tuple[str, str]]) -> dict[str, int]:
    """Nombre de Snat → punto de código, o se detiene diciendo cuál no existe."""
    por_nombre = {nombre: codigo for codigo, nombre in fuente.getBestCmap().items()}
    resueltos: dict[str, int] = {}
    faltan = [nerd for _, nerd in parejas if nerd not in por_nombre]
    if faltan:
        sys.exit(
            "estos glifos no están en la fuente: "
            + ", ".join(faltan)
            + "\n(los nombres son los de la tabla cmap del TTF: dev-rust, md-google_chrome…)"
        )
    for nombre, nerd in parejas:
        resueltos[nombre] = por_nombre[nerd]
    return resueltos


def recorta(fuente_ttf: Path, codigos: list[int], destino: Path) -> int:
    """Escribe la fuente con solo esos puntos de código y devuelve cuánto pesa."""
    opciones = subset.Options()
    opciones.flavor = "woff"
    opciones.desubroutinize = True
    # Sin nombres de glifo ni tablas de maquetación: la interfaz pinta un
    # carácter suelto cada vez, no texto corrido.
    opciones.drop_tables += ["GSUB", "GPOS", "GDEF"]
    opciones.name_IDs = ["*"]
    fuente = subset.load_font(str(fuente_ttf), opciones)
    recortador = subset.Subsetter(options=opciones)
    recortador.populate(unicodes=codigos)
    recortador.subset(fuente)
    salida = io.BytesIO()
    fuente.save(salida)
    destino.write_bytes(salida.getvalue())
    return len(salida.getvalue())


def escribe_tabla(parejas: list[tuple[str, str]], codigos: dict[str, int], destino: Path) -> None:
    nombres = [nombre for nombre, _ in parejas]
    lineas = [
        "/*",
        " * Generado por tools/nerd-gen.py. NO EDITAR: se sobrescribe en la siguiente",
        " * ejecución. Los cambios van en assets/fonts/nerd/glifos.lista.",
        " */",
        "",
        "/** Los glifos de Nerd Fonts disponibles, en el vocabulario de Snat. */",
        "export type NombreNerd =",
    ]
    lineas += [f"  | '{nombre}'" for nombre in nombres]
    lineas += [
        "",
        "/**",
        " * El carácter de cada glifo, listo para ponerlo en un `<span class=\"nerd\">`.",
        " *",
        " * Son puntos de código de las áreas de uso privado: no significan nada fuera",
        " * de la fuente, y por eso el span va siempre con `aria-hidden`.",
        " */",
        "export const GLIFO_NERD: Record<NombreNerd, string> = {",
    ]
    for nombre, nerd in parejas:
        codigo = codigos[nombre]
        lineas.append(f"  '{nombre}': '\\u{{{codigo:x}}}', // {nerd}")
    lineas += [
        "}",
        "",
        "/** Los nombres, para recorrerlos en pruebas y herramientas. */",
        "export const NOMBRES_NERD: readonly NombreNerd[] = [",
    ]
    lineas += [f"  '{nombre}'," for nombre in nombres]
    lineas += ["]", ""]
    destino.write_text("\n".join(lineas), encoding="utf-8", newline="\n")


def main() -> None:
    parejas = lee_lista(LISTA)
    fuente = TTFont(str(FUENTE))
    codigos = resuelve(fuente, parejas)
    peso = recorta(FUENTE, sorted(set(codigos.values())), WOFF)
    escribe_tabla(parejas, codigos, TABLA)
    print(f"{len(parejas)} glifos -> {WOFF.relative_to(RAIZ)} ({peso} bytes) y {TABLA.relative_to(RAIZ)}")


if __name__ == "__main__":
    main()
