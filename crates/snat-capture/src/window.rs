//! Enumeración y captura de ventanas (HU-03).

use std::time::{Duration, Instant};

use serde::Serialize;
use snat_core::Rect;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::WindowsAndMessaging::{
    ANIMATIONINFO, GWL_EXSTYLE, GetWindowLongPtrW, IsWindowVisible, SPI_GETANIMATION,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW, WS_EX_TOOLWINDOW,
};
use xcap::Window;

use crate::error::{CaptureError, Result};
use crate::screenshot::{CaptureSource, Screenshot};

/// `true` si la ventana es de las que el sistema no considera de aplicación.
///
/// `WS_EX_TOOLWINDOW` es la marca con la que Windows dice «esto no sale en la
/// barra de tareas ni en Alt+Tab»: paletas flotantes, globos de notificación,
/// ayudas. No son ventanas que nadie fuera a elegir para capturar.
///
/// Y hay que descartarlas por algo más urgente: **capturarlas mata el proceso**.
/// La burbuja «Can't update Brave» —334x196, `WS_POPUP | WS_EX_TOOLWINDOW`, con
/// dueño— aborta con 0xc0000409 al intentarlo. Ver la nota de [`enumerate`].
///
/// La marca separa bien: de las nueve ventanas de un escritorio normal era la
/// única que la llevaba, y la única que reventaba. `WS_EX_LAYERED` no vale como
/// criterio —`cmd.exe` la lleva y se captura sin problema— ni tampoco
/// `WS_EX_NOREDIRECTIONBITMAP`, que lleva la terminal de Windows.
fn is_tool_window(id: u32) -> bool {
    let hwnd = HWND(id as usize as *mut core::ffi::c_void);

    // SAFETY: el identificador viene de la enumeración del sistema. Si la
    // ventana se cerró entre medias, `GetWindowLongPtrW` devuelve 0 y la ventana
    // se trata como normal; la captura posterior dará `WindowNotFound`.
    let extendido = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;

    extendido & WS_EX_TOOLWINDOW.0 != 0
}

/// Una ventana visible del escritorio.
///
/// La lista llega ordenada de la más al frente a la más al fondo, que es el
/// orden en que hay que buscar cuál está bajo el cursor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    /// Identificador de la ventana según el sistema.
    pub id: u32,
    /// Nombre de la aplicación propietaria.
    pub app_name: String,
    /// Título de la ventana.
    pub title: String,
    /// Posición y tamaño en el escritorio virtual.
    pub bounds: Rect,
}

impl WindowInfo {
    /// Etiqueta legible: el título, o el nombre de la aplicación si no lo tiene.
    ///
    /// El respaldo no debería hacer falta: [`enumerate`] descarta las ventanas
    /// sin título. Se queda porque `WindowInfo` es público y puede construirse
    /// desde fuera, y porque una cadena vacía en el resaltado del overlay no le
    /// diría nada al usuario.
    #[must_use]
    pub fn label(&self) -> &str {
        if self.title.trim().is_empty() { &self.app_name } else { &self.title }
    }

    /// Lee los datos de una ventana de `xcap`.
    fn from_xcap(window: &Window) -> Result<Self> {
        Ok(Self {
            id: window.id()?,
            app_name: window.app_name()?,
            title: window.title()?,
            bounds: Rect::new(window.x()?, window.y()?, window.width()?, window.height()?),
        })
    }
}

