//! Ajustes de la grabación de vídeo (HU-08).
//!
//! Viven aquí y no en `snat-record` porque son configuración persistente, y la
//! configuración es de este crate: `Config` los guarda junto al resto y
//! `snat-record` los recibe ya validados.

use std::path::PathBuf;

use crate::error::{CoreError, Result};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

/// Fotogramas por segundo máximos que se admiten.
///
/// Por encima de 60 la captura de escritorio deja de dar fotogramas nuevos y
/// solo se duplican, engordando el archivo sin ganar fluidez.
pub const MAX_FPS: u8 = 60;

/// Calidad de la codificación.
///
/// Se expone como tres opciones y no como un número porque el parámetro real de
/// x264 —el CRF— es una escala invertida y poco intuitiva: 18 es casi sin
/// pérdida y 28 es pequeño y borroso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    /// Prácticamente sin pérdida. Archivos grandes.
    High,
    /// El compromiso razonable para capturas de pantalla.
    #[default]
    Balanced,
    /// Archivos pequeños, con artefactos visibles en texto.
    Small,
}

impl Quality {
    /// Factor de tasa constante de x264 correspondiente.
    ///
    /// Es una escala invertida: menos es mejor calidad y más tamaño.
    #[must_use]
    pub const fn crf(self) -> u8 {
        match self {
            Self::High => 18,
            Self::Balanced => 23,
            Self::Small => 28,
        }
    }

    /// Factor de tasa constante de VP9 correspondiente (HU-29).
    ///
    /// No se puede reutilizar [`Self::crf`]: la escala de VP9 llega hasta 63 y
    /// no equivale a la de x264, así que un 23 aquí daría un archivo enorme y
    /// un 40 allí, papilla.
    ///
    /// Los valores están escogidos para **texto**, que es lo que hay en una
    /// captura de pantalla y lo primero que se rompe al comprimir.
    #[must_use]
    pub const fn vp9_crf(self) -> u8 {
        match self {
            Self::High => 24,
            Self::Balanced => 32,
            Self::Small => 40,
        }
    }

    /// Etiqueta legible para la interfaz.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::High => "Alta",
            Self::Balanced => "Equilibrada",
            Self::Small => "Ligera",
        }
    }
}

/// Límites del tamaño de la cámara, en porcentaje de la anchura del vídeo.
///
/// Por debajo no se distingue una cara; por encima la cámara deja de ser un
/// añadido y tapa lo que se está enseñando.
pub const SCALE_RANGE: (u8, u8) = (8, 50);

/// Esquina del vídeo donde se pone la cámara.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Corner {
    /// Arriba a la izquierda.
    TopLeft,
    /// Arriba a la derecha.
    TopRight,
    /// Abajo a la izquierda.
    BottomLeft,
    /// Abajo a la derecha. Es lo habitual en un vídeo explicativo: la esquina
    /// que menos tapa, porque el contenido suele empezar arriba a la izquierda.
    #[default]
    BottomRight,
}

/// Silueta del recuadro de la cámara.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Shape {
    /// Un rectángulo con la proporción de la cámara.
    #[default]
    Rectangle,
    /// Un círculo. La imagen se recorta al cuadrado central antes de escalarla,
    /// porque encajar un 16:9 en un círculo sin recortar lo dejaría aplastado.
    Circle,
}

/// Cómo se compone la cámara sobre la grabación.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Overlay {
    /// Esquina donde se ancla.
    pub corner: Corner,
    /// Anchura de la cámara, en porcentaje de la del vídeo.
    ///
    /// En porcentaje de la anchura y no en píxeles para que el ajuste valga
    /// igual en un monitor 4K que en uno de portátil. Y entero y no decimal
    /// porque es lo que enseña la interfaz, y un decimal en un archivo de
    /// configuración acaba con ruido detrás de la coma que nadie pidió.
    pub scale: u8,
    /// Separación desde los bordes, también en porcentaje de la anchura.
    pub margin: u8,
    /// Silueta del recuadro.
    pub shape: Shape,
}

impl Default for Overlay {
    fn default() -> Self {
        Self {
            corner: Corner::default(),
            // Un quinto de la anchura: se ve la cara sin comerse el contenido.
            scale: 20,
            margin: 2,
            shape: Shape::default(),
        }
    }
}

