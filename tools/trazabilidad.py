"""Cruza las pruebas del proyecto con las historias de usuario.

Se ejecuta con:

    cargo test --workspace -- --include-ignored --test-threads=1 > rust.log 2>&1
    npx vitest run --reporter=json --outputFile=vitest.json
    node tools/pruebas-de-uso.mjs 9223 uso.json
    python tools/trazabilidad.py rust.log vitest.json uso.json

y escribe `docs/trazabilidad-pruebas.json`, que es lo que lee
`tools/seguimiento.py` para llenar la hoja «Trazabilidad de pruebas» y las
columnas de resultado del libro.

# Por qué el mapeo vive aquí y no en un nombre de prueba

Se podría obligar a que cada prueba llevara su HU en el nombre, y algunas ya lo
llevan. Pero la mayoría son anteriores a esta necesidad, y renombrar setecientas
pruebas para que una hoja de cálculo las agrupe es mover el trabajo al sitio
equivocado: el nombre de una prueba tiene que decir qué comprueba, no de qué
carpeta del plan viene.

Aquí el mapeo es por **módulo**, que es la unidad que ya existe y que ya está
alineada con las historias: `stitch` es la costura, `heal` es quitar objetos,
`audio` es el sonido. Añadir una historia es añadir una línea a [`POR_MODULO`].

# Tres fuentes, y por qué la tercera va aparte

Las de Rust y las del frontend comprueban **funciones**. Las de uso abren la
aplicación construida y la manejan.

La distinción no es cosmética: había 847 pruebas en verde y las treinta
historias cerradas cuando el usuario encontró ocho defectos usando el programa.
Ninguna prueba falló por ninguno, porque todas paraban en el límite del módulo y
los defectos vivían en el montaje. El informe las separa para que una historia
con 120 unitarias y ninguna de uso no se parezca a una con 111 y 9.

# Qué cuenta como «pasa»

Una prueba ignorada **no cuenta como pasada**. Se anota aparte: son las que
tocan la realidad —graban la pantalla, abren el micrófono— y saber cuántas se
quedaron sin correr es justo el dato que hace falta para creerse el resto.
"""

from __future__ import annotations

import json
import re
import sys
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path

# --- Mapeo de módulo a historia ---
#
# La clave es el primer segmento del nombre de la prueba en Rust (`stitch` en
# `stitch::tests::lo_que_sea`) o el nombre del archivo de integración.
POR_MODULO: dict[str, str] = {
    # Fase 1 · Captura
    "capture": "HU-01",
    "cursor": "HU-01",
    "screenshot": "HU-01",
    "monitor": "HU-01",
    "flow": "HU-01",
    "window": "HU-03",
    "region": "HU-02",
    "scroll": "HU-04",
    "stitch": "HU-04",
    "panorama": "HU-05",
    "delay": "HU-06",
    "preset": "HU-07",
    "hotkeys": "HU-33",
    "clipboard": "HU-30",
    # Fase 4 · Vídeo
    "recorder": "HU-08",
    "encoder": "HU-08",
    "session": "HU-08",
    "grabacion": "HU-08",
    "camera": "HU-09",
    "camara": "HU-09",
    "audio": "HU-10",
    "audio_real": "HU-10",
    "audio_video": "HU-10",
    "gif": "HU-11",
    "trim": "HU-12",
    "draw": "HU-13",
    "slideshow": "HU-14",
    "narration": "HU-14",
    "narracion": "HU-14",
    # Fase 2 · Editor
    "text": "HU-24",
    "templates": "HU-24",
    "collage": "HU-21",
    "simplify": "HU-19",
    "heal": "HU-20",
    # Fase 3 · Biblioteca
    "entry": "HU-25",
    "query": "HU-25",
    "schema": "HU-25",
    "library": "HU-25",
    "workspace": "HU-31",
    "ocr": "HU-23",
    # El crate del OCR tiene sus pruebas en el módulo raíz, que se llama `tests`
    # como el de todos los demás; se resuelve por el nombre del binario.
    "snat_ocr": "HU-23",
    # Copiar original y copiar editado
    "edited": "HU-34",
    # Fase 6 · Compartir y salida
    "export": "HU-29",
    "pdf": "HU-29",
    "webm": "HU-29",
    "share": "HU-27",
    "upload": "HU-28",
    "subida": "HU-28",
    # Fase 3 · Biblioteca e importación
    "import": "HU-25",
    # Fase 1 · Marca de agua
    "watermark": "HU-32",
    "logos": "HU-32",
    # Transversales: sostienen a todas, no cuelgan de ninguna.
    "config": "—",
    "paths": "—",
    "geometry": "—",
    "error": "—",
    "state": "—",
    "actions": "—",
    "preview": "—",
    "video": "—",
    "ffmpeg": "—",
    "com": "—",
    "diagnostico": "—",
    "tests": "—",
}

