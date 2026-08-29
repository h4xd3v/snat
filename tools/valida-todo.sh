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
# - Las pruebas de uso necesitan una ventana de Snat abierta, así que este guion
#   no las arranca: las usa si están y avisa si no. Ver el ADR 0015.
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

echo "=== Uso de la aplicación ==="
# Estas se corren contra la aplicación ya construida, con su ventana abierta y
# en primer plano, así que no se pueden encadenar aquí sin más: hace falta que
# alguien la arranque. Si hay una escuchando en el puerto de depuración se usa,
# y si no se avisa y se sigue.
#
# El aviso importa. Sin él, el libro diría «las pruebas de la HU-15 pasan»
# apoyándose solo en las que llaman a una función, que es exactamente lo que
# dejó pasar los defectos que el usuario acabó encontrando a mano.
uso="$evidencia/uso.json"
rm -f "$uso"
# `localhost` y no `127.0.0.1`: el depurador de WebView2 a veces solo escucha en
# `[::1]`, y con la dirección fija el guion daría por cerrada una ventana abierta.
if curl -s --max-time 2 "http://localhost:${SNAT_PUERTO:-9223}/json/list" > /dev/null 2>&1; then
  # La ventana, al frente, justo antes de empezar.
  #
  # Las pruebas de Rust que van delante graban la pantalla y abren la cámara
  # durante minutos, y en el camino se llevan el foco. Sin devolverlo, los casos
  # del editor fallan con «no apareció el campo para escribir» o «dibujar un
  # rectángulo no crea ninguna figura»: en segundo plano el navegador deja de
  # entregar fotogramas y el reparto del foco cambia.
  #
  # Son fallos que hablan de esta máquina y no de Snat, y se colaban en el libro
  # de seguimiento como si fueran defectos.
  powershell -NoProfile -ExecutionPolicy Bypass -File tools/al-frente.ps1     || echo "  (sin poder traer la ventana al frente; puede haber fallos del editor)"
  sleep 2

  node tools/pruebas-de-uso.mjs "${SNAT_PUERTO:-9223}" "$uso" \
    > "$evidencia/uso.log" 2>&1 || echo "  (hubo fallos; siguen en el informe)"
else
  echo "  no hay ninguna ventana de Snat escuchando en ${SNAT_PUERTO:-9223}:"
  echo "  la trazabilidad saldrá sin pruebas de uso."
fi

echo "=== Trazabilidad ==="
python tools/trazabilidad.py "$evidencia/rust.log" "$evidencia/vitest.json" "$uso" "$fecha"

echo "=== Libro de seguimiento ==="
python tools/seguimiento.py