/// Ajustes con los que arranca una grabación.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct RecordingSettings {
    /// Fotogramas por segundo del archivo resultante, de 1 a [`MAX_FPS`].
    pub fps: u8,
    /// Calidad de la codificación.
    pub quality: Quality,
    /// Incluir el puntero del ratón en el vídeo.
    pub include_cursor: bool,
    /// Superponer la cámara web a la grabación (HU-09).
    pub camera: bool,
    /// Cuál de las cámaras, por su índice en la lista del sistema.
    pub camera_index: u32,
    /// Dónde va la cámara y qué tamaño tiene.
    pub camera_overlay: Overlay,
    /// Grabar el micrófono predeterminado (HU-10).
    pub microphone: bool,
    /// Grabar lo que suena por los altavoces (HU-10).
    ///
    /// Se captura en modo escucha, sin necesidad de un «Stereo Mix» ni de un
    /// cable virtual.
    pub system_audio: bool,
    /// Carpeta donde se escribe el archivo.
    pub directory: PathBuf,
    /// Plantilla del nombre, sin extensión. Admite los mismos marcadores que las
    /// capturas de imagen.
    pub filename_template: String,
}

impl Default for RecordingSettings {
    fn default() -> Self {
        Self {
            // 30 fps es fluido para mostrar una interfaz y no dispara el tamaño.
            fps: 30,
            quality: Quality::default(),
            include_cursor: true,
            // La cámara tampoco se enciende sola: encender una webcam sin que
            // se haya pedido es de las cosas que más asustan de un programa.
            camera: false,
            camera_index: 0,
            camera_overlay: Overlay::default(),
            // El sonido no se graba salvo que se pida: una grabación de pantalla
            // que capte sin avisar lo que se dice delante del portátil sería una
            // sorpresa desagradable.
            microphone: false,
            system_audio: false,
            directory: crate::paths::default_output_dir().unwrap_or_else(|_| PathBuf::from("Snat")),
            filename_template: "Snat_{yyyy}-{MM}-{dd}_{HH}-{mm}-{ss}".to_owned(),
        }
    }
}

impl RecordingSettings {
    /// Comprueba que los valores están dentro de rango.
    ///
    /// # Errors
    ///
    /// Devuelve [`CoreError::InvalidValue`] indicando el campo problemático.
    pub fn validate(&self) -> Result<()> {
        if self.fps == 0 || self.fps > MAX_FPS {
            return Err(CoreError::invalid(
                "video.fps",
                format!("{} fps; el rango admitido es de 1 a {MAX_FPS}", self.fps),
            ));
        }

        if self.filename_template.trim().is_empty() {
            return Err(CoreError::invalid("video.filenameTemplate", "no puede estar vacía"));
        }

        Ok(())
    }

