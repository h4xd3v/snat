//! Composición del puntero del ratón sobre una captura (HU-01, cursor opcional).
//!
//! # Por qué hace falta este módulo
//!
//! Windows Graphics Capture no dibuja el cursor: la ruta que usa `xcap` lo
//! desactiva y no expone la opción. Incluirlo obliga a leerlo por separado con
//! `GetCursorInfo` y a componerlo a mano sobre los píxeles ya capturados.
//!
//! # Cómo se lee un cursor
//!
//! Un `HCURSOR` no es una imagen: es un icono con dos mapas de bits. El de color
//! trae los píxeles y el de máscara dice qué se ve. Hay tres variantes vivas en
//! Windows y las tres se dan en la práctica:
//!
//! 1. **Color con alfa** (la flecha normal, las manos del navegador): mapa de
//!    color de 32 bits con canal alfa propio. La máscara sobra.
//! 2. **Color sin alfa** (cursores antiguos y de terceros): el alfa está a cero
//!    en todos los píxeles y la transparencia sale de la máscara AND.
//! 3. **Monocromo** (la I de texto): no hay mapa de color. La máscara tiene el
//!    doble de alto y lleva las partes AND y XOR una encima de otra.
//!
//! La parte que habla con el sistema se queda en [`capture_cursor`]; el resto
//! son funciones puras sobre bytes, que es lo que se puede probar sin pantalla.

use image::{Rgba, RgbaImage};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HBITMAP, HDC, RGBQUAD, ReleaseDC,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, CopyIcon, DestroyIcon, GetCursorInfo, GetIconInfo, HICON, ICONINFO,
};

use crate::error::{CaptureError, Result};
use crate::screenshot::Screenshot;

/// El puntero del ratón capturado, listo para componerse sobre una imagen.
///
/// La posición es la del píxel superior izquierdo del dibujo en el escritorio
/// virtual, ya descontado el punto activo (*hotspot*): la punta de la flecha
/// está donde el usuario apuntaba, no la esquina del mapa de bits.
#[derive(Debug, Clone)]
pub struct CursorImage {
    image: RgbaImage,
    origin: (i32, i32),
}

impl CursorImage {
    /// Píxeles del puntero en RGBA con alfa recto.
    #[must_use]
    pub const fn image(&self) -> &RgbaImage {
        &self.image
    }

    /// Esquina superior izquierda del dibujo en el escritorio virtual.
    #[must_use]
    pub const fn origin(&self) -> (i32, i32) {
        self.origin
    }

    /// Compone el puntero sobre una captura ya tomada.
    ///
    /// Los límites de la captura y la posición del cursor están en coordenadas
    /// del escritorio virtual, pero la imagen puede tener otra resolución si el
    /// monitor lleva escalado de Windows. Por eso el destino se calcula en
    /// proporción al tamaño real de la imagen y no restando coordenadas a secas.
    ///
    /// Un puntero que caiga fuera de la captura no se dibuja, y uno a caballo
    /// del borde se dibuja a medias: recortar es más útil que descartar.
    pub fn blend_into(&self, shot: &mut Screenshot) {
        let bounds = shot.bounds();
        if bounds.width == 0 || bounds.height == 0 {
            return;
        }

        let offset_x = i64::from(self.origin.0) - i64::from(bounds.x);
        let offset_y = i64::from(self.origin.1) - i64::from(bounds.y);

        let dest_x = offset_x * i64::from(shot.width()) / i64::from(bounds.width);
        let dest_y = offset_y * i64::from(shot.height()) / i64::from(bounds.height);

        let (Ok(dest_x), Ok(dest_y)) = (i32::try_from(dest_x), i32::try_from(dest_y)) else {
            tracing::debug!(?dest_x, ?dest_y, "el puntero cae fuera del rango representable");
            return;
        };

        blend_at(shot.image_mut(), &self.image, dest_x, dest_y);
    }
}

