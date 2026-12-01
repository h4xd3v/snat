//! Configuración persistente de Snat (`%APPDATA%\snat\config.json`).

use std::path::{Path, PathBuf};

use chrono::{DateTime, Datelike, Local, Timelike};
use serde::{Deserialize, Serialize};

use crate::error::{CoreError, Result};
use crate::paths;
use crate::preset::Preset;
use crate::upload::UploadConfig;
use crate::video::RecordingSettings;

/// Versión del esquema de configuración.
///
/// Se incrementa cuando un cambio no es retrocompatible, para poder migrar el
/// archivo del usuario en lugar de descartarlo.
pub const SCHEMA_VERSION: u32 = 1;

/// Formato de archivo de una captura de imagen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormat {
    /// PNG sin pérdida. Es el predeterminado: las capturas de UI tienen texto.
    #[default]
    Png,
    /// JPEG con pérdida, controlado por [`OutputConfig::jpeg_quality`].
    Jpeg,
    /// BMP sin comprimir.
    Bmp,
    /// WebP.
    Webp,
}

impl ImageFormat {
    /// Extensión de archivo, sin punto.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Bmp => "bmp",
            Self::Webp => "webp",
        }
    }

    /// Tipo MIME correspondiente.
    #[must_use]
    pub const fn mime_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Bmp => "image/bmp",
            Self::Webp => "image/webp",
        }
    }

    /// `true` si el formato descarta información al codificar.
    #[must_use]
    pub const fn is_lossy(self) -> bool {
        matches!(self, Self::Jpeg)
    }
}

/// Cómo se toma la captura.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct CaptureConfig {
    /// Incluir el puntero del ratón en la imagen.
    pub include_cursor: bool,
    /// Retraso en segundos antes de disparar la captura (HU-06), de 0 a 60.
    pub delay_seconds: u8,
    /// Mostrar la cuenta regresiva en pantalla cuando hay retraso.
    pub show_countdown: bool,
    /// Reproducir un sonido de obturador al capturar.
    pub play_shutter_sound: bool,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            include_cursor: false,
            delay_seconds: 0,
            show_countdown: true,
            play_shutter_sound: false,
        }
    }
}

/// En qué esquina se pone la marca de agua (HU-32).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum WatermarkCorner {
    /// Arriba a la izquierda.
    TopLeft,
    /// Arriba a la derecha.
    TopRight,
    /// Abajo a la izquierda.
    BottomLeft,
    /// Abajo a la derecha. Es la costumbre para una firma.
    #[default]
    BottomRight,
}

/// Cómo se estampa la marca de agua (HU-32).
///
/// # Por qué hacen falta estilos y no basta con la opacidad
///
/// El logo se ponía tal cual, con su color, en una esquina. Con un logo de
/// color vivo el resultado no parece una marca de agua sino una pegatina: la
/// firma de RIMAC, roja, salía sólida encima del contenido a la opacidad por
/// defecto. Bajar la opacidad ayuda pero no arregla lo que la delata, que es
/// el color saturado compitiendo con lo que hay debajo.
///
/// Cada estilo es una forma reconocible de marcar una imagen, de las que la
/// gente ya ha visto en documentos y fotos. La opacidad sigue siendo del
/// usuario: el estilo elige el punto de partida y cómo se mezcla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum WatermarkStyle {
    /// El logo tal cual, con sus colores, en una esquina.
    ///
    /// Es lo que había antes de que existieran los estilos, y sigue siendo lo
    /// que quiere quien pone un logo corporativo y espera verlo con su color.
    #[default]
    Logo,
    /// En una esquina, sin color y muy translúcida.
    ///
    /// Quitarle la saturación es lo que separa una marca de agua de una
    /// pegatina: en gris deja de competir con la imagen y se lee como lo que
    /// es, una firma sobre el contenido y no parte de él.
    Discreet,
    /// Repetida en diagonal por toda la imagen.
    ///
    /// La marca clásica de documento. Es la única que sirve de verdad contra la
    /// reutilización: recortar una esquina la quita, y esta no se puede
    /// recortar sin recortar el contenido.
    Tiled,
    /// Una sola, grande y centrada.
    ///
    /// Para dejar claro de quién es la imagen sin llenarla de repeticiones.
    /// Ocupa buena parte del ancho, así que va aún más translúcida.
    Centered,
}

impl WatermarkStyle {
    /// Todos los estilos, para que la interfaz no los liste a mano.
    ///
    /// Añadir uno aquí lo pone en el desplegable y en las pruebas que recorren
    /// la lista, sin tener que acordarse de tocar otros sitios.
    pub const ALL: &'static [Self] = &[Self::Logo, Self::Discreet, Self::Tiled, Self::Centered];

