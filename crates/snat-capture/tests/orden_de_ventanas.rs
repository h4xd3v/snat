//! Diagnóstico del orden en que se listan las ventanas (HU-03).
//!
//! `window_at` da por hecho que la lista va de la más al frente a la más al
//! fondo: devuelve la primera que contiene el punto. Si el orden estuviera al
//! revés, señalar una ventana pequeña encima de otra grande elegiría la grande.
//!
//! Necesita un escritorio de verdad con ventanas abiertas, así que va marcada
//! como ignorada:
//!
//! ```text
//! cargo test -p snat-capture --test orden_de_ventanas -- --ignored --nocapture
//! ```

use snat_capture::list_windows;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

/// La ventana que el sistema considera activa, como identificador de `WindowInfo`.
fn al_frente() -> u32 {
    // SAFETY: `GetForegroundWindow` no recibe punteros y puede devolver nulo.
    let hwnd: HWND = unsafe { GetForegroundWindow() };
    hwnd.0 as u32
}

#[test]
#[ignore = "necesita un escritorio con ventanas abiertas"]
fn la_lista_empieza_por_la_ventana_de_delante() {
    let ventanas = list_windows().expect("el sistema debería poder enumerar");
    let frente = al_frente();

    println!("\nventana al frente según el sistema: {frente}");
    println!("lista tal como la entrega Snat, de la primera a la última:");
    for (indice, v) in ventanas.iter().enumerate() {
        let marca = if v.id == frente { "  <-- la de delante" } else { "" };
        println!(
            "  [{indice:2}] {:<28} {:>5}x{:<5} en ({:>5},{:>5}){marca}",
            v.label().chars().take(28).collect::<String>(),
            v.bounds.width,
            v.bounds.height,
            v.bounds.x,
            v.bounds.y,
        );
    }

    let posicion = ventanas.iter().position(|v| v.id == frente);
    println!("\nposición de la ventana de delante: {posicion:?} de {}", ventanas.len());

    let Some(posicion) = posicion else {
        println!("(la ventana activa no está en la lista; no se puede concluir)");
        return;
    };

    assert_eq!(
        posicion,
        0,
        "la ventana de delante tendría que ser la primera de la lista, y está en {posicion} \
         de {}: la lista va al revés y `window_at` elegiría la de más al fondo",
        ventanas.len()
    );
}
