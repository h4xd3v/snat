//! Captura panorámica manual (HU-05).
//!
//! # Para qué existe si ya está HU-04
//!
//! HU-04 desplaza la ventana ella misma mandándole la rueda del ratón, y eso
//! **no funciona en todas partes**: los navegadores basados en Chromium componen
//! su contenido en una sola ventana y procesan la entrada por su propia vía, de
//! modo que ignoran el mensaje. Probado contra Brave: no se mueve.
//!
//! Aquí desplaza el usuario y Snat solo va tomando fotogramas y uniéndolos. Al
//! no depender de que la aplicación atienda nada, funciona en cualquier sitio
//! donde se pueda desplazar con el ratón o el teclado.
//!
//! # Cómo se usa
//!
//! Se abre una sesión, se pide un fotograma cada poco mientras el usuario
//! desplaza, y al terminar se cose. Los fotogramas que no aportan nada —porque
//! el usuario aún no ha movido nada— se descartan solos, así que se puede
//! preguntar con toda la frecuencia que se quiera sin ensuciar el resultado.
//!
//! El motor de unión es el mismo de HU-04, con sus mismos afinados; ver
//! [`crate::stitch`].

use image::RgbaImage;
use snat_core::Rect;

use crate::error::Result;
use crate::screenshot::Screenshot;
use crate::stitch::{Fingerprint, detect_scroll, detect_viewport};

/// Qué aportó el último fotograma pedido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Se guardó y aportó estas filas nuevas.
    Added(u32),
    /// El contenido no se movió; no se guardó nada.
    Unchanged,
    /// El contenido saltó demasiado y no se pudo enlazar con lo anterior.
    ///
    /// No se guarda: coser dos trozos que no encajan daría una imagen con un
    /// corte falso, peor que una imagen más corta.
    Jumped,
}

/// Una sesión de captura panorámica en curso.
pub struct Panorama {
    window_id: u32,
    /// Fotogramas ya recortados a la zona que se mueve.
    frames: Vec<RgbaImage>,
    /// El primero, todavía sin recortar, hasta saber qué zona se mueve.
    pending_first: Option<RgbaImage>,
    /// Zona de la ventana que se desplaza, en cuanto se puede deducir.
    viewport: Option<Rect>,
    /// Huella del último fotograma guardado.
    last: Option<Fingerprint>,
    /// Huella que no se debe volver a guardar, de un fotograma recién descartado.
    ///
    /// Sin esto, «quitar el último» no serviría de nada: la ventana sigue
    /// enseñando lo mismo, así que la siguiente toma —que llega medio segundo
    /// después— volvería a guardar exactamente el fotograma que el usuario
    /// acaba de tirar. Se olvida en cuanto la ventana enseña otra cosa, para
    /// que volver sobre esa misma parte más tarde sí cuente.
    blocked: Option<Fingerprint>,
}

impl Panorama {
    /// Abre una sesión y toma el primer fotograma.
    ///
    /// # Errors
    ///
    /// Devuelve [`CaptureError::WindowNotFound`] si la ventana no existe.
    pub fn start(window_id: u32) -> Result<Self> {
        let first = crate::window::capture_window(window_id)?.into_image();

        Ok(Self {
            window_id,
            frames: Vec::new(),
            pending_first: Some(first),
            viewport: None,
            last: None,
            blocked: None,
        })
    }

    /// Cuántos fotogramas se llevan guardados.
    #[must_use]
    pub fn frames(&self) -> usize {
        self.frames.len() + usize::from(self.pending_first.is_some())
    }

    /// Zona de la ventana que se ha detectado como desplazable.
    #[must_use]
    pub const fn viewport(&self) -> Option<Rect> {
        self.viewport
    }

    /// Toma un fotograma y decide si aporta algo.
    ///
    /// # Errors
    ///
    /// Devuelve [`CaptureError::WindowNotFound`] si la ventana se cerró.
    pub fn capture(&mut self) -> Result<Step> {
        let shot = crate::window::capture_window(self.window_id)?.into_image();

        // Mientras no se sepa qué zona se mueve, este fotograma solo sirve para
        // averiguarlo comparándolo con el primero.
        let Some(viewport) = self.viewport else {
            return self.discover(shot);
        };

        let cropped = crop(&shot, viewport);
        let print = Fingerprint::of(&cropped);

        let step = judge(&mut self.blocked, self.last.as_ref(), &print);
        if matches!(step, Step::Added(_)) {
            self.frames.push(cropped);
            self.last = Some(print);
        }

        Ok(step)
    }