    /// Nombre para la interfaz.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Logo => "Logo en una esquina",
            Self::Discreet => "Discreta, sin color",
            Self::Tiled => "Repetida en diagonal",
            Self::Centered => "Grande y centrada",
        }
    }

    /// Qué hace, en una línea, para que se pueda elegir sin probar los cuatro.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::Logo => "El logo con sus colores, como una firma.",
            Self::Discreet => "En gris y translúcida: se ve sin tapar lo de debajo.",
            Self::Tiled => "Por toda la imagen; no se puede quitar recortando.",
            Self::Centered => "Una sola, grande, sobre el centro de la imagen.",
        }
    }

    /// Opacidad que le sienta bien a este estilo, en porcentaje.
    ///
    /// Es solo la propuesta que se usa al cambiar de estilo: manda lo que el
    /// usuario deje en el control. Una marca repetida por toda la imagen con la
    /// opacidad de una firma de esquina taparía la captura entera.
    #[must_use]
    pub const fn suggested_opacity(self) -> u8 {
        match self {
            Self::Logo => 70,
            Self::Discreet => 35,
            Self::Tiled => 12,
            Self::Centered => 18,
        }
    }

    /// Anchura del logo que le sienta bien, en porcentaje de la captura.
    #[must_use]
    pub const fn suggested_scale(self) -> u8 {
        match self {
            Self::Logo | Self::Discreet => 12,
            Self::Tiled => 14,
            Self::Centered => 45,
        }
    }

    /// `true` si el estilo pinta el logo sin color.
    #[must_use]
    pub const fn desaturates(self) -> bool {
        matches!(self, Self::Discreet | Self::Tiled | Self::Centered)
    }
}

/// Marca de agua con un logo del usuario (HU-32).
///
/// # Por qué el logo se guarda por nombre y no por ruta
///
/// Los logos viven en [`paths::logos_dir`], que es carpeta del programa. Guardar
/// aquí la ruta completa haría que la configuración dejara de valer si el perfil
/// cambia de sitio, y permitiría apuntar a un archivo de cualquier parte del
/// disco que mañana no esté. Con el nombre, la configuración solo puede señalar
/// a algo que Snat guardó.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct WatermarkConfig {
    /// Estampar la marca en cada captura.
    pub enabled: bool,
    /// Nombre del archivo del logo dentro de [`paths::logos_dir`].
    ///
    /// `None` cuando aún no se ha elegido ninguno. Con la marca activada y sin
    /// logo, no se estampa nada: activar no puede inventarse un logo.
    pub logo: Option<String>,
    /// Cómo se estampa: esquina, discreta, repetida o centrada.
    pub style: WatermarkStyle,
    /// Esquina donde se coloca. Los estilos que no van en una esquina la ignoran.
    pub corner: WatermarkCorner,
    /// Anchura del logo como porcentaje de la anchura de la captura, de 1 a 50.
    pub scale: u8,
    /// Separación al borde como porcentaje de la anchura, de 0 a 25.
    pub margin: u8,
    /// Opacidad, de 1 a 100. Una marca de agua se ve sin tapar lo de debajo.
    pub opacity: u8,
}

impl Default for WatermarkConfig {
    fn default() -> Self {
        Self {
            // Apagada: estampar el logo de alguien en sus capturas sin que lo
            // haya pedido sería tomar una decisión que no es del programa.
            enabled: false,
            logo: None,
            // Discreta y no `Logo`, aunque `Logo` sea lo que había antes.
            //
            // Quien activa «marca de agua» espera una marca de agua. Con el
            // logo a todo color y al 70 % el resultado se ve como una pegatina
            // encima de la captura, que fue exactamente lo que se reportó. El
            // estilo con color sigue estando a un clic para quien lo quiera.
            style: WatermarkStyle::Discreet,
            corner: WatermarkCorner::BottomRight,
            // 12 % del ancho: se reconoce sin competir con el contenido.
            scale: 12,
            margin: 2,
            opacity: WatermarkStyle::Discreet.suggested_opacity(),
        }
    }
}

/// Qué se hace con la captura una vez tomada (HU-30).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct OutputConfig {
    /// Carpeta donde se guardan las capturas.
    pub directory: PathBuf,
    /// Formato de archivo.
    pub format: ImageFormat,
    /// Calidad JPEG, de 1 a 100. Se ignora en formatos sin pérdida.
    pub jpeg_quality: u8,
    /// Plantilla del nombre de archivo, sin extensión. Ver [`OutputConfig::resolve_filename`].
    pub filename_template: String,
    /// Copiar la imagen al portapapeles automáticamente.
    pub copy_to_clipboard: bool,
    /// Guardar el archivo en disco automáticamente.
    pub auto_save: bool,
    /// Abrir el editor tras capturar en lugar de guardar en silencio.
    pub open_editor: bool,
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self {
            directory: paths::default_output_dir().unwrap_or_else(|_| PathBuf::from("Snat")),
            format: ImageFormat::Png,
            jpeg_quality: 90,
            filename_template: "Snat_{yyyy}-{MM}-{dd}_{HH}-{mm}-{ss}".to_owned(),
            copy_to_clipboard: true,
            auto_save: true,
            open_editor: false,
        }
    }
}

