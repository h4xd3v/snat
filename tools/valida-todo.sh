#!/bin/sh
# Corre todas las pruebas del proyecto y arma la trazabilidad por historia.
#
# Es lo que hay que ejecutar para poder decir «las pruebas de la HU-N pasan» sin
# que sea una opinión. Escribe:
#
#   docs/trazabilidad-pruebas.json   evidencia de la ejecución
#   docs/seguimiento-hu.xlsx         el libro, con la hoja de trazabilidad
#
# Detalles que no son evidentes:
#
# - `--include-ignored` es el motivo de existir de este guion. Las pruebas
#   ignoradas son las que tocan la realidad —graban la pantalla, abren el
#   micrófono, hablan con FFmpeg— y son las únicas que pueden destapar un cierre.
#   Una validación que las salte no vale para lo que se quiere.
# - `--no-fail-fast` hace que un crate que falle no impida correr los demás. Sin
#   él, un solo fallo deja la trazabilidad a medias y parece que faltan pruebas.
# - `--test-threads=1` porque varias compiten por la pantalla, por el micrófono o
#   por el codificador, y en paralelo se estorban entre ellas.
#
# Tarda unos minutos: hay pruebas que graban un minuto de vídeo de verdad.
set -e

raiz=$(cd "$(dirname "$0")/.." && pwd)
evidencia="${SNAT_EVIDENCIA:-$raiz/target/validacion}"
fecha=$(date +%Y-%m-%d)

mkdir -p "$evidencia"
cd "$raiz"

echo "=== Rust: todo, incluidas las ignoradas ==="
cargo test --workspace --no-fail-fast -- --include-ignored --test-threads=1 \
  > "$evidencia/rust.log" 2>&1 || echo "  (hubo fallos; siguen en el informe)"

echo "=== Interfaz ==="
npx vitest run --reporter=json --outputFile="$evidencia/vitest.json" \
  > "$evidencia/vitest.log" 2>&1 || echo "  (hubo fallos; siguen en el informe)"

echo "=== Trazabilidad ==="
python tools/trazabilidad.py "$evidencia/rust.log" "$evidencia/vitest.json" "$fecha"

echo "=== Libro de seguimiento ==="
python tools/seguimiento.py
