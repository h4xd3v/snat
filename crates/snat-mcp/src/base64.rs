//! Base64, para meter una imagen en una respuesta de MCP.
//!
//! Son veinte líneas y no hace falta traerse una dependencia para esto. El
//! alfabeto es el estándar (RFC 4648) con relleno, que es lo que espera el
//! cliente al leer un contenido de tipo imagen.

const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Codifica los bytes en base64 con relleno.
pub fn codifica(bytes: &[u8]) -> String {
    let mut salida = String::with_capacity(bytes.len().div_ceil(3) * 4);

    for grupo in bytes.chunks(3) {
        // Los tres bytes se juntan en 24 bits y salen en cuatro de seis.
        let a = u32::from(grupo[0]);
        let b = grupo.get(1).copied().map_or(0, u32::from);
        let c = grupo.get(2).copied().map_or(0, u32::from);
        let trio = (a << 16) | (b << 8) | c;

        salida.push(ALFABETO[(trio >> 18) as usize & 63] as char);
        salida.push(ALFABETO[(trio >> 12) as usize & 63] as char);
        salida.push(if grupo.len() > 1 {
            ALFABETO[(trio >> 6) as usize & 63] as char
        } else {
            '='
        });
        salida.push(if grupo.len() > 2 { ALFABETO[trio as usize & 63] as char } else { '=' });
    }

    salida
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_vectores_de_la_norma() {
        // Los del RFC 4648, que cubren los tres restos posibles.
        assert_eq!(codifica(b""), "");
        assert_eq!(codifica(b"f"), "Zg==");
        assert_eq!(codifica(b"fo"), "Zm8=");
        assert_eq!(codifica(b"foo"), "Zm9v");
        assert_eq!(codifica(b"foob"), "Zm9vYg==");
        assert_eq!(codifica(b"fooba"), "Zm9vYmE=");
        assert_eq!(codifica(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn los_bytes_altos_tambien() {
        // Una imagen es binario, no texto: el byte 255 tiene que salir entero.
        assert_eq!(codifica(&[0xFF, 0xFE, 0xFD]), "//79");
        assert_eq!(codifica(&[0x00, 0x00, 0x00]), "AAAA");
    }

    #[test]
    fn la_longitud_siempre_es_multiplo_de_cuatro() {
        for tamanyo in 0..32 {
            let bytes = vec![0xA5; tamanyo];
            assert_eq!(codifica(&bytes).len() % 4, 0, "con {tamanyo} bytes");
        }
    }
}