/// Lee el puntero del ratón tal como está en este instante.
///
/// Devuelve `None` cuando el puntero está oculto, que es lo normal mientras se
/// escribe o en pantalla completa: no es un error, simplemente no hay nada que
/// componer.
///
/// Conviene llamarla **antes** de capturar la pantalla y no después: leer el
/// cursor es inmediato y capturar cuesta decenas de milisegundos, así que ese
/// orden deja la flecha donde el usuario la vio al disparar.
///
/// # Errors
///
/// Devuelve [`CaptureError::Cursor`] si el sistema rechaza alguna de las
/// llamadas necesarias para leer el icono o sus mapas de bits.
pub fn capture_cursor() -> Result<Option<CursorImage>> {
    let mut info = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };

    // SAFETY: `info` está inicializado y `cbSize` declara su tamaño real, que es
    // la única precondición de GetCursorInfo.
    unsafe { GetCursorInfo(&mut info) }.map_err(CaptureError::cursor)?;

    if info.flags.0 & CURSOR_SHOWING.0 == 0 || info.hCursor.0.is_null() {
        return Ok(None);
    }

    // El handle que devuelve GetCursorInfo es del sistema y puede cambiar bajo
    // nuestros pies en cuanto el usuario mueva el ratón sobre otra ventana.
    // Copiarlo nos da un icono propio y estable durante la lectura.
    // SAFETY: `hCursor` acaba de comprobarse no nulo.
    let icon = OwnedIcon(unsafe { CopyIcon(HICON(info.hCursor.0)) }.map_err(CaptureError::cursor)?);

    let mut raw = ICONINFO::default();
    // SAFETY: `icon` es un icono vivo y `raw` un ICONINFO válido para escribir.
    unsafe { GetIconInfo(icon.0, &mut raw) }.map_err(CaptureError::cursor)?;
    // A partir de aquí los dos mapas de bits son nuestros y hay que liberarlos.
    let icon_info = OwnedIconInfo(raw);

    // SAFETY: pedir el DC de toda la pantalla no tiene precondiciones.
    let dc = ScreenDc(unsafe { GetDC(None) });
    if dc.0.0.is_null() {
        return Err(CaptureError::cursor("el sistema no concedió un contexto de dispositivo"));
    }

    let image = decode(dc.0, &icon_info.0)?;
    let origin = (
        info.ptScreenPos.x - icon_info.0.xHotspot as i32,
        info.ptScreenPos.y - icon_info.0.yHotspot as i32,
    );

    tracing::debug!(
        width = image.width(),
        height = image.height(),
        ?origin,
        "puntero del ratón leído"
    );

    Ok(Some(CursorImage { image, origin }))
}

/// Convierte los mapas de bits de un icono en una imagen RGBA.
///
/// Distingue las tres variantes descritas en la documentación del módulo a
/// partir de si hay mapa de color y de si ese mapa trae alfa.
fn decode(dc: HDC, info: &ICONINFO) -> Result<RgbaImage> {
    let mask_size = measure(info.hbmMask)?;

    if info.hbmColor.0.is_null() {
        // Monocromo: la máscara lleva AND y XOR apiladas, de ahí el alto doble.
        let height = mask_size.1 / 2;
        if height == 0 {
            return Err(CaptureError::cursor("la máscara del puntero no tiene alto útil"));
        }

        let bits = read_mono(dc, info.hbmMask, mask_size.0, mask_size.1)?;
        return Ok(compose_monochrome(&bits, mask_size.0, height));
    }

    let (width, height) = measure(info.hbmColor)?;
    if width == 0 || height == 0 {
        return Err(CaptureError::cursor("el mapa de color del puntero está vacío"));
    }

    let color = read_bgra(dc, info.hbmColor, width, height)?;
    let mask = read_mono(dc, info.hbmMask, width, height)?;
    Ok(compose_color(&color, &mask, width, height))
}