    /// Descarta el último fotograma guardado.
    ///
    /// Sirve para deshacer un desplazamiento que se pasó de largo sin tener que
    /// empezar de cero. El primero no se puede descartar: es la referencia.
    ///
    /// Lo descartado queda vetado hasta que la ventana enseñe otra cosa; si no,
    /// la siguiente toma lo devolvería tal cual. Ver [`Self::blocked`].
    pub fn discard_last(&mut self) -> bool {
        if self.frames.len() <= 1 {
            return false;
        }

        self.blocked = self.frames.pop().as_ref().map(Fingerprint::of);
        self.last = self.frames.last().map(Fingerprint::of);
        true
    }

    /// Cierra la sesión y devuelve la imagen unida.
    ///
    /// # Errors
    ///
    /// Devuelve [`CaptureError::EmptyRegion`] si no llegó a haber fotogramas y
    /// [`CaptureError::Stitch`] si no se pueden unir.
    pub fn finish(self) -> Result<Screenshot> {
        // Sin desplazamiento nunca se supo qué zona se movía, así que lo honesto
        // es devolver la ventana tal cual en vez de inventarse un recorte.
        if let Some(first) = self.pending_first {
            let bounds = Rect::new(0, 0, first.width(), first.height());
            return Ok(Screenshot::new(first, bounds, crate::screenshot::CaptureSource::Scrolling));
        }

        tracing::info!(frames = self.frames.len(), "panorámica terminada");
        crate::stitch::stitch(&self.frames)
    }

    /// Segundo fotograma: es el que revela qué parte de la ventana se mueve.
    fn discover(&mut self, shot: RgbaImage) -> Result<Step> {
        let Some(first) = self.pending_first.as_ref() else {
            return Ok(Step::Unchanged);
        };

        let Some(viewport) = detect_viewport(first, &shot) else {
            return Ok(Step::Unchanged);
        };

        let base = crop(first, viewport);
        let next = crop(&shot, viewport);

        let base_print = Fingerprint::of(&base);
        let next_print = Fingerprint::of(&next);

        // La zona cambió, pero puede no ser un desplazamiento: un menú que se
        // abre también cambia píxeles. Sin solapamiento reconocible no se guarda.
        let Some(shift) = detect_scroll(&base_print, &next_print) else {
            return Ok(Step::Jumped);
        };
        if shift == 0 {
            return Ok(Step::Unchanged);
        }

        self.viewport = Some(viewport);
        self.pending_first = None;
        self.frames.push(base);
        self.frames.push(next);
        self.last = Some(next_print);

        tracing::debug!(?viewport, shift, "zona desplazable detectada en la panorámica");
        Ok(Step::Added(shift))
    }
}

/// Qué aporta un fotograma ya recortado, según lo anterior.
///
/// Va aparte de [`Panorama::capture`] para poder comprobar la regla sin una
/// ventana delante: es la que decide si «quitar el último» aguanta.
fn judge(
    blocked: &mut Option<Fingerprint>,
    last: Option<&Fingerprint>,
    print: &Fingerprint,
) -> Step {
    if blocked.as_ref() == Some(print) {
        return Step::Unchanged;
    }
    *blocked = None;

    match last.map(|last| detect_scroll(last, print)) {
        // Sin referencia no hay nada que enlazar; con desplazamiento cero, la
        // ventana no se ha movido.
        None | Some(Some(0)) => Step::Unchanged,
        Some(Some(shift)) => Step::Added(shift),
        Some(None) => Step::Jumped,
    }
}

