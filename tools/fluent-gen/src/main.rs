//! Genera el sprite de iconos de la interfaz a partir de los SVG de Fluent
//! vendorizados en `assets/icons/fluent`.
//!
//! Se ejecuta a mano cuando cambia `assets/icons/fluent/iconos.lista`:
//!
//! ```text
//! bash tools/traer-iconos.sh                              # descarga lo que falte
//! cargo run --manifest-path tools/fluent-gen/Cargo.toml    # genera
//! ```
//!
//! Lo que produce se versiona, de modo que ni la compilación normal ni la CI
//! necesitan esta herramienta ni tocan la red. Misma decisión que `tools/icon-gen`.
//!
//! Salida:
//!
//! - `ui/src/lib/icons/SpriteGenerado.svelte` — los `<symbol>`, para montar una
//!   sola vez por ventana.
//!
//!   En PascalCase, como los demás componentes del proyecto. Lleva un bloque
//!   `<script>` vacío porque sin él `svelte-check` no lo reconoce como módulo.
//! - `ui/src/lib/icons/nombres.generated.ts` — el tipo `NombreDeIcono`, el tamaño
//!   nativo de cada uno y cuáles tienen variante rellena.
//!
//! El sprite va **embebido en el documento**, no como archivo externo: un `<use>`
//! que apunta a otro archivo no hereda `currentColor` y el icono sale negro. Ver el
//! skill `rust-svg-font-icons`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Un icono declarado en `iconos.lista`.
struct Icono {
    /// Vocabulario de Snat. Es el nombre que usa la interfaz y la base del `id`.
    nombre: String,
    /// Nombre `snake_case` del icono upstream.
    fluent: String,
    /// Tamaño nativo en píxeles. Nunca se escala: cada tamaño es un dibujo distinto.
    tamanyo: u32,
    /// `true` si además de `regular` hay que emitir la variante `filled`.
    relleno: bool,
    /// Carpeta upstream, cuando no se deduce del nombre (acrónimos como `Document PDF`).
    carpeta: Option<String>,
}

fn main() {
    // Los mensajes de error de esta herramienta son de varias líneas y dicen qué
    // hacer. Devolverlos desde `main` los imprimiría con `Debug`, es decir, con los
    // saltos de línea escapados como `\n` y todo en una sola línea ilegible. Así que
    // se imprimen a mano.
    if let Err(e) = ejecuta() {
        eprintln!("\nError: {e}");
        std::process::exit(1);
    }
}

fn ejecuta() -> Result<(), Box<dyn std::error::Error>> {
    let raiz = project_root();
    let fuente = raiz.join("assets").join("icons").join("fluent");
    let salida = raiz.join("ui").join("src").join("lib").join("icons");
    std::fs::create_dir_all(&salida)?;

    let iconos = lee_lista(&fuente.join("iconos.lista"))?;
    println!("{} iconos declarados.", iconos.len());

    // BTreeMap para que la salida salga ordenada y el diff sea estable: un generador
    // cuyo orden depende del sistema de archivos ensucia el repositorio por nada.
    let mut simbolos: BTreeMap<String, String> = BTreeMap::new();

    for icono in &iconos {
        simbolos.insert(
            format!("i-{}", icono.nombre),
            simbolo(&fuente, icono, "regular")?,
        );
        if icono.relleno {
            simbolos.insert(
                format!("i-{}-filled", icono.nombre),
                simbolo(&fuente, icono, "filled")?,
            );
        }
    }

    let sprite = salida.join("SpriteGenerado.svelte");
    std::fs::write(&sprite, render_sprite(&simbolos))?;
    println!("  {} ({} símbolos)", sprite.display(), simbolos.len());

    let nombres = salida.join("nombres.generated.ts");
    std::fs::write(&nombres, render_tipos(&iconos))?;
    println!("  {}", nombres.display());

    println!("Sprite generado.");
    Ok(())
}

/// Raíz del repositorio, deducida desde la ubicación de este manifiesto.
fn project_root() -> PathBuf {
    // CARGO_MANIFEST_DIR es `<raíz>/tools/fluent-gen`.
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("el manifiesto vive dos niveles bajo la raíz del repositorio")
        .to_path_buf()
}