impl OutputConfig {
    /// Expande la plantilla de nombre y le añade la extensión del formato.
    ///
    /// Marcadores admitidos: `{yyyy}` `{MM}` `{dd}` `{HH}` `{mm}` `{ss}` y
    /// `{app}` (nombre de la aplicación capturada, `desconocido` si no se sabe).
    /// El instante se recibe como parámetro en lugar de leerse del reloj para
    /// que la función sea determinista y comprobable.
    ///
    /// Los caracteres prohibidos por Windows en nombres de archivo se sustituyen
    /// por `_`, de modo que el resultado siempre es un nombre válido.
    #[must_use]
    pub fn resolve_filename(&self, now: DateTime<Local>, app: Option<&str>) -> String {
        let expanded = self
            .filename_template
            .replace("{yyyy}", &format!("{:04}", now.year()))
            .replace("{MM}", &format!("{:02}", now.month()))
            .replace("{dd}", &format!("{:02}", now.day()))
            .replace("{HH}", &format!("{:02}", now.hour()))
            .replace("{mm}", &format!("{:02}", now.minute()))
            .replace("{ss}", &format!("{:02}", now.second()))
            .replace("{app}", app.unwrap_or("desconocido"));

        let sanitized = sanitize_filename(&expanded);
        format!("{sanitized}.{}", self.format.extension())
    }

    /// Ruta completa del archivo destino para una captura.
    ///
    /// Es la ruta **nominal**: determinista y sin mirar el disco, para poder
    /// probarla. Quien vaya a escribir usa [`OutputConfig::free_path`].
    #[must_use]
    pub fn resolve_path(&self, now: DateTime<Local>, app: Option<&str>) -> PathBuf {
        self.directory.join(self.resolve_filename(now, app))
    }

    /// Ruta destino para una captura que **no pise** a otra ya guardada.
    ///
    /// La nominal de [`OutputConfig::resolve_path`] y, si ya hay un archivo
    /// ahí, la siguiente libre con ` (2)`, ` (3)`… Ver [`paths::unique_path`].
    #[must_use]
    pub fn free_path(&self, now: DateTime<Local>, app: Option<&str>) -> PathBuf {
        paths::unique_path(&self.resolve_path(now, app))
    }
}

/// Sustituye por `_` los caracteres que Windows no admite en un nombre de archivo.
///
/// Si el resultado quedara vacío se devuelve `Snat`, porque un nombre vacío no
/// se puede crear en disco.
fn sanitize_filename(raw: &str) -> String {
    const FORBIDDEN: [char; 9] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

    let cleaned: String = raw
        .chars()
        .map(|c| if FORBIDDEN.contains(&c) || c.is_control() { '_' } else { c })
        .collect();

    // Windows también rechaza nombres terminados en punto o espacio.
    let trimmed = cleaned.trim_end_matches(['.', ' ']).trim_start();
    if trimmed.is_empty() { "Snat".to_owned() } else { trimmed.to_owned() }
}

/// Atajos de teclado globales, en la sintaxis de `global-hotkey`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct HotkeyConfig {
    /// Captura de pantalla completa.
    pub fullscreen: String,
    /// Captura de región (HU-02).
    pub region: String,
    /// Captura de ventana (HU-03).
    pub window: String,
    /// Abrir en el editor la imagen que haya en el portapapeles (HU-33).
    pub clipboard: String,
    /// Abrir en el editor la última captura de la biblioteca (HU-33).
    pub latest: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            // `Ctrl+Alt` con un número, que es la familia que pidió el usuario y
            // la que usan otras herramientas de captura.
            //
            // Se prefiere a `PrintScreen` a secas porque esa tecla se la
            // disputan el recorte de Windows, OneDrive y cualquier utilidad que
            // haya instalada: quien gana el registro depende del orden de
            // arranque, y perderla deja al usuario sin entender por qué su
            // atajo «a veces» no va. Una combinación con dos modificadores no
            // la reclama casi nadie.
            fullscreen: "Ctrl+Alt+6".to_owned(),
            region: "Ctrl+Alt+5".to_owned(),
            // La de ventana se queda como estaba: no entra en la lista pedida y
            // cambiarla dejaría sin atajo a quien ya lo tuviera en los dedos.
            window: "Ctrl+Shift+W".to_owned(),
            clipboard: "Ctrl+Alt+1".to_owned(),
            latest: "Ctrl+Alt+0".to_owned(),
        }
    }
}

