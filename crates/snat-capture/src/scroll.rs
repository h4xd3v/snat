//! Captura con desplazamiento: la página entera, no solo lo que se ve (HU-04).
//!
//! El procedimiento es: capturar la ventana, mandarle una rueda de ratón,
//! esperar a que repinte, capturar otra vez, y repetir hasta que deje de bajar.
//! Lo que sale es una serie de fotogramas solapados que [`crate::stitch`] une.
//!
//! # Por qué se manda el mensaje y no se mueve el ratón
//!
//! La alternativa —`SendInput` con la rueda— desplazaría lo que hubiera bajo el
//! puntero real, obligaría a moverlo a la ventana objetivo y devolvería el
//! control al usuario en mitad de la operación. Mandar `WM_MOUSEWHEEL` directo
//! a la ventana no toca el ratón de nadie.
//!
//! # Lo que esto no puede hacer
//!
//! Una ventana solo se desplaza si atiende el mensaje. Los navegadores y los
//! visores de documentos lo hacen; algunas aplicaciones con dibujado propio
//! esperan la rueda por otra vía y se quedan quietas. Cuando eso pasa, la
//! captura se detiene sola en el primer fotograma que no aporta nada y el
//! usuario obtiene la ventana tal cual, que es el peor caso aceptable. La
//! variante manual de HU-05 existe justamente para esos casos.

use std::time::Duration;

use image::RgbaImage;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::WindowsAndMessaging::{
    CWP_SKIPINVISIBLE, ChildWindowFromPointEx, SendMessageW, WHEEL_DELTA, WM_MOUSEWHEEL,
};

use crate::error::{CaptureError, Result};
use crate::screenshot::Screenshot;
use crate::stitch::{Fingerprint, detect_scroll};

/// Cómo se recorre la página.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollOptions {
    /// Muescas de rueda por paso. Más avanza más rápido y solapa menos.
    pub notches: i16,
    /// Tope de fotogramas, para que una página infinita no llene la memoria.
    pub max_frames: usize,
    /// Espera tras cada desplazamiento, para que la ventana termine de repintar.
    pub settle: Duration,
}

impl Default for ScrollOptions {
    fn default() -> Self {
        Self {
            // Tres muescas mueven unas nueve líneas: bastante avance sin
            // acercarse a perder el solapamiento en una ventana normal.
            notches: 3,
            // A tres muescas por paso, doscientos fotogramas cubren una página
            // muy larga; más que eso casi siempre es un desplazamiento infinito.
            max_frames: 200,
            settle: Duration::from_millis(180),
        }
    }
}

/// Empaqueta el giro de la rueda tal como espera `WM_MOUSEWHEEL`.
///
/// El desplazamiento va en la mitad alta del parámetro y **lleva signo**:
/// negativo baja por el documento. La mitad baja son las teclas modificadoras,
/// que aquí siempre van vacías.
#[must_use]
pub const fn wheel_wparam(notches: i16) -> usize {
    let delta = notches.saturating_mul(WHEEL_DELTA as i16);
    ((delta as u16 as u32) << 16) as usize
}

/// Empaqueta un punto de la pantalla tal como espera `WM_MOUSEWHEEL`.
///
/// La `x` va en la mitad baja y la `y` en la alta, ambas con signo: un monitor
/// a la izquierda del primario tiene coordenadas negativas y hay que
/// conservarlas.
#[must_use]
pub const fn point_lparam(x: i16, y: i16) -> isize {
    (((y as u16 as u32) << 16) | (x as u16 as u32)) as i32 as isize
}

/// Manda una rueda de ratón a una ventana.
///
/// `notches` negativo baja por el documento; el punto va en coordenadas de
/// pantalla y decide qué zona de la ventana recibe el giro.
///
/// # Errors
///
/// No devuelve error: una ventana que ignora el mensaje no es un fallo, y es
/// indistinguible de una que lo atiende sin moverse. Quien llama se entera
/// porque el fotograma siguiente sale igual que el anterior.
pub fn wheel(window_id: u32, point: (i16, i16), notches: i16) {
    let target = scroll_target(handle_of(window_id), point);

    // SAFETY: mandar un mensaje a una ventana que puede haber desaparecido está
    // contemplado por la API: devuelve cero y no hace nada.
    unsafe {
        SendMessageW(
            target,
            WM_MOUSEWHEEL,
            Some(WPARAM(wheel_wparam(notches))),
            Some(LPARAM(point_lparam(point.0, point.1))),
        );
    }
}

/// Reconstruye el manejador de ventana a partir del identificador de `xcap`.
///
/// `xcap` lo guarda truncado a 32 bits; Windows garantiza que los `HWND` caben.
const fn handle_of(window_id: u32) -> HWND {
    HWND(window_id as usize as *mut std::ffi::c_void)
}