/// Lee `iconos.lista`: columnas separadas por espacios, `#` comenta, blancos fuera.
///
/// La quinta columna —la carpeta upstream— es opcional y puede llevar espacios
/// (`Document PDF`), así que se junta todo lo que quede tras la cuarta.
fn lee_lista(ruta: &Path) -> Result<Vec<Icono>, Box<dyn std::error::Error>> {
    let texto = std::fs::read_to_string(ruta)
        .map_err(|e| format!("no puedo leer {}: {e}", ruta.display()))?;

    let mut iconos = Vec::new();

    for (indice, linea) in texto.lines().enumerate() {
        let numero = indice + 1;
        let limpia = linea.trim();
        if limpia.is_empty() || limpia.starts_with('#') {
            continue;
        }

        let campos: Vec<&str> = limpia.split_whitespace().collect();
        if campos.len() < 4 {
            return Err(format!(
                "{}:{numero}: hacen falta al menos 4 columnas \
                 (nombre, fluent, tamaño, variantes), hay {}",
                ruta.display(),
                campos.len()
            )
            .into());
        }

        let nombre = campos[0].to_string();
        let tamanyo: u32 = campos[2].parse().map_err(|_| {
            format!("{}:{numero}: «{}» no es un tamaño", ruta.display(), campos[2])
        })?;

        // Las variantes son `regular` o `regular,filled`. `filled` a secas no se
        // admite: el estado activo siempre necesita el reposo contra el que contrasta.
        let variantes: Vec<&str> = campos[3].split(',').map(str::trim).collect();
        if !variantes.contains(&"regular") {
            return Err(format!(
                "{}:{numero}: «{nombre}» no declara la variante regular",
                ruta.display()
            )
            .into());
        }
        for variante in &variantes {
            if *variante != "regular" && *variante != "filled" {
                return Err(format!(
                    "{}:{numero}: variante «{variante}» desconocida en «{nombre}»; \
                     solo regular y filled",
                    ruta.display()
                )
                .into());
            }
        }

        let carpeta = if campos.len() > 4 {
            Some(campos[4..].join(" "))
        } else {
            None
        };

        // Un nombre repetido daría dos <symbol> con el mismo id: gana el primero y el
        // segundo se pinta mal. Mejor pararlo aquí que perseguirlo en pantalla.
        if let Some(previo) = iconos.iter().find(|i: &&Icono| i.nombre == nombre) {
            return Err(format!(
                "{}:{numero}: «{nombre}» ya estaba declarado (como {})",
                ruta.display(),
                previo.fluent
            )
            .into());
        }

        iconos.push(Icono {
            nombre,
            fluent: campos[1].to_string(),
            tamanyo,
            relleno: variantes.contains(&"filled"),
            carpeta,
        });
    }

    if iconos.is_empty() {
        return Err(format!("{} no declara ningún icono", ruta.display()).into());
    }

    Ok(iconos)
}

/// Construye el `<symbol>` de un icono a partir de su SVG vendorizado.
fn simbolo(
    fuente: &Path,
    icono: &Icono,
    variante: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let archivo = format!(
        "ic_fluent_{}_{}_{variante}.svg",
        icono.fluent, icono.tamanyo
    );
    let ruta = fuente.join(&archivo);

    let svg = std::fs::read_to_string(&ruta).map_err(|e| {
        let carpeta = icono
            .carpeta
            .clone()
            .unwrap_or_else(|| carpeta_upstream(&icono.fluent));
        format!(
            "«{}»: no puedo leer {archivo} ({e}).\n  \
             Ejecuta `bash tools/traer-iconos.sh`. Si da 404, comprueba la carpeta \
             upstream: esperaba «{carpeta}»,\n  y los acrónimos van en mayúsculas \
             (Document PDF, no Document Pdf). Se corrige en la quinta columna de \
             iconos.lista.",
            icono.nombre
        )
    })?;

    comprueba_la_forma(&svg, icono, &archivo)?;

    // El `<path>` se copia tal cual —con su `d` y cualquier otro atributo— y solo se
    // le cambia el color. Así no se pierde nada por el camino.
    let path = recorta(&svg, "<path", "/>")
        .ok_or_else(|| format!("«{}»: el <path> de {archivo} no cierra con `/>`", icono.nombre))?;
    let path = path.replace("fill=\"#212121\"", "fill=\"currentColor\"");

    // Sin width ni height, y con el viewBox intacto: el tamaño lo pone el componente
    // desde CSS, y el viewBox es lo que permite escalar.
    Ok(format!(
        "<symbol id=\"{{ID}}\" viewBox=\"0 0 {0} {0}\">{path}</symbol>",
        icono.tamanyo
    ))
}