# --- Reglas por nombre de prueba ---
#
# Hay modulos que sirven a dos historias: `capture` hace la pantalla completa
# (HU-01) y también el recorte a una región (HU-02); la biblioteca guarda
# capturas (HU-25) y además etiquetas y favoritos (HU-26); el estado de la
# aplicación lleva la cuenta atrás del temporizador (HU-06) entre otras cosas.
#
# Partir esos módulos para que encajen con el plan sería dejar que una hoja de
# cálculo decida cómo se organiza el código. Se separan por lo que dice el nombre
# de la prueba, que es donde ya está escrito de qué va cada una.
#
# Cada regla se ata a su módulo —con `None` vale para cualquiera— porque la misma
# palabra significa cosas distintas según dónde aparezca: «región» en `capture`
# es la captura de región, y en `heal` es la zona que se rellena.
#
# Se miran **antes** que la tabla de módulos, y gana la primera que case.
POR_NOMBRE: tuple[tuple[str | None, str, str], ...] = (
    # HU-02 · Captura de región
    ("capture", "region", "HU-02"),
    ("capture", "crop", "HU-02"),
    ("flow", "region_capture", "HU-02"),
    ("geometry", "from_corners", "HU-02"),
    ("hotkeys", "region_shortcut", "HU-02"),
    # HU-06 · Temporizador
    (None, "countdown", "HU-06"),
    (None, "cuenta_atras", "HU-06"),
    ("config", "delay", "HU-06"),
    # HU-23 · Reconocimiento de texto
    ("library", "recognised_text", "HU-23"),
    ("query", "recognised_text", "HU-23"),
    # HU-26 · Etiquetas y favoritos
    ("library", "tag", "HU-26"),
    ("library", "favourite", "HU-26"),
    ("query", "tag", "HU-26"),
    ("schema", "tag", "HU-26"),
    ("entry", "tag", "HU-26"),
    # HU-31 · Espacios de trabajo (antes álbumes)
    #
    # Las tablas y el filtro de los espacios viven en los módulos de la
    # biblioteca, que son de la HU-25. Sin estas líneas, las pruebas que
    # comprueban que un espacio no se lleva sus capturas contarían como cobertura
    # de la galería.
    ("schema", "album", "HU-31"),
    ("schema", "espacio", "HU-31"),
    ("schema", "workspace", "HU-31"),
    # HU-34 · La imagen editada vive en la biblioteca, junto al documento.
    ("schema", "imagen_editada", "HU-34"),
    ("query", "workspace", "HU-31"),
    ("library", "workspace", "HU-31"),
    ("library", "espacio", "HU-31"),
)

# --- Mapeo de grupo de pruebas del frontend a historia ---
#
# Los grupos nuevos ya llevan su HU en el título y se detectan solos; aquí van
# los que son anteriores a esa costumbre.
POR_GRUPO: dict[str, str] = {
    "applyTransform": "HU-15",
    "boxFrom": "HU-15",
    "createAnnotation": "HU-15",
    "isSubstantial": "HU-15",
    "nextId": "HU-15",
    "transformFromNode": "HU-15",
    "operaciones sobre el documento": "HU-15",
    "historial": "HU-15",
}

ETIQUETA_HU = re.compile(r"\((HU-\d{2})\)")

# Una prueba que empieza por `hu31_` dice de qué historia es, y eso vale más que
# cualquier tabla: lo escribió quien la escribió, sabiendo qué comprobaba.
#
# Los caminos felices siguen esa costumbre desde que existen, pero nadie leía el
# prefijo: las veinte pruebas de `caminos_felices.rs` caían en «transversales» y
# las historias que recorren aparecían en el libro con menos cobertura de la que
# tenían. Era un defecto del informe, no de las pruebas.
PREFIJO_HU = re.compile(r"(?:^|::)hu(?P<numero>\d{2})_")
LINEA_RUST = re.compile(r"^test (?P<nombre>\S+) \.\.\. (?P<estado>ok|FAILED|ignored)")
BINARIO_RUST = re.compile(r"^\s+Running (?:unittests )?(?P<ruta>\S+) \((?P<binario>.+)\)")


@dataclass
class Prueba:
    """Una prueba, ya situada en su historia."""

    hu: str
    origen: str
    modulo: str
    nombre: str
    resultado: str