/// Recorta un fotograma a la zona que se mueve.
fn crop(frame: &RgbaImage, viewport: Rect) -> RgbaImage {
    image::imageops::crop_imm(
        frame,
        viewport.x.unsigned_abs(),
        viewport.y.unsigned_abs(),
        viewport.width,
        viewport.height,
    )
    .to_image()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_that_adds_rows_reports_how_many() {
        assert_eq!(Step::Added(30), Step::Added(30));
        assert_ne!(Step::Added(30), Step::Unchanged);
    }

    /// Un trozo de página que empieza en `start`: cada fila lleva su propio tono
    /// y dos colores, para que cuente como informativa.
    fn page_from(start: u8) -> Fingerprint {
        const WIDTH: u32 = 40;
        const HEIGHT: u32 = 30;

        let image = RgbaImage::from_fn(WIDTH, HEIGHT, |x, y| {
            let tone = start.wrapping_add(y as u8);
            if x < WIDTH / 2 {
                image::Rgba([tone, 20, 200, 255])
            } else {
                image::Rgba([255, 255, 255, 255])
            }
        });

        Fingerprint::of(&image)
    }

    #[test]
    fn a_frame_that_continues_the_previous_one_is_added() {
        let mut blocked = None;
        assert_eq!(judge(&mut blocked, Some(&page_from(0)), &page_from(12)), Step::Added(12));
    }

    /// Es lo que hace que «quitar el último» aguante.
    ///
    /// Se descubrió con la aplicación delante: sin el veto, la cuenta bajaba de
    /// nueve a ocho y medio segundo después volvía a nueve, porque la siguiente
    /// toma encontraba la ventana enseñando justo lo que se acababa de tirar.
    #[test]
    fn a_discarded_frame_is_not_taken_again_while_nothing_moves() {
        let anterior = page_from(0);
        let descartado = page_from(12);

        let mut blocked = Some(descartado.clone());

        assert_eq!(judge(&mut blocked, Some(&anterior), &descartado), Step::Unchanged);
        assert_eq!(blocked, Some(descartado), "el veto sigue en pie mientras no se mueva");
    }

    #[test]
    fn the_veto_lifts_as_soon_as_the_window_shows_something_else() {
        // Si el veto durase para siempre, volver más tarde sobre esa misma parte
        // de la página no se podría capturar nunca.
        let anterior = page_from(0);
        let descartado = page_from(12);

        let mut blocked = Some(descartado.clone());
        let _ = judge(&mut blocked, Some(&anterior), &page_from(24));
        assert_eq!(blocked, None);

        assert_eq!(judge(&mut blocked, Some(&anterior), &descartado), Step::Added(12));
    }

    #[test]
    fn the_three_outcomes_are_distinguishable() {
        // La interfaz decide qué decirle al usuario según cuál sea, así que
        // confundir dos de ellos daría un mensaje equivocado.
        assert_ne!(Step::Unchanged, Step::Jumped);
        assert_ne!(Step::Added(0), Step::Unchanged);
    }

    // --- Pruebas que necesitan una ventana real ---

    #[test]
    #[ignore = "necesita una ventana en pantalla"]
    fn a_session_starts_with_one_frame() {
        let windows = crate::window::list_windows().unwrap();
        let front = windows.first().expect("debe haber alguna ventana");

        let sesion = Panorama::start(front.id).unwrap();

        assert_eq!(sesion.frames(), 1);
        assert!(sesion.viewport().is_none(), "aún no hay con qué comparar");
    }

    #[test]
    #[ignore = "necesita una ventana en pantalla"]
    fn a_session_without_scrolling_returns_the_window_as_it_is() {
        // Nadie desplazó nada: lo honesto es devolver lo visible, no un recorte
        // inventado.
        let windows = crate::window::list_windows().unwrap();
        let front = windows.first().expect("debe haber alguna ventana");

        let mut sesion = Panorama::start(front.id).unwrap();
        assert_eq!(sesion.capture().unwrap(), Step::Unchanged);

        let page = sesion.finish().unwrap();
        assert_eq!(page.height(), front.bounds.height);
    }

    /// Desplaza con **entrada real**, que es lo que hace el usuario.
    ///
    /// No sirve mandar `WM_MOUSEWHEEL` como en HU-04: precisamente lo que esta
    /// historia resuelve es que hay aplicaciones que ignoran ese mensaje. La
    /// entrada sintética del sistema sí la atienden todas, porque es
    /// indistinguible de mover la rueda de verdad.
    fn scroll_at(x: i32, y: i32, notches: i32) {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput,
        };
        use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;

        // SAFETY: mover el puntero y mandar una rueda no tienen precondiciones.
        unsafe {
            let _ = SetCursorPos(x, y);

            let entrada = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: 0,
                        dy: 0,
                        mouseData: (notches * 120) as u32,
                        dwFlags: MOUSEEVENTF_WHEEL,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            SendInput(&[entrada], size_of::<INPUT>() as i32);
        }
    }

    /// De entre varias candidatas, la que de verdad está encima.
    ///
    /// El orden que devuelve `list_windows` viene de xcap y no siempre coincide
    /// con la coordenada z real del sistema. Aquí importa acertar: la rueda la
    /// atiende la ventana que está bajo el puntero, así que capturar otra daría
    /// fotogramas que nunca cambian.
    fn frontmost(ids: &[u32]) -> Option<u32> {
        use windows::Win32::UI::WindowsAndMessaging::{GW_HWNDNEXT, GetTopWindow, GetWindow};

        // SAFETY: recorrer el orden z no tiene precondiciones; el recorrido se
        // corta en cuanto el sistema deja de dar sucesora.
        unsafe {
            let mut current = GetTopWindow(None).ok()?;
            for _ in 0..4096 {
                if ids.contains(&(current.0 as usize as u32)) {
                    return Some(current.0 as usize as u32);
                }
                current = GetWindow(current, GW_HWNDNEXT).ok()?;
            }
        }

        None
    }

    /// La prueba que justifica esta historia: recorrer una ventana a la que
    /// HU-04 no puede desplazar, porque ignora la rueda sintética.
    ///
    /// # Cómo se ejecuta
    ///
    /// Hace falta una ventana de Chromium **visible y delante** con una página
    /// que se pueda desplazar. La prueba manda ella misma la rueda, pero en
    /// escritorios donde el sistema no encamina la entrada sintética a la
    /// ventana bajo el puntero basta con desplazar la página por fuera —a mano,
    /// o desde el protocolo de depuración de Chromium— mientras corre: a la
    /// captura solo le importa que el contenido se mueva.
    ///
    /// Deja la panorámica en `%TEMP%\snat-panoramica-chromium.png` para poder
    /// mirarla; un `assert` sobre la altura no distingue una página bien cosida
    /// de una con un corte falso.
    ///
    /// # Qué ventana no sirve
    ///
    /// Coge la primera ventana de Brave que encuentra, y no todas valen. Una
    /// página de vídeo de YouTube da ocho saltos y ninguna costura: el
    /// reproductor se queda fijo mientras el resto se desplaza, y los
    /// comentarios se cargan a mitad de camino, así que entre un fotograma y el
    /// siguiente no hay el solape que la costura necesita.
    ///
    /// Si el fallo dice «se movió (N saltos) pero no aportó ningún fotograma
    /// nuevo», mira primero el título que imprime: lo más probable es que el
    /// objetivo no fuera una página desplazable corriente. La costura en sí la
    /// cubren las pruebas deterministas de [`crate::stitch`], que reconstruyen
    /// un documento troceado y comprueban que sale idéntico; lo que esta añade
    /// es el paso por una ventana real, y para eso necesita una página normal.
    #[test]
    #[ignore = "necesita un navegador Chromium con una página desplazable corriente"]
    fn a_chromium_window_can_be_captured_by_hand() {
        let windows = crate::window::list_windows().unwrap();
        let braves: Vec<u32> =
            windows.iter().filter(|w| w.app_name.contains("Brave")).map(|w| w.id).collect();

        let Some(target) = frontmost(&braves).and_then(|id| windows.iter().find(|w| w.id == id))
        else {
            eprintln!("sin ventana de Brave visible; se omite");
            return;
        };

        let centro = (
            target.bounds.x + target.bounds.width as i32 / 2,
            target.bounds.y + target.bounds.height as i32 / 2,
        );

        eprintln!("objetivo: {:?} {:?}", target.title, target.bounds);

        /// Cuántas veces se desplaza antes de decidir.
        const INTENTOS: usize = 8;

        let mut sesion = Panorama::start(target.id).unwrap();

        // Una ventana que cambia **sola** no sirve de objetivo.
        //
        // Un vídeo reproduciéndose renueva la imagen entera cada fotograma: no
        // hay solape que coser, así que salen ocho saltos y ningún aporte. Eso
        // es indistinguible, desde el recuento, de una costura rota, y por eso
        // la prueba acusaba a la costura de algo que no había hecho: cogió una
        // ventana de Brave con un vídeo de YouTube y falló con «se movió (8
        // saltos) pero no aportó ningún fotograma nuevo».
        //
        // Mirar si cambia sin tocarla los separa de verdad. No debilita la
        // comprobación: una página quieta sigue quieta, y si la costura se
        // rompiera con una página normal, la prueba seguiría fallando.
        std::thread::sleep(std::time::Duration::from_millis(350));
        if !matches!(sesion.capture().unwrap(), Step::Unchanged) {
            eprintln!(
                "la ventana {:?} cambia sola, sin desplazarla: no hay solape que coser; se omite",
                target.title
            );
            return;
        }

        let mut aportados = 0;
        let mut saltos = 0;
        let mut se_movio = false;

        for _ in 0..INTENTOS {
            scroll_at(centro.0, centro.1, -2);
            std::thread::sleep(std::time::Duration::from_millis(350));

            match sesion.capture().unwrap() {
                Step::Added(filas) => {
                    aportados += 1;
                    se_movio = true;
                    eprintln!("  +{filas} filas");
                }
                Step::Jumped => {
                    saltos += 1;
                    se_movio = true;
                }
                Step::Unchanged => {}
            }
        }

        // Si la ventana no se movió **ni una vez**, lo que falta es que el
        // desplazamiento sintético llegue a ella, no que la costura funcione. En
        // algunos escritorios `SendInput` no se encamina a la ventana bajo el
        // puntero; ahí la prueba no tiene nada que decir y callarse es más
        // honrado que dar un fallo que despista a quien lo lea.
        if !se_movio {
            eprintln!("el desplazamiento sintético no llegó a la ventana; se omite");
            return;
        }

        // Antes de acusar a la costura, se vuelve a mirar si la ventana cambia
        // sola.
        //
        // La comprobación de arriba es la foto de un instante, y un vídeo en
        // pausa momentánea —un corte para llenar el búfer— la pasa: entonces la
        // prueba entraba al bucle y fallaba igual. Medido: tres pasadas
        // seguidas se omitían bien y una fallaba, con la misma ventana.
        //
        // Se consulta **solo cuando el resultado sería un fallo**, así que no
        // tapa nada que estuviera pasando. Espera un segundo para que se agote
        // la inercia del desplazamiento suave; si no, el propio desplazamiento
        // haría creer que la ventana se mueve por su cuenta.
        if aportados == 0 {
            std::thread::sleep(std::time::Duration::from_millis(1000));
            if !matches!(sesion.capture().unwrap(), Step::Unchanged) {
                eprintln!(
                    "la ventana {:?} cambia sola: no hay solape que coser; se omite",
                    target.title
                );
                return;
            }
        }

        // El título y el recuento de saltos van en el mensaje porque son lo
        // primero que hace falta para leer este fallo: distinguen «la costura no
        // encontró solape» de «el objetivo no era una página desplazable
        // corriente». Ver la nota de arriba sobre qué ventana no sirve.
        assert!(
            aportados > 0,
            "la ventana {:?} se movió ({saltos} saltos) pero no aportó ningún fotograma nuevo",
            target.title
        );

        let page = sesion.finish().unwrap();
        let destino = std::env::temp_dir().join("snat-panoramica-chromium.png");
        page.image().save(&destino).unwrap();
        eprintln!("panorámica guardada en {}", destino.display());
        assert!(
            page.height() > target.bounds.height,
            "la página cosida ({}) no supera la ventana ({})",
            page.height(),
            target.bounds.height
        );
    }

    #[test]
    #[ignore = "necesita una ventana en pantalla"]
    fn the_first_frame_cannot_be_discarded() {
        let windows = crate::window::list_windows().unwrap();
        let front = windows.first().expect("debe haber alguna ventana");

        let mut sesion = Panorama::start(front.id).unwrap();
        assert!(!sesion.discard_last(), "sin referencia no hay panorámica");
    }
}