/// Anchura y altura de un mapa de bits de GDI.
fn measure(bitmap: HBITMAP) -> Result<(u32, u32)> {
    let mut described = BITMAP::default();

    // SAFETY: `described` es un BITMAP válido y se declara su tamaño exacto.
    let written = unsafe {
        GetObjectW(
            bitmap.into(),
            size_of::<BITMAP>() as i32,
            Some(std::ptr::from_mut(&mut described).cast()),
        )
    };
    if written == 0 {
        return Err(CaptureError::cursor("GetObjectW no describió el mapa de bits del puntero"));
    }

    let width = u32::try_from(described.bmWidth)
        .map_err(|_| CaptureError::cursor("anchura de puntero negativa"))?;
    let height = u32::try_from(described.bmHeight)
        .map_err(|_| CaptureError::cursor("altura de puntero negativa"))?;
    Ok((width, height))
}

/// Cabecera de DIB para leer `height` filas de `width` píxeles a `bits` bpp.
///
/// El alto va en negativo a propósito: así GDI entrega las filas de arriba abajo,
/// que es el orden en que las quiere `image`, en vez del orden invertido con el
/// que se guardan los mapas de bits por defecto.
const fn header(width: u32, height: u32, bits: u16) -> BITMAPINFOHEADER {
    BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width as i32,
        biHeight: -(height as i32),
        biPlanes: 1,
        biBitCount: bits,
        biCompression: BI_RGB.0,
        biSizeImage: 0,
        biXPelsPerMeter: 0,
        biYPelsPerMeter: 0,
        biClrUsed: 0,
        biClrImportant: 0,
    }
}

/// `BITMAPINFO` con sitio para la paleta de dos entradas que exige 1 bpp.
///
/// El `BITMAPINFO` de windows-rs declara una sola entrada de paleta; leer un
/// mapa monocromo con esa estructura haría que GDI escribiera la segunda entrada
/// fuera del objeto. Esta variante reserva las dos.
#[repr(C)]
struct MonoInfo {
    header: BITMAPINFOHEADER,
    colors: [RGBQUAD; 2],
}

/// Lee un mapa de bits monocromo como bits crudos, una fila cada `mono_stride`.
fn read_mono(dc: HDC, bitmap: HBITMAP, width: u32, height: u32) -> Result<Vec<u8>> {
    let stride = mono_stride(width);
    let mut bits = vec![0_u8; stride * height as usize];

    let mut info = MonoInfo { header: header(width, height, 1), colors: [RGBQUAD::default(); 2] };

    // SAFETY: `bits` tiene exactamente los `stride * height` bytes que describe
    // la cabecera, y `MonoInfo` empieza por un BITMAPINFOHEADER seguido de la
    // paleta que 1 bpp requiere.
    let copied = unsafe {
        GetDIBits(
            dc,
            bitmap,
            0,
            height,
            Some(bits.as_mut_ptr().cast()),
            std::ptr::from_mut(&mut info).cast(),
            DIB_RGB_COLORS,
        )
    };

    if copied == 0 {
        return Err(CaptureError::cursor("GetDIBits no devolvió la máscara del puntero"));
    }
    Ok(bits)
}

/// Lee un mapa de bits de color como BGRA de 8 bits por canal, sin relleno.
fn read_bgra(dc: HDC, bitmap: HBITMAP, width: u32, height: u32) -> Result<Vec<u8>> {
    let mut pixels = vec![0_u8; width as usize * height as usize * 4];
    let mut info =
        BITMAPINFO { bmiHeader: header(width, height, 32), bmiColors: [RGBQUAD::default(); 1] };

    // SAFETY: a 32 bpp cada fila ocupa `width * 4` bytes exactos —no hay relleno
    // que alinear—, así que el búfer tiene el tamaño que describe la cabecera.
    // BI_RGB a 32 bpp no usa paleta, por lo que la entrada única basta.
    let copied = unsafe {
        GetDIBits(
            dc,
            bitmap,
            0,
            height,
            Some(pixels.as_mut_ptr().cast()),
            std::ptr::from_mut(&mut info),
            DIB_RGB_COLORS,
        )
    };

    if copied == 0 {
        return Err(CaptureError::cursor("GetDIBits no devolvió los colores del puntero"));
    }
    Ok(pixels)
}