/// Configuración completa de la aplicación.
///
/// El archivo en disco usa camelCase, igual que todo lo que cruza el puente IPC:
/// una sola convención evita traducciones entre Rust y TypeScript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Config {
    /// Versión del esquema con la que se escribió el archivo.
    pub schema_version: u32,
    /// Ajustes de captura.
    pub capture: CaptureConfig,
    /// Ajustes de salida.
    pub output: OutputConfig,
    /// Atajos globales.
    pub hotkeys: HotkeyConfig,
    /// Ajustes de la grabación de vídeo (HU-08).
    pub video: RecordingSettings,
    /// Presets del usuario (HU-07).
    pub presets: Vec<Preset>,
    /// Servicio al que subir para obtener un enlace (HU-28).
    ///
    /// Viene sin configurar: es la única función que saca las capturas del
    /// equipo, y el servicio lo elige el usuario. Ver [`UploadConfig`].
    pub upload: UploadConfig,
    /// Marca de agua que se estampa en cada captura (HU-32).
    pub watermark: WatermarkConfig,
    /// Arrancar Snat minimizado en la bandeja del sistema.
    pub start_minimized: bool,
    /// Iniciar Snat con Windows.
    pub run_at_startup: bool,
}

impl Config {
    /// Carga la configuración del usuario, o devuelve la predeterminada si el
    /// archivo aún no existe.
    ///
    /// Un archivo ausente no es un error: es el primer arranque.
    ///
    /// # Errors
    ///
    /// Devuelve [`CoreError::Io`] si el archivo existe pero no se puede leer, y
    /// [`CoreError::Parse`] si su contenido no es JSON válido.
    pub fn load() -> Result<Self> {
        let path = paths::config_file()?;
        Self::load_from(&path)
    }

    /// Igual que [`Config::load`] pero sobre una ruta concreta.
    ///
    /// # Errors
    ///
    /// Igual que [`Config::load`].
    pub fn load_from(path: &Path) -> Result<Self> {
        let raw = match std::fs::read_to_string(path) {
            Ok(raw) => raw,
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
                tracing::info!(path = %path.display(), "sin configuración previa, usando valores por defecto");
                return Ok(Self::with_defaults());
            }
            Err(source) => return Err(CoreError::io(path, source)),
        };

