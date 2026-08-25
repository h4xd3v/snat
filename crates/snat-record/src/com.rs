//! El apartamento COM del proceso.
//!
//! Vive aparte porque lo necesitan dos subsistemas que no se conocen entre sí
//! —el audio (HU-10) y la cámara (HU-09)— y porque la razón de hacerlo así no es
//! evidente y conviene contarla una sola vez.

use windows::Win32::System::Com::CoIncrementMTAUsage;

/// Deja el proceso listo para usar COM desde cualquier hebra.
///
/// # Por qué no se inicializa el apartamento de cada hebra
///
/// Lo evidente sería que cada hebra que usa COM llamara a `CoInitializeEx` y a
/// `CoUninitialize` al terminar. Rompe el programa: **la grabación siguiente se
/// cae con una violación de acceso**, reproducible, y también si se omite el
/// cierre. El fallo solo aparece cuando esa hebra vive a la vez que una sesión
/// de captura de pantalla y muere después; ni la hebra sola ni la captura sola
/// lo provocan.
///
/// `CoIncrementMTAUsage` es la pieza que Windows ofrece justo para esto: declara
/// que el proceso quiere un apartamento multihebra y lo mantiene en pie sin
/// atarlo al ciclo de vida de ninguna hebra. Las hebras que no inicializan nada
/// quedan dentro de él, que es lo que hace falta.
///
/// Se pide una sola vez y no se deshace: el apartamento tiene que durar lo que
/// dure el proceso.
pub fn ensure_apartment() {
    static MTA: std::sync::OnceLock<()> = std::sync::OnceLock::new();

    MTA.get_or_init(|| {
        // SAFETY: no recibe argumentos que validar. El testigo que devuelve se
        // descarta a propósito: soltarlo cerraría el apartamento, y sólo lo
        // cierra quien llama a `CoDecrementMTAUsage`, cosa que aquí no se hace.
        match unsafe { CoIncrementMTAUsage() } {
            Ok(_) => tracing::debug!("apartamento multihebra sostenido"),
            Err(err) => tracing::warn!(%err, "no se pudo sostener el apartamento multihebra"),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pedirlo_varias_veces_es_inofensivo() {
        // Lo llaman el audio y la cámara, y las dos pueden arrancar a la vez.
        ensure_apartment();
        ensure_apartment();
        ensure_apartment();
    }
}