/// Bytes por fila de un mapa de 1 bit por píxel: GDI alinea cada fila a 4 bytes.
const fn mono_stride(width: u32) -> usize {
    (width as usize).div_ceil(32) * 4
}

/// `true` si el bit de la máscara en `(x, y)` está a 1.
///
/// En la máscara AND un bit a 1 significa «deja pasar el fondo», es decir
/// transparente. Dentro de cada byte los píxeles van del bit más significativo
/// al menos.
///
/// Un índice fuera del búfer se trata como transparente en vez de entrar en
/// pánico: un mapa de bits truncado debe degradar la imagen, no tumbar la captura.
fn mask_bit(bits: &[u8], stride: usize, x: u32, y: u32) -> bool {
    let column = x as usize;
    let index = y as usize * stride + column / 8;
    bits.get(index).is_some_and(|byte| byte & (0x80_u8 >> (column % 8)) != 0)
}

/// Compone un puntero en color a partir de sus píxeles BGRA y su máscara AND.
///
/// Los cursores modernos traen canal alfa y la máscara sobra; los antiguos lo
/// dejan a cero y la transparencia sale de la máscara. Mirar si algún píxel
/// tiene alfa distinto de cero es el mismo criterio que aplica Windows al
/// dibujarlos, y es el único disponible: el formato no marca la diferencia.
fn compose_color(bgra: &[u8], mask: &[u8], width: u32, height: u32) -> RgbaImage {
    let has_alpha = bgra.chunks_exact(4).any(|pixel| pixel[3] != 0);
    let stride = mono_stride(width);

    RgbaImage::from_fn(width, height, |x, y| {
        let index = (y as usize * width as usize + x as usize) * 4;
        let Some(pixel) = bgra.get(index..index + 4) else { return Rgba([0, 0, 0, 0]) };

        let alpha = if has_alpha {
            pixel[3]
        } else if mask_bit(mask, stride, x, y) {
            0
        } else {
            255
        };

        Rgba([pixel[2], pixel[1], pixel[0], alpha])
    })
}

/// Compone un puntero monocromo, como la I de inserción de texto.
///
/// Su máscara tiene el doble de alto: arriba la parte AND y abajo la XOR. La
/// combinación AND=1 y XOR=1 significa «invierte el fondo», que no se puede
/// resolver sin conocerlo; se aproxima con blanco, que es lo que mantiene
/// legible una I de texto sobre los fondos oscuros donde se usa la inversión.
fn compose_monochrome(mask: &[u8], width: u32, height: u32) -> RgbaImage {
    let stride = mono_stride(width);

    RgbaImage::from_fn(width, height, |x, y| {
        let and = mask_bit(mask, stride, x, y);
        let xor = mask_bit(mask, stride, x, y + height);

        match (and, xor) {
            (true, false) => Rgba([0, 0, 0, 0]),
            (true, true) | (false, true) => Rgba([255, 255, 255, 255]),
            (false, false) => Rgba([0, 0, 0, 255]),
        }
    })
}

/// Mezcla un sprite RGBA sobre un lienzo en la posición indicada.
///
/// Composición «source over» con alfa recto, recortada a los límites del lienzo.
fn blend_at(canvas: &mut RgbaImage, sprite: &RgbaImage, dest_x: i32, dest_y: i32) {
    let (canvas_width, canvas_height) = (canvas.width(), canvas.height());

    for (sprite_x, sprite_y, source) in sprite.enumerate_pixels() {
        if source.0[3] == 0 {
            continue;
        }

        let Some(x) = offset(dest_x, sprite_x, canvas_width) else { continue };
        let Some(y) = offset(dest_y, sprite_y, canvas_height) else { continue };

        let target = canvas.get_pixel_mut(x, y);
        *target = over(*source, *target);
    }
}