/// Ventanas candidatas a ser capturadas, de la más al frente a la más al fondo.
///
/// Es la primitiva interna: conserva el manejador de `xcap` para poder capturar
/// sin volver a consultar el sistema.
fn enumerate() -> Result<Vec<(Window, WindowInfo)>> {
    // `Window::all()` **ya entrega de delante hacia atrás**, que es el orden que
    // necesita `window_at`.
    //
    // Aquí había un `reverse()`, puesto porque la documentación de `xcap` dice
    // «sorted by z coordinate» y se leyó como «del fondo al frente». No ordena
    // nada: devuelve tal cual el orden de `EnumWindows`, y ese empieza por la
    // ventana de más al frente (así lo documenta Windows y así se midió aquí).
    //
    // Invertirlo hacía que `window_at` devolviera la ventana de más al **fondo**
    // de las que contienen el punto. Señalar un programa cogía otro: con el
    // navegador maximizado detrás, cualquier punto fuera de las ventanas
    // pequeñas lo elegía a él, y un punto sobre una ventana pequeña elegía la
    // que estuviera más al fondo de las que se solapaban ahí.
    //
    // Lo vigila `tests/orden_de_ventanas.rs`.
    let windows = Window::all()?;

    let mut visible = Vec::with_capacity(windows.len());
    for window in windows {
        // Una ventana minimizada tiene geometría obsoleta y su captura sale en
        // blanco; no es un candidato válido para el resaltado.
        if window.is_minimized().unwrap_or(false) {
            continue;
        }

        match WindowInfo::from_xcap(&window) {
            Ok(info) if is_tool_window(info.id) => {
                tracing::debug!(title = %info.title, "ventana de herramienta descartada");
            }
            Ok(info) if info.title.trim().is_empty() => {
                // Sin título no es una ventana que se pueda ofrecer, y una de
                // ellas **se lleva el programa por delante**.
                //
                // El escritorio se lista como «Windows Explorer» con el título
                // vacío, ocupando la pantalla entera y sin estar minimizado, así
                // que pasaba los dos filtros de arriba. Capturarlo no devuelve un
                // error: Windows Graphics Capture lanza una excepción del sistema,
                // Rust no puede atraparla y el proceso aborta con 0xc0000409. Sin
                // panic, sin registro, sin nada que mirar después: la aplicación
                // simplemente desaparece.
                //
                // Medido sobre las diez ventanas de un escritorio normal: la de
                // título vacío aborta, y las otras nueve se capturan sin queja.
                //
                // Ver docs/incidencias/0001-cierre-inesperado.md.
                tracing::debug!(app = %info.app_name, "ventana sin título descartada");
            }
            Ok(info) if !info.bounds.is_empty() => visible.push((window, info)),
            // Ventanas de 0 px: elementos ocultos que el sistema sigue listando.
            Ok(_) => {}
            // Una ventana puede cerrarse a mitad de la enumeración.
            Err(err) => tracing::debug!(?err, "ventana descartada durante la enumeración"),
        }
    }

    Ok(visible)
}

/// Enumera las ventanas visibles, de la más al frente a la más al fondo.
///
/// # Errors
///
/// Devuelve [`CaptureError::Backend`] si el sistema rechaza la enumeración.
pub fn list_windows() -> Result<Vec<WindowInfo>> {
    Ok(enumerate()?.into_iter().map(|(_, info)| info).collect())
}

/// Captura una ventana concreta por su identificador (HU-03).
///
/// # Errors
///
/// Devuelve [`CaptureError::WindowNotFound`] si la ventana se cerró entre la
/// enumeración y la captura.
pub fn capture_window(id: u32) -> Result<Screenshot> {
    let windows = enumerate()?;
    let (handle, info) = windows
        .iter()
        .find(|(_, info)| info.id == id)
        .ok_or(CaptureError::WindowNotFound { id })?;

    let image = handle.capture_image()?;
    tracing::debug!(
        window = %info.label(),
        width = image.width(),
        height = image.height(),
        "ventana capturada"
    );

    Ok(Screenshot::new(
        image,
        info.bounds,
        CaptureSource::Window { id: info.id, app: info.app_name.clone() },
    ))
}

/// Cuánto se le deja al sistema para terminar de desvanecer una ventana.
///
/// Es un número **medido, no supuesto**. Con la ventana al frente se pidió una
/// región y se miró el escritorio congelado: sin espera extra Snat salía; con 60
/// ms seguía saliendo, casi transparente del todo; con 250 ms el escritorio
/// salía limpio. La animación de Windows dura del orden de 200 ms, y 300 deja
/// margen sin que se note al usar la aplicación.
const ANIMATION_SETTLE: Duration = Duration::from_millis(300);

/// `true` si Windows tiene activadas las animaciones de ventana.
///
/// Se pregunta para no pagar [`ANIMATION_SETTLE`] cuando no hay nada que
/// esperar: con las animaciones desactivadas —algo habitual en equipos de
/// trabajo y en máquinas virtuales— la ventana desaparece de golpe y la captura
/// puede salir enseguida.
///
/// Si el sistema no contesta se asume que sí anima: esperar de más cuesta una
/// fracción de segundo, y esperar de menos mete a Snat en la captura del
/// usuario.
#[must_use]
pub fn system_animates_windows() -> bool {
    let mut info = ANIMATIONINFO {
        cbSize: u32::try_from(size_of::<ANIMATIONINFO>()).unwrap_or(8),
        iMinAnimate: 0,
    };

    // SAFETY: se pasa el tamaño real de la estructura, que es lo que la API usa
    // para saber qué versión de `ANIMATIONINFO` recibe.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETANIMATION,
            info.cbSize,
            Some(std::ptr::from_mut(&mut info).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };

    match ok {
        Ok(()) => info.iMinAnimate != 0,
        Err(err) => {
            tracing::debug!(?err, "no se pudo consultar si el sistema anima las ventanas");
            true
        }
    }
}

