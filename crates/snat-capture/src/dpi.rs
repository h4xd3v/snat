//! Declararle a Windows que este proceso entiende de escalado.
//!
//! # Por qué hace falta, y por qué solo fuera de la aplicación
//!
//! Windows le enseña a un proceso que no lo declara una pantalla **virtual**:
//! con el escritorio al 150 %, un monitor de 2560×1440 se le presenta como
//! 1707×960, y lo que capture saldrá de ese tamaño y después borroso al verlo
//! al natural. La ventana de Snat no tiene el problema porque Tauri lo declara
//! en el manifiesto del ejecutable.
//!
//! Lo tienen los binarios que usan `snat-capture` **sin** esa ventana —hoy el
//! servidor MCP— y por eso esto vive aquí y no en cada uno: el que captura es
//! este crate, y la regla es suya.
//!
//! # Qué se declara
//!
//! Consciente **por monitor** (v2), que es lo que corresponde a quien captura
//! monitores distintos con escalados distintos. No hay vuelta atrás: Windows
//! deja fijarlo una sola vez y al principio del proceso.

/// Declara el proceso consciente del escalado, por monitor.
///
/// Devuelve `true` si quedó declarado. Un `false` no es motivo para no
/// capturar: significa que ya estaba declarado —por el manifiesto, o por una
/// llamada anterior— o que esta versión de Windows no admite la declaración por
/// monitor. En los dos casos se captura igual; lo único que cambia es si lo que
/// sale son píxeles reales o los de la pantalla virtual.
#[must_use]
pub fn make_process_aware() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
        };

        // SAFETY: la llamada no toca memoria nuestra; solo fija una propiedad
        // del proceso. Falla si ya estaba fijada, y eso se devuelve como
        // `false` en vez de tratarse como un error.
        let resultado =
            unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };

        match resultado {
            Ok(()) => {
                tracing::debug!("proceso declarado consciente del escalado, por monitor");
                true
            }
            Err(err) => {
                tracing::debug!(?err, "el escalado ya estaba declarado, o no se admite");
                false
            }
        }
    }

    #[cfg(not(windows))]
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declararlo_dos_veces_no_revienta() {
        // La segunda llamada falla a propósito en Windows —ya está fijado— y lo
        // que importa es que eso vuelva como `false` y no como un pánico: el
        // servidor MCP la hace al arrancar y no puede caerse por esto.
        let primera = make_process_aware();
        let segunda = make_process_aware();

        assert!(!segunda, "la segunda declaración debería decir que no hizo falta");
        let _ = primera;
    }
}