/// Traslada una coordenada del sprite al lienzo, o `None` si cae fuera.
fn offset(base: i32, delta: u32, limit: u32) -> Option<u32> {
    let absolute = i64::from(base) + i64::from(delta);
    let absolute = u32::try_from(absolute).ok()?;
    (absolute < limit).then_some(absolute)
}

/// Composición «source over» de un píxel sobre otro, con alfa recto.
fn over(source: Rgba<u8>, target: Rgba<u8>) -> Rgba<u8> {
    let alpha = u32::from(source.0[3]);
    if alpha == 255 {
        return source;
    }

    let inverse = 255 - alpha;
    let mix = |s: u8, t: u8| ((u32::from(s) * alpha + u32::from(t) * inverse) / 255) as u8;

    Rgba([
        mix(source.0[0], target.0[0]),
        mix(source.0[1], target.0[1]),
        mix(source.0[2], target.0[2]),
        (alpha + u32::from(target.0[3]) * inverse / 255).min(255) as u8,
    ])
}

/// Suelta un `HICON` propio al salir de ámbito.
///
/// Existe para que los `?` de [`capture_cursor`] no filtren el icono copiado.
struct OwnedIcon(HICON);

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        // SAFETY: el icono lo creó CopyIcon y no se ha destruido antes.
        if let Err(err) = unsafe { DestroyIcon(self.0) } {
            tracing::debug!(?err, "DestroyIcon falló al soltar el puntero");
        }
    }
}

/// Suelta los dos mapas de bits que `GetIconInfo` crea para el llamante.
struct OwnedIconInfo(ICONINFO);

impl Drop for OwnedIconInfo {
    fn drop(&mut self) {
        for bitmap in [self.0.hbmMask, self.0.hbmColor] {
            if bitmap.0.is_null() {
                continue;
            }
            // SAFETY: ambos mapas los creó GetIconInfo y son nuestros.
            if !unsafe { DeleteObject(bitmap.into()) }.as_bool() {
                tracing::debug!("DeleteObject falló al soltar un mapa de bits del puntero");
            }
        }
    }
}

/// Suelta el contexto de dispositivo de pantalla al salir de ámbito.
struct ScreenDc(HDC);