/// Verifica que el SVG tiene la forma que esta herramienta sabe traducir.
///
/// Los SVG de Fluent que usa Snat son un `<svg fill="none">` con un único
/// `<path fill="#212121">`: sin grupos, máscaras, `id` ni opacidades. Eso es lo que
/// permite generarlos sin un parser de XML.
///
/// Pero es una propiedad de *estos* archivos, no de SVG en general, y Microsoft puede
/// redibujar un icono mañana con una máscara dentro. Si eso pasa, esto falla con un
/// mensaje que dice qué hacer, en lugar de emitir un símbolo a medias que se vería
/// raro sin que nadie supiera por qué.
fn comprueba_la_forma(
    svg: &str,
    icono: &Icono,
    archivo: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let quien = &icono.nombre;

    let etiquetas: Vec<&str> = svg
        .match_indices('<')
        .filter_map(|(i, _)| {
            let resto = &svg[i + 1..];
            let nombre: &str = resto
                .split(|c: char| !c.is_ascii_alphanumeric())
                .next()
                .unwrap_or("");
            (!nombre.is_empty()).then_some(nombre)
        })
        .collect();

    for etiqueta in &etiquetas {
        if *etiqueta != "svg" && *etiqueta != "path" {
            return Err(format!(
                "«{quien}»: {archivo} trae un <{etiqueta}>, y esta herramienta solo \
                 sabe con <svg> y <path>.\n  \
                 Microsoft habrá redibujado el icono. Dos salidas honestas: elegir otro \
                 icono, o ampliar fluent-gen a propósito.\n  \
                 Lo que no se hace es relajar esta comprobación para que pase."
            )
            .into());
        }
    }

    let trazos = etiquetas.iter().filter(|e| **e == "path").count();
    if trazos != 1 {
        return Err(format!(
            "«{quien}»: {archivo} tiene {trazos} <path> y se esperaba exactamente 1.\n  \
             Ver el mensaje anterior: hay que ampliar fluent-gen o cambiar de icono."
        )
        .into());
    }

    let viewbox = format!("viewBox=\"0 0 {0} {0}\"", icono.tamanyo);
    if !svg.contains(&viewbox) {
        return Err(format!(
            "«{quien}»: {archivo} no trae {viewbox}.\n  \
             El tamaño de iconos.lista ({}) no cuadra con el del archivo. Sin viewBox \
             correcto el símbolo no se ve.",
            icono.tamanyo
        )
        .into());
    }

    if !svg.contains("fill=\"#212121\"") {
        return Err(format!(
            "«{quien}»: {archivo} no trae fill=\"#212121\", así que no hay color que \
             pasar a currentColor.\n  \
             Puede ser una variante `color` o `light`, que en Snat no se usan."
        )
        .into());
    }

    Ok(())
}

