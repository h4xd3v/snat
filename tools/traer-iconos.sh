#!/usr/bin/env bash
#
# Descarga a assets/icons/fluent/ los SVG que declara assets/icons/fluent/iconos.lista.
#
#   bash tools/traer-iconos.sh            # solo los que faltan
#   bash tools/traer-iconos.sh --todos    # vuelve a bajarlos todos
#
# Se ejecuta a mano cuando se añade un icono a la lista. Los SVG resultantes se
# versionan, igual que los PNG de tools/icon-gen: ni la compilación normal ni la CI
# tocan la red.
#
# Fuente: microsoft/fluentui-system-icons (MIT, (c) 2020 Microsoft Corporation).

set -euo pipefail

raiz="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
destino="$raiz/assets/icons/fluent"
lista="$destino/iconos.lista"
base="https://raw.githubusercontent.com/microsoft/fluentui-system-icons/main/assets"

rehacer=0
[ "${1:-}" = "--todos" ] && rehacer=1

[ -f "$lista" ] || { echo "No encuentro $lista" >&2; exit 1; }

# `image_multiple` -> `Image Multiple`. Los acrónimos no se deducen: para esos, la
# lista trae la carpeta en la quinta columna.
carpeta_de() {
  echo "$1" | awk -F_ '{for(i=1;i<=NF;i++){printf "%s%s", toupper(substr($i,1,1)) substr($i,2), (i<NF?" ":"")}}'
}

bajados=0 omitidos=0 fallos=0

while read -r nombre fluent tamanyo variantes carpeta; do
  # Comentarios y líneas en blanco.
  [ -z "${nombre:-}" ] && continue
  case "$nombre" in \#*) continue ;; esac
  if [ -z "${variantes:-}" ]; then
    echo "Línea mal formada en iconos.lista: $nombre" >&2
    fallos=$((fallos + 1))
    continue
  fi

  [ -z "${carpeta:-}" ] && carpeta="$(carpeta_de "$fluent")"
  codificada="${carpeta// /%20}"

  IFS=',' read -ra lista_variantes <<< "$variantes"
  for variante in "${lista_variantes[@]}"; do
    archivo="ic_fluent_${fluent}_${tamanyo}_${variante}.svg"
    if [ -f "$destino/$archivo" ] && [ "$rehacer" -eq 0 ]; then
      omitidos=$((omitidos + 1))
      continue
    fi
    url="$base/$codificada/SVG/$archivo"
    codigo="$(curl -sS -o "$destino/$archivo.parcial" -w '%{http_code}' "$url" || echo 000)"
    if [ "$codigo" = "200" ]; then
      mv "$destino/$archivo.parcial" "$destino/$archivo"
      bajados=$((bajados + 1))
      printf '  %s\n' "$archivo"
    else
      rm -f "$destino/$archivo.parcial"
      # El 404 casi siempre es la carpeta mal deducida por un acrónimo: añade la
      # quinta columna en iconos.lista con el nombre exacto de la carpeta.
      printf 'FALLO %s (HTTP %s)\n        %s\n' "$archivo" "$codigo" "$url" >&2
      fallos=$((fallos + 1))
    fi
  done
done < "$lista"

# El aviso de copyright que exige la licencia MIT. Sin él no se puede redistribuir.
licencia="$destino/LICENCIA-fluent.txt"
if [ ! -f "$licencia" ] || [ "$rehacer" -eq 1 ]; then
  if curl -sS -o "$licencia.parcial" \
      "https://raw.githubusercontent.com/microsoft/fluentui-system-icons/main/LICENSE"; then
    mv "$licencia.parcial" "$licencia"
    echo "  LICENCIA-fluent.txt"
  else
    rm -f "$licencia.parcial"
    echo "FALLO al traer LICENSE: los iconos no se pueden redistribuir sin él" >&2
    fallos=$((fallos + 1))
  fi
fi

echo "Bajados $bajados, ya estaban $omitidos, fallos $fallos."
[ "$fallos" -eq 0 ] || exit 1
