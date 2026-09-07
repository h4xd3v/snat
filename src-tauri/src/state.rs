//! Estado compartido entre comandos, bandeja y atajos globales.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use snat_capture::{CursorImage, Panorama, Screenshot, WindowInfo};
use snat_core::Config;
use snat_library::Library;
use snat_record::{Narration, Recording};

/// Escritorio congelado mientras el overlay de selección está abierto.
///
/// Se captura **antes** de abrir el overlay para que este no salga en la imagen,
/// y el recorte final se saca de aquí en vez de volver a capturar.
pub struct PendingCapture {
    /// El escritorio virtual completo, ya capturado.
    pub desktop: Screenshot,
    /// Ventanas visibles cuando se congeló, de la más al frente a la más al fondo.
    pub windows: Vec<WindowInfo>,
    /// Puntero del ratón leído al congelar, si la configuración lo pide (HU-01).
    ///
    /// Se guarda aparte en lugar de componerlo ya sobre `desktop` a propósito:
    /// el overlay muestra ese escritorio de fondo, y un puntero congelado al
    /// lado del que el usuario está moviendo se ve como un error. Solo se
    /// compone sobre el recorte final.
    pub cursor: Option<CursorImage>,
    /// Si al terminar hay que abrir el editor con el resultado y traer Snat
    /// al frente, en vez de entregar según los ajustes (HU-33).
    ///
    /// Lo pone el atajo de región: quien pulsa Ctrl+Alt+5 quiere anotar lo
    /// que recorta, igual que quien pulsa Ctrl+Alt+1 quiere anotar lo que
    /// pegó. Se guarda aquí porque el overlay termina en otro comando, mucho
    /// después de que el atajo haya dejado de existir.
    pub open_editor: bool,
}

/// Estado vivo de la aplicación.
pub struct AppState {
    config: Mutex<Config>,
    pending: Mutex<Option<PendingCapture>>,
    /// Bandera de cancelación de la cuenta regresiva.
    ///
    /// Es atómica y no un `Mutex` porque la escribe el hilo de la interfaz (al
    /// pulsar Esc) mientras la lee el bucle de la cuenta atrás.
    countdown_cancelled: AtomicBool,
    /// Si la ventana principal estaba a la vista cuando se abrió el overlay.
    ///
    /// El overlay la esconde para no salir en la captura, y hace falta acordarse
    /// para devolverla al cerrarlo. Sin esto, tras recortar una región la
    /// ventana no volvía: Snat seguía vivo en la bandeja pero desaparecía de la
    /// vista, y desde fuera eso es indistinguible de que el programa se cierre.
    ///
    /// Atómica por el mismo motivo que la cancelación: la escribe el hilo que
    /// abre el overlay y la lee el que lo cierra.
    main_was_visible: AtomicBool,
    /// Sesión de captura panorámica en curso (HU-05), si la hay.
    ///
    /// Como la grabación, solo puede haber una: dos series de fotogramas a la
    /// vez producirían dos imágenes mezcladas sin que el usuario sepa cuál para.
    panorama: Mutex<Option<Panorama>>,
    /// Grabación de vídeo en curso (HU-08), si la hay.
    ///
    /// Solo puede haber una: dos sesiones de captura simultáneas se pelearían
    /// por la GPU y el usuario no sabría cuál está parando.
    recording: Mutex<Option<Recording>>,

    /// Narración en curso sobre un montaje (HU-14).
    ///
    /// Va aparte de la grabación de pantalla porque son cosas distintas: se
    /// puede estar narrando un montaje ya hecho sin estar grabando nada.
    narration: Mutex<Option<Narration>>,
    /// Índice de capturas (HU-25), o `None` si no se pudo abrir.
    ///
    /// Es opcional a propósito: una biblioteca ilegible no debe impedir
    /// capturar, que es para lo que se abre Snat. La galería avisa y el resto
    /// sigue funcionando.
    library: Mutex<Option<Library>>,
}

impl AppState {
    /// Carga la configuración del usuario.
    ///
    /// Un archivo corrupto no debe impedir que Snat arranque: se registra el
    /// fallo y se sigue con los valores por defecto, sin sobrescribir el
    /// original para que el usuario pueda recuperarlo.
    pub fn load() -> Self {
        let config = Config::load().unwrap_or_else(|err| {
            tracing::warn!(?err, "configuración ilegible, se usan los valores por defecto");
            Config::with_defaults()
        });

        Self::with_config(config)
    }

