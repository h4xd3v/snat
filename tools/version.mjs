// Cambia la versión de Snat en todos los sitios donde está escrita.
//
//     node tools/version.mjs 0.3.0
//
// Son cuatro archivos y tienen que coincidir: Cargo.toml manda —es lo que lee
// el ejecutable y enseña la cabecera—, y Tauri exige que tauri.conf.json diga
// lo mismo para nombrar el instalador. Cambiarlos a mano es olvidarse de uno,
// que es justo lo que pasó: la aplicación se quedó en 0.1.0 durante cinco
// historias nuevas.
//
// Después hay que refrescar Cargo.lock, que guarda la versión de cada crate del
// espacio de trabajo:
//
//     cargo update --workspace --offline
//
// Y anotar la entrada en CHANGELOG.md, que esto no escribe por nadie.

import { readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const raiz = join(dirname(fileURLToPath(import.meta.url)), '..')
const version = process.argv[2]

if (!/^\d+\.\d+\.\d+$/.test(version ?? '')) {
  console.error('uso: node tools/version.mjs MAYOR.MENOR.PARCHE')
  process.exit(1)
}

/** Sustituye la primera coincidencia y falla si no hay ninguna. */
function cambia(archivo, patron, reemplazo) {
  const ruta = join(raiz, archivo)
  const antes = readFileSync(ruta, 'utf8')
  if (!patron.test(antes)) {
    console.error(`${archivo}: no se encontró la versión`)
    process.exit(1)
  }
  writeFileSync(ruta, antes.replace(patron, reemplazo))
  console.log(`${archivo} → ${version}`)
}

cambia('Cargo.toml', /^version = "\d+\.\d+\.\d+"$/m, `version = "${version}"`)
cambia('package.json', /^  "version": "\d+\.\d+\.\d+",$/m, `  "version": "${version}",`)
cambia('src-tauri/tauri.conf.json', /^  "version": "\d+\.\d+\.\d+",$/m, `  "version": "${version}",`)

// El lock lleva la versión dos veces: en la raíz y en el paquete «» que la
// describe. Las dos primeras coincidencias son esas; las demás son dependencias.
const lock = join(raiz, 'package-lock.json')
let restantes = 2
writeFileSync(
  lock,
  readFileSync(lock, 'utf8').replace(/"version": "\d+\.\d+\.\d+"/g, (todo) =>
    restantes-- > 0 ? `"version": "${version}"` : todo,
  ),
)
console.log(`package-lock.json → ${version}`)
console.log('ahora: cargo update --workspace --offline, y la entrada en CHANGELOG.md')