        // En Windows, el Bloc de notas y PowerShell escriben UTF-8 con marca de
        // orden de bytes, y `serde_json` la rechaza en la primera columna. Sin
        // quitarla, un usuario que abriera su configuración para cambiar una
        // línea perdería todos sus ajustes sin enterarse.
        let mut config: Self = serde_json::from_str(raw.trim_start_matches('\u{feff}'))
            .map_err(|source| CoreError::Parse { path: path.to_path_buf(), source })?;
        config.adopt_new_default_hotkeys();
        config.validate()?;
        Ok(config)
    }

    /// Trae los atajos de fábrica nuevos a quien nunca tocó los viejos (HU-33).
    ///
    /// # Por qué hace falta, y por qué no se pisa lo que el usuario eligió
    ///
    /// Cambiar un valor por defecto no alcanza a quien ya tiene configuración
    /// escrita: su archivo trae el atajo antiguo y `serde` lo respeta. El
    /// resultado sería que los atajos nuevos solo los ve quien instala Snat por
    /// primera vez, que no es lo que se pidió.
    ///
    /// La regla es sencilla y se puede defender: **solo se cambia lo que sigue
    /// valiendo exactamente lo que valía de fábrica antes**. Si alguien puso su
    /// propia combinación, ahí queda; si nunca la tocó, era el valor del
    /// programa y el programa lo actualiza.
    ///
    /// No se toca `window`: su valor de fábrica no ha cambiado.
    fn adopt_new_default_hotkeys(&mut self) {
        /// Atajo de pantalla completa antes de que la familia pasara a `Ctrl+Alt`.
        const ANTES_PANTALLA: &str = "PrintScreen";
        /// Atajo de región de entonces.
        const ANTES_REGION: &str = "Ctrl+Shift+S";

        let de_fabrica = HotkeyConfig::default();

        if self.hotkeys.fullscreen == ANTES_PANTALLA {
            self.hotkeys.fullscreen = de_fabrica.fullscreen;
            tracing::info!("el atajo de pantalla completa pasa al nuevo valor de fábrica");
        }
        if self.hotkeys.region == ANTES_REGION {
            self.hotkeys.region = de_fabrica.region;
            tracing::info!("el atajo de región pasa al nuevo valor de fábrica");
        }
    }

    /// Configuración inicial de un usuario nuevo.
    #[must_use]
    pub fn with_defaults() -> Self {
        Self { schema_version: SCHEMA_VERSION, ..Self::default() }
    }

    /// Guarda la configuración en la ruta estándar, creando el directorio si hace falta.
    ///
    /// # Errors
    ///
    /// Devuelve [`CoreError::Io`] si no se puede escribir, o
    /// [`CoreError::InvalidValue`] si la configuración no es válida.
    pub fn save(&self) -> Result<()> {
        let path = paths::config_file()?;
        self.save_to(&path)
    }

    /// Igual que [`Config::save`] pero sobre una ruta concreta.
    ///
    /// La escritura es atómica: primero se vuelca a un archivo temporal en el
    /// mismo directorio y luego se renombra, para que un corte de corriente no
    /// deje al usuario con un `config.json` truncado.
    ///
    /// # Errors
    ///
    /// Igual que [`Config::save`].
    pub fn save_to(&self, path: &Path) -> Result<()> {
        self.validate()?;

        if let Some(parent) = path.parent() {
            paths::ensure_dir(parent)?;
        }

        let json = serde_json::to_string_pretty(self)
            .map_err(|source| CoreError::Parse { path: path.to_path_buf(), source })?;

        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(|source| CoreError::io(&tmp, source))?;
        std::fs::rename(&tmp, path).map_err(|source| CoreError::io(path, source))?;
        Ok(())
    }

    /// Comprueba que los valores están dentro de rango.
    ///
    /// # Errors
    ///
    /// Devuelve [`CoreError::InvalidValue`] indicando el campo problemático.
    pub fn validate(&self) -> Result<()> {
        if self.capture.delay_seconds > 60 {
            return Err(CoreError::invalid(
                "capture.delaySeconds",
                format!("{} s; el máximo es 60", self.capture.delay_seconds),
            ));
        }
        if !(1..=100).contains(&self.output.jpeg_quality) {
            return Err(CoreError::invalid(
                "output.jpegQuality",
                format!("{}; debe estar entre 1 y 100", self.output.jpeg_quality),
            ));
        }
        if self.output.filename_template.trim().is_empty() {
            return Err(CoreError::invalid("output.filenameTemplate", "no puede estar vacía"));
        }
        self.video.validate()?;
        self.watermark.validate()?;
        for preset in &self.presets {
            preset.validate()?;
        }
        Ok(())
    }
}