@dataclass
class Resumen:
    """Lo que se sabe de las pruebas de una historia."""

    pasan: int = 0
    fallan: int = 0
    ignoradas: int = 0
    pruebas: list[Prueba] = field(default_factory=list)

    @property
    def total(self) -> int:
        return self.pasan + self.fallan + self.ignoradas

    @property
    def veredicto(self) -> str:
        """Una palabra para la columna del libro."""
        if self.fallan:
            return "Fallan"
        if self.pasan:
            return "Pasan"
        return "Sin ejecutar"


def _hu_de_modulo(nombre: str, binario: str) -> tuple[str, str]:
    """Devuelve la historia y el módulo de una prueba de Rust."""
    # En una prueba de integración el módulo es el nombre del archivo; en una
    # unitaria, el primer segmento de la ruta del módulo.
    modulo = nombre.split("::", 1)[0] if "::" in nombre else binario

    # Un prefijo `huNN_` es la propia prueba diciendo de qué historia es, así
    # que gana a todo lo demás: ver [`PREFIJO_HU`].
    if hallazgo := PREFIJO_HU.search(nombre.lower()):
        return f"HU-{hallazgo.group('numero')}", modulo

    # Lo que dice el nombre manda sobre el módulo: ver [`POR_NOMBRE`].
    minusculas = nombre.lower()
    for donde, aguja, hu in POR_NOMBRE:
        if (donde is None or donde == modulo) and aguja in minusculas:
            return hu, modulo

    hu = POR_MODULO.get(modulo)
    if hu is None or hu == "—":
        # Un módulo que no está en la tabla, o que es transversal, todavía puede
        # resolverse por el crate al que pertenece: es lo que pasa con los que
        # tienen sus pruebas en un módulo raíz llamado `tests`.
        hu = POR_MODULO.get(binario, hu or "—")

    return hu, modulo


def leer_rust(log: Path) -> list[Prueba]:
    """Saca las pruebas de Rust de la salida de `cargo test`."""
    pruebas: list[Prueba] = []
    binario = "desconocido"

    for linea in log.read_text(encoding="utf-8", errors="replace").splitlines():
        if hallazgo := BINARIO_RUST.match(linea):
            ruta = hallazgo.group("binario")
            # `target\debug\deps\snat_capture-abc123.exe` → `snat_capture`
            crudo = Path(ruta).stem
            binario = crudo.rsplit("-", 1)[0]
            continue

        if not (hallazgo := LINEA_RUST.match(linea)):
            continue

        nombre = hallazgo.group("nombre")
        estado = hallazgo.group("estado")
        hu, modulo = _hu_de_modulo(nombre, binario)

        pruebas.append(
            Prueba(
                hu=hu,
                origen=f"Rust · {binario}",
                modulo=modulo,
                nombre=nombre,
                resultado={"ok": "Pasa", "FAILED": "Falla", "ignored": "Ignorada"}[estado],
            )
        )

    return pruebas


def leer_vitest(informe: Path) -> list[Prueba]:
    """Saca las pruebas del frontend del informe JSON de vitest."""
    datos = json.loads(informe.read_text(encoding="utf-8"))
    pruebas: list[Prueba] = []

    for suite in datos.get("testResults", []):
        archivo = Path(suite.get("name", "")).name

        for caso in suite.get("assertionResults", []):
            grupo = caso.get("ancestorTitles") or ["(sin grupo)"]
            titulo = grupo[0]

            # El título manda si lleva la etiqueta; si no, la tabla.
            etiqueta = ETIQUETA_HU.search(titulo)
            hu = etiqueta.group(1) if etiqueta else POR_GRUPO.get(titulo, "—")

            pruebas.append(
                Prueba(
                    hu=hu,
                    origen=f"Interfaz · {archivo}",
                    modulo=titulo,
                    nombre=caso.get("title", ""),
                    resultado={
                        "passed": "Pasa",
                        "failed": "Falla",
                        "skipped": "Ignorada",
                        "pending": "Ignorada",
                    }.get(caso.get("status", ""), "Ignorada"),
                )
            )

    return pruebas


