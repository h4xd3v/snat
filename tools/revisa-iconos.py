"""Revisa que la lista de iconos, los SVG en disco y la interfaz digan lo mismo.

    python tools/revisa-iconos.py            # informa
    python tools/revisa-iconos.py --limpia   # borra los SVG que ya no declara nadie

Informa de tres desajustes:

- **Declarado y sin pintar.** Un icono en `iconos.lista` que ningún componente usa.
  El sprite entero va embebido en cada ventana, así que lo que no se pinta es peso
  muerto en las tres.
- **SVG huérfano.** Un archivo en `assets/icons/fluent/` que la lista ya no declara.
  Queda al quitar un icono: el archivo no molesta, pero confunde a quien lo lea
  creyendo que está en uso.
- **Usado y sin declarar.** Un `<Icono nombre="…">` que la lista no tiene. Esto ya
  lo caza `npm run check` por el tipo generado; se comprueba igual porque aquí el
  mensaje dice qué línea añadir.

Sale con código 1 si hay algo de lo primero o lo tercero. Un huérfano solo avisa:
borrar archivos no debería ser un efecto de pasar una comprobación.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
LISTA = RAIZ / "assets" / "icons" / "fluent" / "iconos.lista"
SVGS = RAIZ / "assets" / "icons" / "fluent"
UI = RAIZ / "ui" / "src"

# Los archivos generados no cuentan como uso: el sprite contiene todos los
# símbolos por definición, así que mirarlo diría que todo se usa.
GENERADOS = ("SpriteGenerado.svelte", "nombres.generated.ts")


def declarados() -> list[tuple[str, str, str, list[str]]]:
    """Las entradas de `iconos.lista`: (nombre, fluent, tamaño, variantes)."""
    salida = []
    for linea in LISTA.read_text(encoding="utf-8").splitlines():
        t = linea.strip()
        if not t or t.startswith("#"):
            continue
        campos = t.split()
        salida.append((campos[0], campos[1], campos[2], campos[3].split(",")))
    return salida


def usados() -> set[str]:
    """Los nombres que aparecen en la interfaz, de las dos formas que se usan."""
    texto = []
    for patron in ("*.svelte", "*.ts"):
        for ruta in UI.rglob(patron):
            if ruta.name in GENERADOS:
                continue
            texto.append(ruta.read_text(encoding="utf-8"))
    todo = "\n".join(texto)

    # `<Icono nombre="region" />` y las tablas de herramientas (`icono: 'flecha'`).
    nombres = set(re.findall(r'nombre="([a-z0-9-]+)"', todo))
    nombres |= set(re.findall(r"icono: '([a-z0-9-]+)'", todo))
    return nombres


def main() -> int:
    limpia = "--limpia" in sys.argv[1:]
    entradas = declarados()
    nombres = {e[0] for e in entradas}
    en_uso = usados()

    sin_pintar = sorted(nombres - en_uso)
    sin_declarar = sorted(en_uso - nombres)

    # Los archivos que la lista justifica, variante a variante.
    esperados = {
        f"ic_fluent_{fluent}_{tam}_{variante}.svg"
        for _, fluent, tam, variantes in entradas
        for variante in variantes
    }
    huerfanos = sorted(
        p.name for p in SVGS.glob("ic_fluent_*.svg") if p.name not in esperados
    )

    print(f"{len(entradas)} declarados, {len(nombres & en_uso)} en uso.")

    if sin_pintar:
        print(f"\nDeclarados y sin pintar ({len(sin_pintar)}):")
        for n in sin_pintar:
            print(f"  {n}")
        print("  Quítalos de iconos.lista, o úsalos. El sprite va en cada ventana.")

    if sin_declarar:
        print(f"\nUsados y sin declarar ({len(sin_declarar)}):")
        for n in sin_declarar:
            print(f"  {n}  -> añade su línea a iconos.lista")

    if huerfanos:
        print(f"\nSVG huérfanos ({len(huerfanos)}):")
        for n in huerfanos:
            print(f"  {n}")
        if limpia:
            for n in huerfanos:
                (SVGS / n).unlink()
            print(f"  borrados {len(huerfanos)}.")
        else:
            print("  `python tools/revisa-iconos.py --limpia` los borra.")

    if not (sin_pintar or sin_declarar or huerfanos):
        print("Todo cuadra.")

    return 1 if (sin_pintar or sin_declarar) else 0


if __name__ == "__main__":
    sys.exit(main())