impl WatermarkConfig {
    /// Comprueba que los valores tienen sentido.
    ///
    /// # Errors
    ///
    /// Devuelve [`CoreError::InvalidValue`] si alguna proporción se sale de su
    /// rango o si el nombre del logo intenta salirse de su carpeta.
    pub fn validate(&self) -> Result<()> {
        if !(1..=50).contains(&self.scale) {
            return Err(CoreError::invalid(
                "watermark.scale",
                format!("{} %; debe estar entre 1 y 50", self.scale),
            ));
        }
        if self.margin > 25 {
            return Err(CoreError::invalid(
                "watermark.margin",
                format!("{} %; el máximo es 25", self.margin),
            ));
        }
        if !(1..=100).contains(&self.opacity) {
            return Err(CoreError::invalid(
                "watermark.opacity",
                format!("{}; debe estar entre 1 y 100", self.opacity),
            ));
        }

        // El nombre es un nombre, no una ruta.
        //
        // La configuración llega del frontend y acaba concatenada a la carpeta
        // de logos. Sin esta comprobación, un `..\..\algo` o un `C:\otra\cosa`
        // sacarían la lectura de su carpeta: el clásico paso de directorio.
        if let Some(logo) = &self.logo {
            let limpio = !logo.trim().is_empty()
                && Path::new(logo).file_name().is_some_and(|name| name == logo.as_str());
            if !limpio {
                return Err(CoreError::invalid(
                    "watermark.logo",
                    format!("«{logo}» no es un nombre de archivo simple"),
                ));
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    fn fixed_instant() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 7, 29, 14, 5, 9).unwrap()
    }

    #[test]
    fn default_format_is_png() {
        assert_eq!(Config::with_defaults().output.format, ImageFormat::Png);
    }

    #[test]
    fn los_atajos_de_fabrica_son_los_pedidos() {
        // Los cuatro que se pidieron, tal cual. Están aquí escritos a mano a
        // propósito: es el único sitio del código donde el número concreto
        // significa algo, y si alguien cambia un defecto sin querer, esto lo
        // dice antes de que llegue a la máquina de nadie.
        let atajos = Config::with_defaults().hotkeys;

        assert_eq!(atajos.region, "Ctrl+Alt+5");
        assert_eq!(atajos.fullscreen, "Ctrl+Alt+6");
        assert_eq!(atajos.clipboard, "Ctrl+Alt+1");
        assert_eq!(atajos.latest, "Ctrl+Alt+0");
    }

    #[test]
    fn ningun_atajo_de_fabrica_se_repite() {
        // Dos acciones en la misma combinación dejan una muerta y en silencio.
        let atajos = Config::with_defaults().hotkeys;
        let todos =
            [&atajos.fullscreen, &atajos.region, &atajos.window, &atajos.clipboard, &atajos.latest];

        for (i, uno) in todos.iter().enumerate() {
            for otro in todos.iter().skip(i + 1) {
                assert_ne!(uno, otro, "«{uno}» está puesto en dos acciones");
            }
        }
    }

    #[test]
    fn quien_nunca_toco_los_atajos_recibe_los_nuevos() {
        // Cambiar el valor de fábrica no basta: el archivo del usuario trae el
        // antiguo y manda. Sin esto, los atajos nuevos solo los vería quien
        // instalara Snat por primera vez.
        let mut config = Config::with_defaults();
        config.hotkeys.fullscreen = "PrintScreen".to_owned();
        config.hotkeys.region = "Ctrl+Shift+S".to_owned();

        config.adopt_new_default_hotkeys();

        assert_eq!(config.hotkeys.fullscreen, "Ctrl+Alt+6");
        assert_eq!(config.hotkeys.region, "Ctrl+Alt+5");
    }

    #[test]
    fn el_atajo_que_el_usuario_eligio_no_se_toca() {
        // La otra mitad, y la que evita que esto sea un atropello: quien puso
        // su propia combinación se la queda.
        let mut config = Config::with_defaults();
        config.hotkeys.fullscreen = "F12".to_owned();
        config.hotkeys.region = "Alt+X".to_owned();

        config.adopt_new_default_hotkeys();

        assert_eq!(config.hotkeys.fullscreen, "F12");
        assert_eq!(config.hotkeys.region, "Alt+X");
    }

    #[test]
    fn adoptar_los_atajos_nuevos_dos_veces_no_cambia_nada() {
        // Se ejecuta en cada arranque; tiene que dar igual pasar por ella una
        // vez o veinte.
        let mut config = Config::with_defaults();
        config.hotkeys.fullscreen = "PrintScreen".to_owned();

        config.adopt_new_default_hotkeys();
        let tras_una = config.hotkeys.clone();
        config.adopt_new_default_hotkeys();

        assert_eq!(config.hotkeys, tras_una);
    }

    #[test]
    fn una_configuracion_sin_los_atajos_nuevos_se_sigue_leyendo() {
        // El archivo de quien ya tenía Snat no los trae. Sin `#[serde(default)]`
        // la configuración entera se rechazaría y el usuario arrancaría con
        // todo por defecto, perdiendo sus ajustes por añadir dos campos.
        let json = r#"{"hotkeys":{"fullscreen":"F1","region":"F2","window":"F3"}}"#;

        let config: Config = serde_json::from_str(json).expect("debería leerse");

        assert_eq!(config.hotkeys.fullscreen, "F1");
        assert_eq!(
            config.hotkeys.clipboard, "Ctrl+Alt+1",
            "el campo nuevo toma su valor de fábrica"
        );
    }

    #[test]
    fn png_is_not_lossy() {
        assert!(!ImageFormat::Png.is_lossy());
    }

    #[test]
    fn jpeg_extension_is_three_letters() {
        assert_eq!(ImageFormat::Jpeg.extension(), "jpg");
    }

    #[test]
    fn resolve_filename_expands_every_time_token() {
        let output = OutputConfig::default();
        let name = output.resolve_filename(fixed_instant(), None);
        assert_eq!(name, "Snat_2026-07-29_14-05-09.png");
    }

    #[test]
    fn resolve_filename_substitutes_app_name() {
        let output = OutputConfig {
            filename_template: "{app}_{HH}{mm}".to_owned(),
            ..OutputConfig::default()
        };
        assert_eq!(output.resolve_filename(fixed_instant(), Some("Firefox")), "Firefox_1405.png");
    }

    #[test]
    fn resolve_filename_falls_back_when_app_unknown() {
        let output =
            OutputConfig { filename_template: "{app}".to_owned(), ..OutputConfig::default() };
        assert_eq!(output.resolve_filename(fixed_instant(), None), "desconocido.png");
    }

    #[test]
    fn resolve_filename_strips_path_separators_from_app_name() {
        let output =
            OutputConfig { filename_template: "{app}".to_owned(), ..OutputConfig::default() };
        assert_eq!(output.resolve_filename(fixed_instant(), Some("a/b\\c")), "a_b_c.png");
    }

    #[test]
    fn resolve_filename_never_yields_an_empty_name() {
        let output =
            OutputConfig { filename_template: "...".to_owned(), ..OutputConfig::default() };
        assert_eq!(output.resolve_filename(fixed_instant(), None), "Snat.png");
    }

    #[test]
    fn resolve_path_joins_the_output_directory() {
        let output = OutputConfig {
            directory: PathBuf::from(r"C:\Capturas"),
            filename_template: "x".to_owned(),
            ..OutputConfig::default()
        };
        assert_eq!(output.resolve_path(fixed_instant(), None), PathBuf::from(r"C:\Capturas\x.png"));
    }

    #[test]
    fn load_from_missing_file_returns_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let config = Config::load_from(&tmp.path().join("no-existe.json")).unwrap();
        assert_eq!(config.schema_version, SCHEMA_VERSION);
    }