/// Espera a que una ventana haya desaparecido de la pantalla.
///
/// Devuelve `true` si se fue dentro del plazo, y `false` si se agotó.
///
/// # Por qué hace falta, y por qué no basta con dormir
///
/// Snat se esconde antes de capturar para no salir en sus propias capturas.
/// Pero `ShowWindow(SW_HIDE)` vuelve **antes** de que la imagen deje de estar en
/// pantalla: quita el estilo de visible y el compositor de Windows retira los
/// píxeles en la composición siguiente.
///
/// Lo que había era `sleep(120 ms)` con un comentario reconociendo que era una
/// suposición sobre lo que tarda un fotograma. En una máquina holgada sobra; en
/// una cargada, o con las animaciones de ventana activadas, puede no llegar, y
/// entonces Snat sale en su propia captura sin que nada avise.
///
/// Esto no supone: pregunta. Espera a que Windows diga que la ventana ya no está
/// visible, y luego a que el compositor termine la pasada en la que la retira.
/// `DwmFlush` bloquea exactamente hasta eso.
///
/// Y después espera a que termine la animación, que es lo que faltaba y hacía
/// que el defecto siguiera vivo; está contado abajo, en el cuerpo.
///
/// El plazo es un tope de seguridad, no el mecanismo: si Windows no contestara,
/// vale más capturar de más que quedarse colgado. **No cubre la espera de la
/// animación**, que va aparte y no depende de que la ventana tarde en irse.
#[must_use]
pub fn wait_until_gone(id: u32, timeout: Duration) -> bool {
    let hwnd = HWND(id as usize as *mut core::ffi::c_void);
    let deadline = Instant::now() + timeout;

    loop {
        // SAFETY: el identificador viene de la enumeración del sistema; si la
        // ventana ya no existe, devuelve falso, que es lo que se está esperando.
        if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
            break;
        }
        if Instant::now() >= deadline {
            tracing::warn!(id, "la ventana seguía visible al agotarse la espera");
            return false;
        }
        std::thread::sleep(Duration::from_millis(8));
    }

    // Ya no está en el estilo; ahora que el compositor pinte sin ella.
    //
    // Dos pasadas y no una: la primera termina la composición que estuviera en
    // curso —que todavía puede llevar la ventana—, y la segunda es la primera
    // que se compone ya sin ella.
    for _ in 0..2 {
        // SAFETY: no tiene precondiciones; devuelve error si DWM está apagado.
        let _ = unsafe { DwmFlush() };
    }

    // Y ahora lo que faltaba: **la animación**.
    //
    // Todo lo de arriba se quedaba corto y el defecto seguía ahí. Windows no
    // retira una ventana con el foco, la desvanece, y el estilo de visible se va
    // en el primer instante: `IsWindowVisible` dice que no está y los `DwmFlush`
    // pasan mientras el compositor sigue pintando una copia cada vez más
    // translúcida. La captura la pillaba a medias.
    //
    // Así lo describió quien lo encontró: «se puede ver con transparencia el
    // programa Snat». Solo pasa con el foco puesto —el caso de siempre, porque
    // el usuario acaba de pulsar el botón— y por eso parecía aleatorio.
    //
    // Se intentaron antes dos caminos que **no funcionaron**, y conviene que
    // conste para no repetirlos: `DWMWA_TRANSITIONS_FORCEDISABLED` no evita esta
    // animación, y `WDA_EXCLUDEFROMCAPTURE` tampoco la quita de la imagen. Las
    // dos llamadas devolvían éxito y la ventana seguía saliendo, porque lo que
    // se compone es una copia que ya no está atada a la ventana.
    if system_animates_windows() {
        std::thread::sleep(ANIMATION_SETTLE);

        // Un flush más, para capturar sobre una composición ya sin rastro.
        // SAFETY: igual que arriba.
        let _ = unsafe { DwmFlush() };
    }

    true
}