impl Drop for ScreenDc {
    fn drop(&mut self) {
        // SAFETY: el DC lo concedió GetDC(None) y se devuelve con el mismo `None`.
        unsafe { ReleaseDC(None, self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Máscara AND de 8×2 donde la mitad izquierda de cada fila es transparente.
    ///
    /// Con 8 px de ancho cada fila ocupa un byte útil y tres de relleno.
    fn half_transparent_mask() -> Vec<u8> {
        vec![0b1111_0000, 0, 0, 0, 0b1111_0000, 0, 0, 0]
    }

    /// Píxeles BGRA de 8×2 en rojo carmín, con el alfa a elección.
    fn red_bgra(alpha: u8) -> Vec<u8> {
        [70_u8, 57, 230, alpha].repeat(8 * 2)
    }

    #[test]
    fn mono_stride_pads_rows_to_four_bytes() {
        assert_eq!(mono_stride(8), 4);
    }

    #[test]
    fn mono_stride_grows_every_thirty_two_pixels() {
        assert_eq!(mono_stride(33), 8);
    }

    #[test]
    fn mono_stride_of_a_typical_cursor() {
        assert_eq!(mono_stride(32), 4);
    }

    #[test]
    fn mask_bit_reads_the_most_significant_bit_first() {
        let bits = [0b1000_0000_u8, 0, 0, 0];
        assert!(mask_bit(&bits, 4, 0, 0));
        assert!(!mask_bit(&bits, 4, 1, 0));
    }

    #[test]
    fn mask_bit_advances_one_row_per_stride() {
        let bits = [0_u8, 0, 0, 0, 0b0100_0000, 0, 0, 0];
        assert!(mask_bit(&bits, 4, 1, 1));
    }

    #[test]
    fn mask_bit_treats_a_truncated_mask_as_transparent() {
        assert!(!mask_bit(&[], 4, 0, 0));
    }

    #[test]
    fn a_cursor_with_alpha_ignores_the_mask() {
        // El alfa dice «opaco» y la máscara dice «transparente»: gana el alfa.
        let image = compose_color(&red_bgra(255), &half_transparent_mask(), 8, 2);
        assert_eq!(image.get_pixel(0, 0).0[3], 255);
    }

    #[test]
    fn a_cursor_with_alpha_keeps_its_partial_transparency() {
        let image = compose_color(&red_bgra(128), &half_transparent_mask(), 8, 2);
        assert_eq!(image.get_pixel(0, 0).0[3], 128);
    }

    #[test]
    fn a_cursor_without_alpha_falls_back_to_the_mask() {
        let image = compose_color(&red_bgra(0), &half_transparent_mask(), 8, 2);
        // Los cuatro primeros píxeles tienen el bit de máscara a 1.
        assert_eq!(image.get_pixel(0, 0).0[3], 0);
        assert_eq!(image.get_pixel(4, 0).0[3], 255);
    }

    #[test]
    fn composing_a_colour_cursor_swaps_bgra_into_rgba() {
        let image = compose_color(&red_bgra(255), &half_transparent_mask(), 8, 2);
        assert_eq!(image.get_pixel(0, 0).0[..3], [230, 57, 70]);
    }

    #[test]
    fn a_truncated_colour_buffer_yields_transparent_pixels() {
        let image = compose_color(&[], &half_transparent_mask(), 8, 2);
        assert_eq!(*image.get_pixel(3, 1), Rgba([0, 0, 0, 0]));
    }

    #[test]
    fn a_monochrome_cursor_is_half_the_height_of_its_mask() {
        // 8×4: dos filas de AND y dos de XOR dan un cursor de 8×2.
        let mask = vec![0_u8; 4 * 4];
        assert_eq!(compose_monochrome(&mask, 8, 2).height(), 2);
    }

    #[test]
    fn a_monochrome_cursor_paints_black_where_and_and_xor_are_clear() {
        let mask = vec![0_u8; 4 * 4];
        assert_eq!(*compose_monochrome(&mask, 8, 2).get_pixel(0, 0), Rgba([0, 0, 0, 255]));
    }

    #[test]
    fn a_monochrome_cursor_is_transparent_where_only_the_and_bit_is_set() {
        // AND a 1 en la primera fila, XOR a 0 en la tercera.
        let mask = vec![0xFF_u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(*compose_monochrome(&mask, 8, 2).get_pixel(0, 0), Rgba([0, 0, 0, 0]));
    }

    #[test]
    fn a_monochrome_cursor_paints_white_where_the_xor_bit_is_set() {
        // XOR a 1 en la fila 0 de la mitad inferior, que empieza en el byte 8.
        let mask = vec![0_u8, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(*compose_monochrome(&mask, 8, 2).get_pixel(0, 0), Rgba([255, 255, 255, 255]));
    }

    #[test]
    fn an_inverting_pixel_is_approximated_with_white() {
        // AND y XOR a 1 en el mismo píxel: el caso «invierte el fondo».
        let mask = vec![0xFF_u8, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(*compose_monochrome(&mask, 8, 2).get_pixel(0, 0), Rgba([255, 255, 255, 255]));
    }

    #[test]
    fn over_returns_the_source_when_it_is_opaque() {
        let source = Rgba([230, 57, 70, 255]);
        assert_eq!(over(source, Rgba([0, 0, 0, 255])), source);
    }

    #[test]
    fn over_keeps_the_target_when_the_source_is_invisible() {
        let target = Rgba([13, 27, 42, 255]);
        assert_eq!(over(Rgba([230, 57, 70, 0]), target), target);
    }

    #[test]
    fn over_mixes_half_transparent_white_towards_the_middle() {
        let mixed = over(Rgba([255, 255, 255, 128]), Rgba([0, 0, 0, 255]));
        // 255 * 128 / 255 = 128, con el resto del destino a cero.
        assert_eq!(mixed.0[0], 128);
    }

    #[test]
    fn over_leaves_an_opaque_target_opaque() {
        assert_eq!(over(Rgba([255, 255, 255, 128]), Rgba([0, 0, 0, 255])).0[3], 255);
    }

    #[test]
    fn offset_rejects_a_negative_result() {
        assert_eq!(offset(-5, 2, 100), None);
    }

    #[test]
    fn offset_rejects_a_result_past_the_limit() {
        assert_eq!(offset(98, 5, 100), None);
    }

    #[test]
    fn offset_accepts_a_result_inside_the_limit() {
        assert_eq!(offset(10, 5, 100), Some(15));
    }

    #[test]
    fn blend_draws_the_sprite_at_the_requested_position() {
        let mut canvas = RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 255]));
        let sprite = RgbaImage::from_pixel(2, 2, Rgba([230, 57, 70, 255]));

        blend_at(&mut canvas, &sprite, 4, 4);

        assert_eq!(*canvas.get_pixel(4, 4), Rgba([230, 57, 70, 255]));
        assert_eq!(*canvas.get_pixel(3, 4), Rgba([0, 0, 0, 255]), "no debe pintar a la izquierda");
    }

    #[test]
    fn blend_clips_a_sprite_that_overflows_the_canvas() {
        let mut canvas = RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 255]));
        let sprite = RgbaImage::from_pixel(4, 4, Rgba([230, 57, 70, 255]));

        // La mitad derecha del sprite cae fuera del lienzo.
        blend_at(&mut canvas, &sprite, 8, 8);

        assert_eq!(*canvas.get_pixel(9, 9), Rgba([230, 57, 70, 255]));
    }