    #[test]
    fn load_from_invalid_json_reports_parse_error() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.json");
        std::fs::write(&path, "{ esto no es json").unwrap();

        let err = Config::load_from(&path).unwrap_err();
        assert!(matches!(err, CoreError::Parse { .. }));
    }

    #[test]
    fn a_file_with_a_byte_order_mark_still_loads() {
        // Es lo que deja el Bloc de notas de Windows al guardar en UTF-8.
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.json");

        let json = serde_json::to_string_pretty(&Config::with_defaults()).unwrap();
        std::fs::write(&path, format!("\u{feff}{json}")).unwrap();

        assert_eq!(Config::load_from(&path).unwrap(), Config::with_defaults());
    }

    #[test]
    fn a_file_with_a_byte_order_mark_keeps_its_values() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.json");

        let mut original = Config::with_defaults();
        original.capture.delay_seconds = 7;
        let json = serde_json::to_string_pretty(&original).unwrap();
        std::fs::write(&path, format!("\u{feff}{json}")).unwrap();

        assert_eq!(Config::load_from(&path).unwrap().capture.delay_seconds, 7);
    }

    #[test]
    fn save_then_load_roundtrips() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.json");

        let mut original = Config::with_defaults();
        original.capture.delay_seconds = 5;
        original.hotkeys.region = "Alt+A".to_owned();
        original.save_to(&path).unwrap();

        assert_eq!(Config::load_from(&path).unwrap(), original);
    }

    #[test]
    fn save_leaves_no_temporary_file_behind() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.json");
        Config::with_defaults().save_to(&path).unwrap();

        assert!(!path.with_extension("json.tmp").exists());
    }

    #[test]
    fn save_overwrites_an_existing_config() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.json");

        Config::with_defaults().save_to(&path).unwrap();
        let mut updated = Config::with_defaults();
        updated.start_minimized = true;
        updated.save_to(&path).unwrap();

        assert!(Config::load_from(&path).unwrap().start_minimized);
    }

    #[test]
    fn save_creates_the_parent_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("nueva").join("config.json");
        Config::with_defaults().save_to(&path).unwrap();

        assert!(path.is_file());
    }

    #[test]
    fn validate_rejects_a_delay_over_sixty_seconds() {
        let mut config = Config::with_defaults();
        config.capture.delay_seconds = 61;

        let err = config.validate().unwrap_err();
        assert!(matches!(err, CoreError::InvalidValue { field: "capture.delaySeconds", .. }));
    }

    #[test]
    fn validate_accepts_the_maximum_delay() {
        let mut config = Config::with_defaults();
        config.capture.delay_seconds = 60;
        assert!(config.validate().is_ok());
    }

    #[test]
    fn validate_rejects_zero_jpeg_quality() {
        let mut config = Config::with_defaults();
        config.output.jpeg_quality = 0;

        let err = config.validate().unwrap_err();
        assert!(matches!(err, CoreError::InvalidValue { field: "output.jpegQuality", .. }));
    }

    #[test]
    fn validate_rejects_a_blank_filename_template() {
        let mut config = Config::with_defaults();
        config.output.filename_template = "   ".to_owned();

        let err = config.validate().unwrap_err();
        assert!(matches!(err, CoreError::InvalidValue { field: "output.filenameTemplate", .. }));
    }

    #[test]
    fn partial_json_keeps_defaults_for_absent_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.json");
        std::fs::write(&path, r#"{"schemaVersion": 1, "startMinimized": true}"#).unwrap();

        let config = Config::load_from(&path).unwrap();
        assert_eq!(config.output.jpeg_quality, OutputConfig::default().jpeg_quality);
    }

    #[test]
    fn validate_rejects_a_malformed_preset() {
        use crate::preset::{CaptureKind, Preset};

        let mut config = Config::with_defaults();
        config.presets =
            vec![Preset::new("x", "Roto", CaptureKind::Monitor).with_destinations(Vec::new())];

        let err = config.validate().unwrap_err();
        assert!(matches!(err, CoreError::InvalidValue { field: "preset.destinations", .. }));
    }

    #[test]
    fn the_default_video_settings_are_valid() {
        assert!(Config::with_defaults().validate().is_ok());
    }

    #[test]
    fn validate_rejects_an_impossible_frame_rate() {
        let mut config = Config::with_defaults();
        config.video.fps = 0;

        let err = config.validate().unwrap_err();
        assert!(matches!(err, CoreError::InvalidValue { field: "video.fps", .. }));
    }

    #[test]
    fn json_uses_camel_case_field_names() {
        let json = serde_json::to_string(&Config::with_defaults()).unwrap();
        assert!(json.contains("\"schemaVersion\""), "JSON inesperado: {json}");
    }

    #[test]
    fn unknown_json_fields_are_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.json");
        std::fs::write(&path, r#"{"campo_inventado": 1}"#).unwrap();

        assert!(matches!(Config::load_from(&path), Err(CoreError::Parse { .. })));
    }

    // --- Marca de agua (HU-32) ---

    #[test]
    fn la_marca_de_agua_viene_apagada_y_sin_logo() {
        // Estampar el logo de alguien en sus capturas sin que lo haya pedido
        // sería tomar una decisión que no es del programa.
        let marca = WatermarkConfig::default();

        assert!(!marca.enabled);
        assert_eq!(marca.logo, None);
    }

    #[test]
    fn la_marca_por_defecto_es_valida() {
        assert!(WatermarkConfig::default().validate().is_ok());
    }

    #[test]
    fn una_marca_que_ocupa_media_captura_se_rechaza() {
        let marca = WatermarkConfig { scale: 51, ..WatermarkConfig::default() };

        let err = marca.validate().unwrap_err();
        assert!(matches!(err, CoreError::InvalidValue { field: "watermark.scale", .. }));
    }

    #[test]
    fn una_marca_invisible_se_rechaza() {
        let marca = WatermarkConfig { scale: 0, ..WatermarkConfig::default() };

        assert!(marca.validate().is_err(), "un logo de ancho cero no se ve");
    }

    #[test]
    fn una_opacidad_de_cero_se_rechaza() {
        // Cero es indistinguible de apagarla, y deja al usuario pensando que la
        // marca no funciona en vez de que la puso invisible.
        let marca = WatermarkConfig { opacity: 0, ..WatermarkConfig::default() };

        let err = marca.validate().unwrap_err();
        assert!(matches!(err, CoreError::InvalidValue { field: "watermark.opacity", .. }));
    }

    #[test]
    fn un_margen_desmesurado_se_rechaza() {
        let marca = WatermarkConfig { margin: 26, ..WatermarkConfig::default() };

        assert!(marca.validate().is_err());
    }

    #[test]
    fn el_logo_tiene_que_ser_un_nombre_y_no_una_ruta() {
        // El nombre llega del frontend y acaba concatenado a la carpeta de
        // logos. Sin esta comprobación se leería cualquier archivo del disco.
        for intento in [r"..\..\config.json", r"C:\Windows\notepad.exe", "sub/logo.png", "  "] {
            let marca =
                WatermarkConfig { logo: Some(intento.to_owned()), ..WatermarkConfig::default() };

            assert!(marca.validate().is_err(), "debería rechazar «{intento}»");
        }
    }

    #[test]
    fn un_nombre_de_logo_normal_se_acepta() {
        let marca = WatermarkConfig {
            logo: Some("mi-empresa.png".to_owned()),
            ..WatermarkConfig::default()
        };

        assert!(marca.validate().is_ok());
    }

    #[test]
    fn la_marca_de_agua_viaja_en_la_configuracion() {
        let mut config = Config::with_defaults();
        config.watermark.enabled = true;
        config.watermark.logo = Some("logo-a.png".to_owned());

        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("\"watermark\""), "JSON inesperado: {json}");

        let vuelta: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(vuelta.watermark, config.watermark);
    }

    #[test]
    fn una_configuracion_vieja_sin_marca_de_agua_se_sigue_leyendo() {
        // La que ya tiene el usuario no lleva este campo. Si eso la rompiera,
        // actualizar Snat le borraría los ajustes.
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.json");
        std::fs::write(&path, r#"{"schemaVersion": 1}"#).unwrap();

        let config = Config::load_from(&path).unwrap();
        assert_eq!(config.watermark, WatermarkConfig::default());
    }
}