/// Ventana concreta que debe recibir la rueda.
///
/// Mandar `WM_MOUSEWHEEL` a la ventana de nivel superior no basta: los
/// navegadores basados en Chromium dibujan el contenido en ventanas hijas, y la
/// de arriba ignora la rueda. Fue exactamente lo que pasó al probarlo contra
/// Brave, que se quedó inmóvil hasta bajar por el árbol.
///
/// Se desciende con `ChildWindowFromPointEx` en vez de con `WindowFromPoint`
/// porque aquella recorre las hijas de una ventana concreta: si otra aplicación
/// tapa a la que se quiere capturar, se sigue acertando. `WindowFromPoint`
/// devolvería la de encima y se desplazaría lo que no toca.
fn scroll_target(root: HWND, point: (i16, i16)) -> HWND {
    let screen = POINT { x: i32::from(point.0), y: i32::from(point.1) };
    let mut current = root;

    // Un árbol de ventanas no llega a estas profundidades ni de lejos; el tope
    // solo evita quedarse dando vueltas si algún control se declara hijo de sí
    // mismo, cosa que algún control antiguo hace.
    for _ in 0..16 {
        let mut client = screen;

        // SAFETY: `current` es una ventana viva o nula; en el segundo caso la
        // llamada falla y se devuelve lo que se tenía.
        let converted = unsafe { ScreenToClient(current, &mut client) };
        if !converted.as_bool() {
            return current;
        }

        // SAFETY: igual que arriba. Devuelve nulo si no hay hija en el punto.
        let child = unsafe { ChildWindowFromPointEx(current, client, CWP_SKIPINVISIBLE) };

        if child.0.is_null() || child == current {
            return current;
        }
        current = child;
    }

    current
}

/// Captura una ventana entera recorriéndola de arriba abajo (HU-04).
///
/// Se detiene al llegar al final —cuando un fotograma ya no aporta contenido
/// nuevo—, al agotar [`ScrollOptions::max_frames`], o si la ventana deja de
/// responder al desplazamiento.
///
/// # Errors
///
/// Devuelve [`CaptureError::WindowNotFound`] si la ventana ya no existe y
/// [`CaptureError::Stitch`] si los fotogramas no se pueden unir, cosa que pasa
/// cuando el contenido salta de golpe mientras se captura.
pub fn capture_scrolling(window_id: u32, options: &ScrollOptions) -> Result<Screenshot> {
    let windows = crate::window::list_windows()?;
    let target = windows
        .iter()
        .find(|window| window.id == window_id)
        .ok_or(CaptureError::WindowNotFound { id: window_id })?;

    // El centro de la ventana es donde con más probabilidad hay contenido
    // desplazable, y no una barra de herramientas o una barra de estado.
    let point = window_center(target.bounds);

    let first = crate::window::capture_window(window_id)?.into_image();

    // El primer desplazamiento sirve además para averiguar qué parte de la
    // ventana se mueve: sin eso, el marco fijo impide reconocer nada.
    wheel(window_id, point, -options.notches);
    std::thread::sleep(options.settle);
    let second = crate::window::capture_window(window_id)?.into_image();

    let Some(viewport) = crate::stitch::detect_viewport(&first, &second) else {
        tracing::info!(window = window_id, "la ventana no se desplazó; se captura tal cual");
        return crate::window::capture_window(window_id);
    };
    tracing::debug!(?viewport, "zona desplazable detectada");

    let crop = |frame: &RgbaImage| {
        image::imageops::crop_imm(
            frame,
            viewport.x.unsigned_abs(),
            viewport.y.unsigned_abs(),
            viewport.width,
            viewport.height,
        )
        .to_image()
    };

    let mut frames: Vec<RgbaImage> = vec![crop(&first), crop(&second)];
    let mut previous = Fingerprint::of(&frames[1]);

    for step in 2..options.max_frames.max(2) {
        wheel(window_id, point, -options.notches);
        std::thread::sleep(options.settle);

        let next = crop(&crate::window::capture_window(window_id)?.into_image());
        let print = Fingerprint::of(&next);

        match detect_scroll(&previous, &print) {
            // El contenido no se movió: se acabó la página, o la ventana no
            // atiende la rueda. En ambos casos no hay nada más que capturar.
            Some(0) => {
                tracing::debug!(step, "la ventana dejó de desplazarse");
                break;
            }
            Some(shift) => tracing::trace!(step, shift, "fotograma nuevo"),
            None => {
                // El contenido saltó. Quedarse con lo que ya se tiene es mejor
                // que fallar entero o que coser dos trozos que no encajan.
                tracing::warn!(step, "el contenido saltó; se corta la captura aquí");
                break;
            }
        }

        frames.push(next);
        previous = print;
    }

    tracing::info!(window = window_id, frames = frames.len(), "captura con desplazamiento");
    crate::stitch::stitch(&frames)
}