    #[test]
    fn blend_ignores_a_sprite_entirely_outside_the_canvas() {
        let mut canvas = RgbaImage::from_pixel(4, 4, Rgba([0, 0, 0, 255]));
        let sprite = RgbaImage::from_pixel(2, 2, Rgba([230, 57, 70, 255]));

        blend_at(&mut canvas, &sprite, 100, 100);

        assert!(canvas.pixels().all(|pixel| *pixel == Rgba([0, 0, 0, 255])));
    }

    #[test]
    fn blend_skips_fully_transparent_sprite_pixels() {
        let mut canvas = RgbaImage::from_pixel(4, 4, Rgba([13, 27, 42, 255]));
        let sprite = RgbaImage::from_pixel(2, 2, Rgba([230, 57, 70, 0]));

        blend_at(&mut canvas, &sprite, 0, 0);

        assert_eq!(*canvas.get_pixel(0, 0), Rgba([13, 27, 42, 255]));
    }

    // --- Composición sobre una captura ---

    use crate::screenshot::CaptureSource;
    use snat_core::Rect;

    fn cursor_at(x: i32, y: i32) -> CursorImage {
        CursorImage { image: RgbaImage::from_pixel(2, 2, Rgba([230, 57, 70, 255])), origin: (x, y) }
    }

    fn shot_of(bounds: Rect, width: u32, height: u32) -> Screenshot {
        let image = RgbaImage::from_pixel(width, height, Rgba([0, 0, 0, 255]));
        Screenshot::new(image, bounds, CaptureSource::VirtualDesktop)
    }

    #[test]
    fn the_cursor_lands_on_its_desktop_coordinates() {
        let mut shot = shot_of(Rect::new(0, 0, 100, 100), 100, 100);
        cursor_at(20, 30).blend_into(&mut shot);

        assert_eq!(*shot.image().get_pixel(20, 30), Rgba([230, 57, 70, 255]));
    }