/// `image_multiple` → `Image Multiple`. Solo para el mensaje de error: los acrónimos
/// (`Document PDF`) no se deducen y van en la quinta columna de `iconos.lista`.
fn carpeta_upstream(fluent: &str) -> String {
    fluent
        .split('_')
        .map(|palabra| {
            let mut cs = palabra.chars();
            match cs.next() {
                Some(primera) => primera.to_uppercase().collect::<String>() + cs.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Devuelve el trozo de `texto` que va desde `desde` hasta el final de `hasta`.
fn recorta<'a>(texto: &'a str, desde: &str, hasta: &str) -> Option<&'a str> {
    let inicio = texto.find(desde)?;
    let fin = texto[inicio..].find(hasta)? + inicio + hasta.len();
    Some(&texto[inicio..fin])
}

/// El componente Svelte con todos los `<symbol>`.
fn render_sprite(simbolos: &BTreeMap<String, String>) -> String {
    let mut out = String::new();

    out.push_str(
        "<!--\n  \
         Generado por tools/fluent-gen. NO EDITAR: se sobrescribe en la siguiente\n  \
         ejecución. Los cambios van en assets/icons/fluent/iconos.lista.\n\n  \
         Iconos de Fluent UI System Icons, MIT, (c) 2020 Microsoft Corporation.\n  \
         Aviso de licencia en assets/icons/fluent/LICENCIA-fluent.txt.\n\n  \
         Se monta UNA SOLA VEZ por ventana, en la raíz. Montarlo dos veces duplica los\n  \
         id y el segundo juego de símbolos se pinta mal.\n\n  \
         Oculto con tamaño cero y no con display:none, que en algunos motores impide\n  \
         que los <use> que lo referencian se pinten.\n\
         -->\n",
    );

    // Un `<script>` vacío, y hace falta: sin él `svelte-check` no reconoce el archivo
    // como módulo y el `import` falla con «Could not find a declaration file for
    // module». Un componente de solo marcado es válido para Svelte, pero no basta
    // para que TypeScript le dé un tipo.
    out.push_str("<script lang=\"ts\"></script>\n\n");

    out.push_str(
        "<svg\n  \
         xmlns=\"http://www.w3.org/2000/svg\"\n  \
         aria-hidden=\"true\"\n  \
         focusable=\"false\"\n  \
         style=\"position:absolute;width:0;height:0;overflow:hidden\"\n\
         >\n",
    );

    for (id, plantilla) in simbolos {
        let _ = writeln!(out, "  {}", plantilla.replace("{ID}", id));
    }

    out.push_str("</svg>\n");
    out
}

/// Los tipos que consume la interfaz.
fn render_tipos(iconos: &[Icono]) -> String {
    let mut ordenados: Vec<&Icono> = iconos.iter().collect();
    ordenados.sort_by(|a, b| a.nombre.cmp(&b.nombre));

    let mut out = String::new();

    out.push_str(
        "/*\n \
         * Generado por tools/fluent-gen. NO EDITAR: se sobrescribe en la siguiente\n \
         * ejecución. Los cambios van en assets/icons/fluent/iconos.lista.\n \
         */\n\n",
    );

    out.push_str("/** Los iconos disponibles, en el vocabulario de Snat. */\n");
    out.push_str("export type NombreDeIcono =\n");
    for icono in &ordenados {
        let _ = writeln!(out, "  | '{}'", icono.nombre);
    }
    out.push_str("\n");

    out.push_str(
        "/**\n \
         * Tamaño con el que está dibujado cada icono.\n \
         *\n \
         * `Icono` lo usa como tamaño por omisión, y eso es deliberado: cada tamaño de\n \
         * Fluent es un dibujo distinto, redibujado para su rejilla de píxeles, así que\n \
         * pintar el de 24 a 16 px da trazos de 1,33 px que salen grises y sucios al\n \
         * lado del texto. Con esto, acertar es lo que no cuesta trabajo.\n \
         */\n",
    );
    out.push_str("export const TAMANYO_NATIVO: Record<NombreDeIcono, number> = {\n");
    for icono in &ordenados {
        let _ = writeln!(out, "  '{}': {},", icono.nombre, icono.tamanyo);
    }
    out.push_str("}\n\n");

    out.push_str(
        "/**\n \
         * Los que tienen variante rellena, para el estado activo.\n \
         *\n \
         * Rellenar el icono es como Snat marca «esto está seleccionado» sin usar el\n \
         * rojo, que la guía de marca reserva para lo accionable.\n \
         */\n",
    );
    out.push_str("export const TIENE_RELLENO: ReadonlySet<NombreDeIcono> = new Set([\n");
    for icono in ordenados.iter().filter(|i| i.relleno) {
        let _ = writeln!(out, "  '{}',", icono.nombre);
    }
    out.push_str("])\n");

    out
}