/// Punto central de una ventana, acotado a lo que cabe en un `i16`.
///
/// Las coordenadas del mensaje son de 16 bits con signo; un escritorio virtual
/// enorme podría desbordarlas, y acotar es preferible a dar la vuelta al signo
/// y mandar la rueda al otro extremo de la pantalla.
fn window_center(bounds: snat_core::Rect) -> (i16, i16) {
    let x = bounds.x.saturating_add(bounds.width as i32 / 2);
    let y = bounds.y.saturating_add(bounds.height as i32 / 2);

    (
        x.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
        y.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
    )
}

#[cfg(test)]
mod tests {
    use snat_core::Rect;

    use super::*;

    /// Mitad alta de un parámetro, con signo.
    fn high(value: usize) -> i16 {
        ((value >> 16) & 0xFFFF) as u16 as i16
    }

    /// Mitad baja de un parámetro, con signo.
    fn low(value: isize) -> i16 {
        (value & 0xFFFF) as u16 as i16
    }

    #[test]
    fn one_notch_up_is_a_full_wheel_delta() {
        assert_eq!(high(wheel_wparam(1)), WHEEL_DELTA as i16);
    }

    #[test]
    fn scrolling_down_carries_a_negative_delta() {
        // Es el bit que decide si la página sube o baja; equivocarlo daría una
        // captura que recorre el documento hacia atrás.
        assert_eq!(high(wheel_wparam(-1)), -(WHEEL_DELTA as i16));
    }

    #[test]
    fn several_notches_multiply_the_delta() {
        assert_eq!(high(wheel_wparam(3)), 3 * WHEEL_DELTA as i16);
    }

    #[test]
    fn no_notches_means_no_movement() {
        assert_eq!(high(wheel_wparam(0)), 0);
    }

    #[test]
    fn the_modifier_keys_are_left_empty() {
        assert_eq!(wheel_wparam(2) & 0xFFFF, 0);
    }

    #[test]
    fn an_absurd_number_of_notches_saturates_instead_of_wrapping() {
        // Sin saturar, el producto daría la vuelta y la página subiría.
        assert!(high(wheel_wparam(i16::MAX)) > 0);
    }

    #[test]
    fn a_point_keeps_its_horizontal_coordinate() {
        assert_eq!(low(point_lparam(640, 480)), 640);
    }

    #[test]
    fn a_point_keeps_its_vertical_coordinate() {
        assert_eq!(high(point_lparam(640, 480) as usize), 480);
    }

    #[test]
    fn a_point_on_a_monitor_to_the_left_keeps_its_sign() {
        // Un segundo monitor a la izquierda del primario da `x` negativa.
        assert_eq!(low(point_lparam(-300, 200)), -300);
    }

    #[test]
    fn a_point_above_the_primary_monitor_keeps_its_sign() {
        assert_eq!(high(point_lparam(100, -50) as usize), -50);
    }

    #[test]
    fn the_centre_of_a_window_is_its_middle() {
        assert_eq!(window_center(Rect::new(100, 200, 400, 300)), (300, 350));
    }

    #[test]
    fn the_centre_of_a_window_on_a_negative_monitor_stays_negative() {
        assert_eq!(window_center(Rect::new(-2000, -100, 400, 200)), (-1800, 0));
    }

    #[test]
    fn an_enormous_desktop_clamps_instead_of_wrapping() {
        let centre = window_center(Rect::new(i32::MAX - 10, 0, 100, 100));
        assert_eq!(centre.0, i16::MAX);
    }

    #[test]
    fn the_default_options_scroll_downwards_in_useful_steps() {
        let options = ScrollOptions::default();
        assert!(options.notches > 0, "el sentido lo pone quien llama, con el signo");
        assert!(options.max_frames > 1);
    }

    // --- Pruebas que necesitan una ventana real ---

    #[test]
    #[ignore = "necesita una ventana desplazable en pantalla"]
    fn a_window_can_be_captured_by_scrolling() {
        let windows = crate::window::list_windows().unwrap();
        let front = windows.first().expect("debe haber alguna ventana");

        let options = ScrollOptions { max_frames: 4, ..ScrollOptions::default() };
        let page = capture_scrolling(front.id, &options).unwrap();

        assert!(page.height() >= front.bounds.height, "la página no creció");
    }
}