    /// Ruta completa del archivo destino.
    ///
    /// Reutiliza la expansión de plantillas de las capturas de imagen para que
    /// un usuario que ya sabe nombrar sus PNG no tenga que aprender otra cosa.
    #[must_use]
    pub fn resolve_path(&self, now: DateTime<Local>) -> PathBuf {
        let output = crate::OutputConfig {
            directory: self.directory.clone(),
            filename_template: self.filename_template.clone(),
            // El formato solo se usa para la extensión, y aquí la ponemos aparte.
            ..crate::OutputConfig::default()
        };

        let stem = output.resolve_filename(now, Some("Vídeo"));
        let stem = stem.strip_suffix(".png").unwrap_or(&stem);
        self.directory.join(format!("{stem}.mp4"))
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone as _;

    use super::*;

    fn fixed_instant() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 8, 21, 14, 5, 9).unwrap()
    }

    #[test]
    fn better_quality_means_a_lower_crf() {
        // La escala de x264 está invertida y es fácil equivocarse al tocarla.
        assert!(Quality::High.crf() < Quality::Balanced.crf());
        assert!(Quality::Balanced.crf() < Quality::Small.crf());
    }

    #[test]
    fn the_default_quality_is_the_middle_one() {
        assert_eq!(Quality::default(), Quality::Balanced);
    }

    #[test]
    fn the_default_settings_are_valid() {
        assert!(RecordingSettings::default().validate().is_ok());
    }

    #[test]
    fn zero_frames_per_second_is_refused() {
        let settings = RecordingSettings { fps: 0, ..RecordingSettings::default() };
        assert!(settings.validate().is_err());
    }

    #[test]
    fn the_maximum_frame_rate_is_accepted() {
        let settings = RecordingSettings { fps: MAX_FPS, ..RecordingSettings::default() };
        assert!(settings.validate().is_ok());
    }

    #[test]
    fn going_over_the_maximum_frame_rate_is_refused() {
        let settings = RecordingSettings { fps: MAX_FPS + 1, ..RecordingSettings::default() };
        assert!(settings.validate().is_err());
    }

    #[test]
    fn a_blank_template_is_refused() {
        let settings = RecordingSettings {
            filename_template: "  ".to_owned(),
            ..RecordingSettings::default()
        };
        assert!(settings.validate().is_err());
    }

    #[test]
    fn the_resolved_file_is_an_mp4() {
        let settings = RecordingSettings {
            directory: PathBuf::from(r"C:\Vídeos"),
            ..RecordingSettings::default()
        };

        let path = settings.resolve_path(fixed_instant());

        assert_eq!(path.extension().and_then(|e| e.to_str()), Some("mp4"));
    }

    #[test]
    fn the_resolved_name_expands_the_template() {
        let settings = RecordingSettings {
            directory: PathBuf::from(r"C:\Vídeos"),
            filename_template: "grabacion_{HH}-{mm}".to_owned(),
            ..RecordingSettings::default()
        };

        assert_eq!(
            settings.resolve_path(fixed_instant()),
            PathBuf::from(r"C:\Vídeos\grabacion_14-05.mp4")
        );
    }

    #[test]
    fn the_resolved_file_lands_in_the_configured_folder() {
        let settings = RecordingSettings {
            directory: PathBuf::from(r"D:\Otra carpeta"),
            ..RecordingSettings::default()
        };

        assert!(settings.resolve_path(fixed_instant()).starts_with(r"D:\Otra carpeta"));
    }

    #[test]
    fn settings_round_trip_through_json() {
        let original = RecordingSettings { fps: 24, ..RecordingSettings::default() };
        let json = serde_json::to_string(&original).unwrap();

        assert_eq!(serde_json::from_str::<RecordingSettings>(&json).unwrap(), original);
    }

    #[test]
    fn json_uses_camel_case() {
        let json = serde_json::to_string(&RecordingSettings::default()).unwrap();
        assert!(json.contains("\"includeCursor\""), "JSON inesperado: {json}");
    }

    #[test]
    fn la_camara_no_se_enciende_sola() {
        // Encender una webcam sin que se haya pedido es de las cosas que más
        // asustan de un programa.
        assert!(!RecordingSettings::default().camera);
    }

    #[test]
    fn la_camara_va_abajo_a_la_derecha_por_omision() {
        // Es la esquina que menos tapa: el contenido suele empezar arriba a la
        // izquierda.
        assert_eq!(RecordingSettings::default().camera_overlay.corner, Corner::BottomRight);
    }

    #[test]
    fn el_tamano_de_fabrica_esta_dentro_del_rango() {
        let scale = RecordingSettings::default().camera_overlay.scale;

        assert!(scale >= SCALE_RANGE.0 && scale <= SCALE_RANGE.1, "salió {scale}");
    }

    #[test]
    fn los_ajustes_de_la_camara_sobreviven_al_json() {
        // Si no viajaran, el usuario colocaría la cámara y al reabrir Snat la
        // encontraría otra vez en su sitio de fábrica.
        let settings = RecordingSettings {
            camera: true,
            camera_overlay: Overlay {
                corner: Corner::TopLeft,
                scale: 30,
                margin: 5,
                shape: Shape::Circle,
            },
            ..Default::default()
        };

        let json = serde_json::to_string(&settings).expect("serializar");
        let vuelta: RecordingSettings = serde_json::from_str(&json).expect("deserializar");

        assert_eq!(vuelta, settings);
    }
}