def leer_uso(informe: Path) -> list[Prueba]:
    """Saca los casos de la batería de uso (`tools/pruebas-de-uso.mjs`).

    Estas no comprueban una función: abren la aplicación construida, pulsan sus
    botones y miden lo que se dibuja. Cada caso declara su criterio de
    aceptación —«HU-15: cada anotación se puede seleccionar, mover y borrar»—,
    así que la historia se lee de ahí y no hace falta ninguna tabla.

    Van aparte de las unitarias a propósito. Son las que han encontrado los
    defectos que el usuario reportaba y las otras no veían, y el libro tiene que
    poder distinguir «hay setecientas pruebas de esta historia» de «alguien ha
    usado esta historia».
    """
    datos = json.loads(informe.read_text(encoding="utf-8"))
    pruebas: list[Prueba] = []

    for caso in datos.get("casos", []):
        criterio = caso.get("criterio", "")
        etiqueta = re.match(r"(HU-\d{2})", criterio)

        pruebas.append(
            Prueba(
                hu=etiqueta.group(1) if etiqueta else "—",
                origen="Uso · aplicación construida",
                modulo=criterio,
                nombre=caso.get("nombre", ""),
                resultado=caso.get("resultado", "Ignorada"),
            )
        )

    return pruebas


def agrupar(pruebas: list[Prueba]) -> dict[str, Resumen]:
    """Junta las pruebas por historia."""
    por_hu: dict[str, Resumen] = defaultdict(Resumen)

    for prueba in pruebas:
        resumen = por_hu[prueba.hu]
        resumen.pruebas.append(prueba)
        if prueba.resultado == "Pasa":
            resumen.pasan += 1
        elif prueba.resultado == "Falla":
            resumen.fallan += 1
        else:
            resumen.ignoradas += 1

    return dict(por_hu)


def construir(
    rust: Path,
    vitest: Path | None,
    uso: Path | None,
    destino: Path,
    fecha: str,
) -> dict:
    """Arma el informe y lo escribe."""
    pruebas = leer_rust(rust)
    if vitest and vitest.exists():
        pruebas += leer_vitest(vitest)
    if uso and uso.exists():
        pruebas += leer_uso(uso)

    por_hu = agrupar(pruebas)
    de_uso = [p for p in pruebas if p.origen.startswith("Uso")]

    informe = {
        "fecha": fecha,
        "total": len(pruebas),
        "pasan": sum(r.pasan for r in por_hu.values()),
        "fallan": sum(r.fallan for r in por_hu.values()),
        "ignoradas": sum(r.ignoradas for r in por_hu.values()),
        # Aparte, porque son las que dicen si la aplicación se puede usar.
        "uso": {
            "total": len(de_uso),
            "pasan": sum(1 for p in de_uso if p.resultado == "Pasa"),
            "historias": sorted({p.hu for p in de_uso if p.hu != "—"}),
        },
        "historias": {
            hu: {
                "pasan": r.pasan,
                "fallan": r.fallan,
                "ignoradas": r.ignoradas,
                "veredicto": r.veredicto,
                # Cuántas de las de esta historia usan la aplicación de verdad.
                # Un cero aquí con cien pruebas al lado significa que la
                # historia está comprobada por dentro y sin usar por fuera.
                "uso": sum(1 for p in r.pruebas if p.origen.startswith("Uso")),
            }
            for hu, r in sorted(por_hu.items())
        },
        "pruebas": [
            {
                "hu": p.hu,
                "origen": p.origen,
                "modulo": p.modulo,
                "nombre": p.nombre,
                "resultado": p.resultado,
            }
            for p in sorted(pruebas, key=lambda p: (p.hu, p.origen, p.nombre))
        ],
    }

    destino.parent.mkdir(parents=True, exist_ok=True)
    destino.write_text(json.dumps(informe, ensure_ascii=False, indent=2), encoding="utf-8")
    return informe


if __name__ == "__main__":
    if len(sys.argv) < 2:
        print(__doc__)
        raise SystemExit(2)

    raiz = Path(__file__).resolve().parent.parent
    log = Path(sys.argv[1])
    json_vitest = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    json_uso = Path(sys.argv[3]) if len(sys.argv) > 3 else None
    cuando = sys.argv[4] if len(sys.argv) > 4 else "sin fecha"

    salida = raiz / "docs" / "trazabilidad-pruebas.json"
    informe = construir(log, json_vitest, json_uso, salida, cuando)

    print(salida)
    print(
        f"{informe['total']} pruebas · {informe['pasan']} pasan · "
        f"{informe['fallan']} fallan · {informe['ignoradas']} ignoradas"
    )
    sin_hu = informe["historias"].get("—", {}).get("pasan", 0)
    print(f"{len(informe['historias']) - (1 if '—' in informe['historias'] else 0)} historias con pruebas propias")
    print(f"{sin_hu} pruebas transversales (no cuelgan de una historia)")

    uso = informe["uso"]
    print(
        f"{uso['total']} pruebas de uso sobre la aplicación construida, "
        f"{uso['pasan']} pasan, en {len(uso['historias'])} historias: "
        f"{', '.join(uso['historias']) or 'ninguna'}"
    )