    #[test]
    fn the_cursor_accounts_for_a_negative_desktop_origin() {
        // Un monitor a la izquierda del primario empieza en coordenadas negativas.
        let mut shot = shot_of(Rect::new(-200, -100, 400, 200), 400, 200);
        cursor_at(-150, -50).blend_into(&mut shot);

        assert_eq!(*shot.image().get_pixel(50, 50), Rgba([230, 57, 70, 255]));
    }

    #[test]
    fn the_cursor_scales_with_a_capture_larger_than_its_bounds() {
        // Imagen del doble de resolución que los límites declarados.
        let mut shot = shot_of(Rect::new(0, 0, 100, 100), 200, 200);
        cursor_at(20, 30).blend_into(&mut shot);

        assert_eq!(*shot.image().get_pixel(40, 60), Rgba([230, 57, 70, 255]));
    }

    #[test]
    fn a_cursor_outside_the_capture_leaves_it_untouched() {
        let mut shot = shot_of(Rect::new(0, 0, 100, 100), 100, 100);
        cursor_at(5_000, 5_000).blend_into(&mut shot);

        assert!(shot.image().pixels().all(|pixel| *pixel == Rgba([0, 0, 0, 255])));
    }

    #[test]
    fn the_cursor_survives_a_crop_of_the_frozen_desktop() {
        // Es el camino del overlay (HU-02, HU-03): se congela el escritorio, el
        // usuario recorta, y el puntero se compone sobre el recorte. Sus límites
        // ya no empiezan en el origen, que es donde falla restar a secas.
        let desktop = shot_of(Rect::new(0, 0, 400, 300), 400, 300);
        let mut cropped = crate::capture::crop_to(&desktop, Rect::new(100, 80, 120, 90)).unwrap();

        cursor_at(150, 120).blend_into(&mut cropped);

        assert_eq!(*cropped.image().get_pixel(50, 40), Rgba([230, 57, 70, 255]));
    }

    #[test]
    fn a_cursor_outside_the_crop_does_not_appear_in_it() {
        let desktop = shot_of(Rect::new(0, 0, 400, 300), 400, 300);
        let mut cropped = crate::capture::crop_to(&desktop, Rect::new(100, 80, 120, 90)).unwrap();

        // El puntero estaba en el escritorio, pero fuera de lo que se recortó.
        cursor_at(10, 10).blend_into(&mut cropped);

        assert!(cropped.image().pixels().all(|pixel| *pixel == Rgba([0, 0, 0, 255])));
    }

    #[test]
    fn blending_into_an_empty_capture_does_nothing() {
        let mut shot = shot_of(Rect::new(0, 0, 0, 0), 0, 0);
        cursor_at(0, 0).blend_into(&mut shot);

        assert_eq!(shot.width(), 0);
    }

    // --- Pruebas que necesitan una sesión interactiva ---

    #[test]
    #[ignore = "necesita una sesión interactiva con el puntero visible"]
    fn the_live_cursor_can_be_read() {
        // `None` no es un fallo nuestro: es el sistema diciendo que ahora mismo
        // no hay puntero que leer. Pasa con un vídeo a pantalla completa, que lo
        // esconde solo, y pasó en una pasada de la batería con YouTube delante.
        //
        // La condición que pide el `#[ignore]` —«con el puntero visible»— no se
        // cumplía, y fallar ahí da un fallo que habla del escritorio y no del
        // código. Es el mismo criterio que usa la prueba a mano de la panorámica
        // cuando la rueda sintética no llega a la ventana.
        let Some(cursor) = capture_cursor().unwrap() else {
            eprintln!("el sistema dice que el puntero está oculto; se omite");
            return;
        };

        assert!(cursor.image().width() > 0 && cursor.image().height() > 0);
    }
}