/// Ventana más al frente que contiene el punto indicado.
///
/// Como la lista viene de delante hacia atrás, la primera coincidencia es la que
/// el usuario ve bajo el cursor.
#[must_use]
pub fn window_at(windows: &[WindowInfo], x: i32, y: i32) -> Option<&WindowInfo> {
    windows.iter().find(|w| w.bounds.contains(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: u32, title: &str, bounds: Rect) -> WindowInfo {
        WindowInfo { id, app_name: "Firefox".to_owned(), title: title.to_owned(), bounds }
    }

    /// Dos ventanas solapadas: la 1 está encima de la 2.
    fn stacked() -> Vec<WindowInfo> {
        vec![
            window(1, "Encima", Rect::new(100, 100, 400, 300)),
            window(2, "Debajo", Rect::new(0, 0, 800, 600)),
        ]
    }

    #[test]
    fn label_uses_the_title_when_present() {
        assert_eq!(window(1, "Documento", Rect::new(0, 0, 10, 10)).label(), "Documento");
    }

    #[test]
    fn label_falls_back_to_the_app_name() {
        assert_eq!(window(1, "   ", Rect::new(0, 0, 10, 10)).label(), "Firefox");
    }

    #[test]
    fn window_at_returns_the_frontmost_window() {
        assert_eq!(window_at(&stacked(), 200, 200).map(|w| w.id), Some(1));
    }

    #[test]
    fn window_at_falls_through_to_the_window_below() {
        // (50, 50) queda fuera de la ventana 1 pero dentro de la 2.
        assert_eq!(window_at(&stacked(), 50, 50).map(|w| w.id), Some(2));
    }

    #[test]
    fn window_at_returns_none_outside_every_window() {
        assert!(window_at(&stacked(), 5_000, 5_000).is_none());
    }

    #[test]
    #[ignore = "necesita una sesión interactiva con ventanas abiertas"]
    fn enumeration_finds_at_least_one_window() {
        assert!(!list_windows().unwrap().is_empty());
    }

    #[test]
    fn preguntar_por_las_animaciones_del_sistema_siempre_contesta() {
        // No se comprueba el valor —depende de cómo tenga configurado Windows
        // quien ejecute esto— sino que la consulta no revienta ni se cuelga: de
        // ella depende que la captura espere o no, y en el peor caso tiene que
        // dar `true`, que es el lado seguro.
        let _: bool = system_animates_windows();
    }

    #[test]
    fn la_espera_de_la_animacion_cubre_lo_que_se_midio() {
        // El número salió de mirar el escritorio congelado: con 60 ms Snat
        // seguía saliendo y con 250 ya no. Si alguien lo baja por debajo de eso
        // el defecto vuelve, y vuelve de forma intermitente, que es la peor.
        assert!(
            ANIMATION_SETTLE >= Duration::from_millis(250),
            "por debajo de 250 ms la ventana volvía a salir en la captura"
        );
    }

    #[test]
    #[ignore = "necesita una sesión interactiva con ventanas abiertas"]
    fn the_frontmost_window_can_be_captured() {
        let windows = list_windows().unwrap();
        let front = windows.first().expect("debe haber al menos una ventana");

        let shot = capture_window(front.id).unwrap();
        assert!(shot.width() > 0 && shot.height() > 0);
    }

    #[test]
    #[ignore = "necesita una sesión interactiva con ventanas abiertas"]
    fn ninguna_ventana_ofrecida_tiene_el_titulo_vacio() {
        // El escritorio se cuela en la lista como «Windows Explorer» sin título,
        // y capturarlo aborta el proceso: no hay error que devolver, porque la
        // excepción viene del sistema y Rust no puede atraparla.
        //
        // Esta prueba es barata y falla limpiamente, que es justo lo que la de
        // abajo no puede hacer.
        for ventana in list_windows().unwrap() {
            assert!(
                !ventana.title.trim().is_empty(),
                "se ofrece una ventana sin título (app {:?}, id {}): capturarla mata el proceso",
                ventana.app_name,
                ventana.id
            );
        }
    }

    #[test]
    #[ignore = "necesita una sesión interactiva con ventanas abiertas"]
    fn ninguna_ventana_ofrecida_es_de_herramienta() {
        // Segundo disparador del mismo aborto, encontrado después del primero:
        // la burbuja «Can't update Brave» mataba el proceso al capturarla, y
        // tiene título, así que el filtro de arriba no la cogía.
        for ventana in list_windows().unwrap() {
            assert!(
                !is_tool_window(ventana.id),
                "se ofrece una ventana de herramienta ({:?}): capturarla mata el proceso",
                ventana.title
            );
        }
    }

    #[test]
    #[ignore = "necesita una sesión interactiva con ventanas abiertas"]
    fn todas_las_ventanas_ofrecidas_se_pueden_capturar() {
        // El contrato de verdad: si se ofrece, se puede capturar.
        //
        // **Si esta prueba se rompe no verás un fallo, verás un aborto**
        // —«Rust cannot catch foreign exceptions», 0xc0000409— que se lleva por
        // delante el resto del binario de pruebas. No es un defecto de la prueba:
        // es exactamente lo que le pasa al usuario, y por eso está escrita así.
        // El nombre de la última ventana impresa dice cuál fue.
        //
        // La de arriba cubre el caso conocido de forma barata; esta cubre el
        // contrato entero, incluidas las ventanas impresentables que aún no
        // conocemos.
        for ventana in list_windows().unwrap() {
            eprintln!("capturando {:?} (app {:?})", ventana.title, ventana.app_name);
            let captura = capture_window(ventana.id)
                .unwrap_or_else(|e| panic!("no se pudo capturar {:?}: {e}", ventana.title));
            assert!(captura.width() > 0 && captura.height() > 0);
        }
    }
}