    /// Construye el estado a partir de una configuración ya cargada.
    fn with_config(config: Config) -> Self {
        Self {
            config: Mutex::new(config),
            pending: Mutex::new(None),
            countdown_cancelled: AtomicBool::new(false),
            main_was_visible: AtomicBool::new(false),
            panorama: Mutex::new(None),
            recording: Mutex::new(None),
            narration: Mutex::new(None),
            library: Mutex::new(None),
        }
    }

    /// Guarda la sesión panorámica recién abierta, si no había otra.
    pub fn set_panorama(&self, session: Panorama) -> bool {
        let mut slot = self.panorama.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.is_some() {
            return false;
        }
        *slot = Some(session);
        true
    }

    /// Retira la sesión panorámica para poder cerrarla.
    pub fn take_panorama(&self) -> Option<Panorama> {
        self.panorama.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    /// Opera sobre la sesión panorámica en curso, si la hay.
    pub fn with_panorama<T>(&self, operation: impl FnOnce(&mut Panorama) -> T) -> Option<T> {
        let mut slot = self.panorama.lock().unwrap_or_else(PoisonError::into_inner);
        slot.as_mut().map(operation)
    }

    /// Anota si la ventana principal estaba a la vista al abrir el overlay.
    pub fn remember_main_visible(&self, visible: bool) {
        self.main_was_visible.store(visible, Ordering::Release);
    }

    /// Devuelve —y olvida— si había que volver a mostrar la ventana principal.
    ///
    /// Se olvida al leerla para que un segundo cierre del overlay no la saque
    /// otra vez cuando el usuario ya la había escondido a mano.
    pub fn take_main_visible(&self) -> bool {
        self.main_was_visible.swap(false, Ordering::AcqRel)
    }

    /// Guarda la grabación recién arrancada.
    ///
    /// # Errors
    ///
    /// Devuelve [`snat_record::RecordError::AlreadyRecording`] si ya había una,
    /// en cuyo caso la nueva se descarta —y con ella se corta su FFmpeg.
    pub fn set_recording(&self, recording: Recording) -> snat_record::Result<()> {
        let mut slot = self.recording.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.is_some() {
            return Err(snat_record::RecordError::AlreadyRecording);
        }
        *slot = Some(recording);
        Ok(())
    }

    /// Retira la grabación en curso para poder cerrarla.
    pub fn take_recording(&self) -> Option<Recording> {
        self.recording.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    /// Opera sobre la grabación en curso, si la hay.
    pub fn with_recording<T>(&self, operation: impl FnOnce(&mut Recording) -> T) -> Option<T> {
        let mut slot = self.recording.lock().unwrap_or_else(PoisonError::into_inner);
        slot.as_mut().map(operation)
    }

    /// Guarda la narración recién arrancada.
    ///
    /// # Errors
    ///
    /// Devuelve [`snat_record::RecordError::AlreadyRecording`] si ya había una;
    /// la nueva se descarta y con ella se cierra su micrófono.
    pub fn set_narration(&self, narration: Narration) -> snat_record::Result<()> {
        let mut slot = self.narration.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.is_some() {
            return Err(snat_record::RecordError::AlreadyRecording);
        }
        *slot = Some(narration);
        Ok(())
    }

    /// Retira la narración en curso para cerrarla o descartarla.
    pub fn take_narration(&self) -> Option<Narration> {
        self.narration.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    /// `true` si hay una grabación en marcha o pausada.
    pub fn is_recording(&self) -> bool {
        self.recording.lock().unwrap_or_else(PoisonError::into_inner).is_some()
    }

    /// Adopta la biblioteca ya abierta.
    pub fn attach_library(&self, library: Library) {
        *self.library.lock().unwrap_or_else(PoisonError::into_inner) = Some(library);
    }

    /// Ejecuta una operación sobre la biblioteca, si está disponible.
    ///
    /// El acceso va por closure para que el candado no salga de aquí: la
    /// conexión de SQLite no es `Sync` y prestarla suelta invitaría a guardarla.
    pub fn with_library<T>(&self, operation: impl FnOnce(&Library) -> T) -> Option<T> {
        let guard = self.library.lock().unwrap_or_else(PoisonError::into_inner);
        guard.as_ref().map(operation)
    }

    /// `true` si la biblioteca está disponible.
    pub fn has_library(&self) -> bool {
        self.library.lock().unwrap_or_else(PoisonError::into_inner).is_some()
    }

    /// Copia del estado actual de la configuración.
    pub fn config(&self) -> Config {
        self.config.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Valida, persiste y adopta una nueva configuración.
    ///
    /// # Errors
    ///
    /// Devuelve el error del núcleo si la configuración no es válida o no se
    /// puede escribir. En ambos casos el estado en memoria queda intacto.
    pub fn replace_config(&self, config: Config) -> snat_core::Result<()> {
        config.save()?;
        *self.config.lock().unwrap_or_else(PoisonError::into_inner) = config;
        Ok(())
    }

    /// Guarda el escritorio congelado mientras dura el overlay.
    pub fn set_pending(&self, pending: PendingCapture) {
        *self.pending.lock().unwrap_or_else(PoisonError::into_inner) = Some(pending);
    }

    /// Retira el escritorio congelado y lo devuelve.
    ///
    /// Consumirlo es lo correcto: cada apertura del overlay congela su propio
    /// escritorio, y dejar el anterior daría un recorte de una imagen vieja.
    pub fn take_pending(&self) -> Option<PendingCapture> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    /// Prepara una cuenta regresiva nueva.
    pub fn begin_countdown(&self) {
        self.countdown_cancelled.store(false, Ordering::Release);
    }

    /// Marca la cuenta regresiva en curso como cancelada.
    pub fn cancel_countdown(&self) {
        self.countdown_cancelled.store(true, Ordering::Release);
    }

    /// `true` si la cuenta regresiva en curso se canceló.
    pub fn countdown_cancelled(&self) -> bool {
        self.countdown_cancelled.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_returns_an_independent_copy() {
        let state = AppState::with_config(Config::with_defaults());

        let mut copy = state.config();
        copy.start_minimized = true;

        assert!(!state.config().start_minimized);
    }

    #[test]
    fn state_survives_a_poisoned_lock() {
        let state = std::sync::Arc::new(AppState::with_config(Config::with_defaults()));

        let poisoner = std::sync::Arc::clone(&state);
        let _ = std::thread::spawn(move || {
            let _guard = poisoner.config.lock();
            panic!("envenena el mutex a propósito");
        })
        .join();

        assert_eq!(state.config().output.jpeg_quality, 90);
    }

    #[test]
    fn a_fresh_countdown_is_not_cancelled() {
        let state = AppState::with_config(Config::with_defaults());
        state.cancel_countdown();
        state.begin_countdown();

        assert!(!state.countdown_cancelled());
    }

    #[test]
    fn cancelling_marks_the_countdown() {
        let state = AppState::with_config(Config::with_defaults());
        state.begin_countdown();
        state.cancel_countdown();

        assert!(state.countdown_cancelled());
    }

    #[test]
    fn without_a_library_operations_are_skipped_instead_of_panicking() {
        let state = AppState::with_config(Config::with_defaults());

        assert!(!state.has_library());
        assert!(state.with_library(|library| library.count()).is_none());
    }

    #[test]
    fn an_attached_library_becomes_usable() {
        let state = AppState::with_config(Config::with_defaults());
        state.attach_library(Library::open_in_memory().unwrap());

        assert!(state.has_library());
        assert_eq!(state.with_library(|library| library.count().unwrap()), Some(0));
    }

    #[test]
    fn there_is_no_panorama_at_rest() {
        let state = AppState::with_config(Config::with_defaults());

        assert!(state.take_panorama().is_none());
        assert!(state.with_panorama(|_| ()).is_none());
    }

    #[test]
    fn there_is_no_recording_at_rest() {
        let state = AppState::with_config(Config::with_defaults());

        assert!(!state.is_recording());
        assert!(state.take_recording().is_none());
        assert!(state.with_recording(|_| ()).is_none());
    }

    #[test]
    fn there_is_no_pending_capture_at_rest() {
        let state = AppState::with_config(Config::with_defaults());
        assert!(state.take_pending().is_none());
    }

    #[test]
    fn taking_a_pending_capture_consumes_it() {
        use image::RgbaImage;
        use snat_capture::CaptureSource;
        use snat_core::Rect;

        let state = AppState::with_config(Config::with_defaults());
        let shot = Screenshot::new(
            RgbaImage::new(4, 4),
            Rect::new(0, 0, 4, 4),
            CaptureSource::VirtualDesktop,
        );
        state.set_pending(PendingCapture {
            desktop: shot,
            windows: Vec::new(),
            cursor: None,
            open_editor: false,
        });

        assert!(state.take_pending().is_some());
        assert!(state.take_pending().is_none(), "la segunda toma debe salir vacía");
    }
}
