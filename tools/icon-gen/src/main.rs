//! Genera los iconos de Snat a partir de los SVG de `assets/brand`.
//!
//! Se ejecuta a mano cuando cambia la marca:
//!
//! ```text
//! cargo run --manifest-path tools/icon-gen/Cargo.toml
//! ```
//!
//! Los archivos resultantes se versionan, de modo que ni la compilación normal
//! ni la CI necesitan esta herramienta.

use std::path::{Path, PathBuf};

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Tree};

/// Tamaños que se empaquetan dentro del `.ico` de Windows.
///
/// 16 y 32 son los que usa el Explorador, 48 el escritorio, 256 la vista de
/// iconos grandes y el instalador.
const ICO_SIZES: [u32; 6] = [16, 24, 32, 48, 128, 256];

/// Un PNG suelto que hay que generar.
struct PngTarget {
    svg: &'static str,
    out: &'static str,
    size: u32,
}

/// PNG que consumen Tauri y el bundler.
const PNG_TARGETS: [PngTarget; 5] = [
    PngTarget { svg: "snat-logo.svg", out: "32x32.png", size: 32 },
    PngTarget { svg: "snat-logo.svg", out: "128x128.png", size: 128 },
    PngTarget { svg: "snat-logo.svg", out: "128x128@2x.png", size: 256 },
    PngTarget { svg: "snat-logo.svg", out: "icon.png", size: 512 },
    PngTarget { svg: "snat-tray.svg", out: "tray.png", size: 32 },
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = project_root();
    let brand = root.join("assets").join("brand");
    let icons = root.join("src-tauri").join("icons");
    std::fs::create_dir_all(&icons)?;

    for target in &PNG_TARGETS {
        let png = render(&brand.join(target.svg), target.size)?;
        let out = icons.join(target.out);
        std::fs::write(&out, &png)?;
        println!("  {} ({} px)", out.display(), target.size);
    }

    let ico_path = icons.join("icon.ico");
    write_ico(&brand.join("snat-logo.svg"), &ico_path)?;
    println!("  {} ({:?})", ico_path.display(), ICO_SIZES);

    println!("Iconos generados.");
    Ok(())
}

/// Raíz del repositorio, deducida desde la ubicación de este manifiesto.
fn project_root() -> PathBuf {
    // CARGO_MANIFEST_DIR es `<raíz>/tools/icon-gen`.
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("el manifiesto vive dos niveles bajo la raíz del repositorio")
        .to_path_buf()
}

/// Rasteriza un SVG cuadrado al tamaño pedido y devuelve el PNG codificado.
fn render(svg: &Path, size: u32) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let data = std::fs::read(svg)?;
    let tree = Tree::from_data(&data, &Options::default())?;

    let source = tree.size();
    let scale = size as f32 / source.width().max(source.height());

    let mut pixmap = Pixmap::new(size, size).ok_or("tamaño de pixmap inválido")?;
    resvg::render(&tree, Transform::from_scale(scale, scale), &mut pixmap.as_mut());

    Ok(pixmap.encode_png()?)
}

/// Empaqueta varias resoluciones del mismo SVG en un `.ico` multiresolución.
fn write_ico(svg: &Path, out: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut dir = ico::IconDir::new(ico::ResourceType::Icon);

    for size in ICO_SIZES {
        let png = render(svg, size)?;
        let image = ico::IconImage::read_png(png.as_slice())?;
        dir.add_entry(ico::IconDirEntry::encode(&image)?);
    }

    let file = std::fs::File::create(out)?;
    dir.write(file)?;
    Ok(())
}
