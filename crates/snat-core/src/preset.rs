//! Presets: combinaciones guardadas de tipo de captura, destino y formato (HU-07).

use serde::{Deserialize, Serialize};

use crate::config::ImageFormat;
use crate::error::{CoreError, Result};

/// Qué se captura.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CaptureKind {
    /// Todos los monitores como una sola imagen del escritorio virtual.
    AllMonitors,
    /// Un único monitor; el primario si no se indica otro (HU-01).
    #[default]
    Monitor,
    /// Una región seleccionada con el ratón (HU-02).
    Region,
    /// La ventana bajo el cursor (HU-03).
    Window,
    /// Captura con desplazamiento y unión de fotogramas (HU-04).
    Scrolling,
}

impl CaptureKind {
    /// Nombre legible para menús y la bandeja del sistema.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::AllMonitors => "Todos los monitores",
            Self::Monitor => "Pantalla completa",
            Self::Region => "Región",
            Self::Window => "Ventana",
            Self::Scrolling => "Con desplazamiento",
        }
    }

    /// `true` si el tipo de captura necesita interacción del usuario antes de disparar.
    ///
    /// Determina si hay que mostrar un overlay: las capturas no interactivas se
    /// pueden lanzar directamente desde un atajo global.
    #[must_use]
    pub const fn needs_overlay(self) -> bool {
        matches!(self, Self::Region | Self::Window | Self::Scrolling)
    }
}

/// A dónde va la captura una vez tomada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Destination {
    /// Guardar en la carpeta de salida configurada.
    File,
    /// Copiar al portapapeles (HU-30).
    Clipboard,
    /// Abrir en el editor de anotaciones (Fase 2).
    Editor,
}

/// Combinación guardada de ajustes con su propio atajo de teclado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    /// Identificador estable, usado para referenciar el preset desde la interfaz.
    pub id: String,
    /// Nombre que ve el usuario.
    pub name: String,
    /// Tipo de captura.
    pub kind: CaptureKind,
    /// Destinos, en orden de aplicación. No puede estar vacío.
    pub destinations: Vec<Destination>,
    /// Formato de archivo cuando el preset guarda en disco.
    pub format: ImageFormat,
    /// Atajo global propio, si tiene uno.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotkey: Option<String>,
}

impl Preset {
    /// Crea un preset con un destino único y sin atajo.
    #[must_use]
    pub fn new(id: impl Into<String>, name: impl Into<String>, kind: CaptureKind) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            destinations: vec![Destination::File],
            format: ImageFormat::Png,
            hotkey: None,
        }
    }

    /// Asigna los destinos del preset.
    #[must_use]
    pub fn with_destinations(mut self, destinations: Vec<Destination>) -> Self {
        self.destinations = destinations;
        self
    }

    /// Asigna un atajo global propio.
    #[must_use]
    pub fn with_hotkey(mut self, hotkey: impl Into<String>) -> Self {
        self.hotkey = Some(hotkey.into());
        self
    }

    /// `true` si el preset escribe un archivo en disco.
    #[must_use]
    pub fn writes_to_disk(&self) -> bool {
        self.destinations.contains(&Destination::File)
    }

    /// Comprueba que el preset es coherente.
    ///
    /// # Errors
    ///
    /// Devuelve [`CoreError::InvalidValue`] si el identificador o el nombre están
    /// vacíos, o si no tiene ningún destino.
    pub fn validate(&self) -> Result<()> {
        if self.id.trim().is_empty() {
            return Err(CoreError::invalid("preset.id", "no puede estar vacío"));
        }
        if self.name.trim().is_empty() {
            return Err(CoreError::invalid("preset.name", "no puede estar vacío"));
        }
        if self.destinations.is_empty() {
            return Err(CoreError::invalid(
                "preset.destinations",
                format!("el preset «{}» no tiene ningún destino", self.name),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_capture_needs_an_overlay() {
        assert!(CaptureKind::Region.needs_overlay());
    }

    #[test]
    fn fullscreen_capture_needs_no_overlay() {
        assert!(!CaptureKind::Monitor.needs_overlay());
    }

    #[test]
    fn new_preset_saves_to_disk_by_default() {
        assert!(Preset::new("quick", "Rápida", CaptureKind::Monitor).writes_to_disk());
    }

    #[test]
    fn clipboard_only_preset_does_not_write_to_disk() {
        let preset = Preset::new("clip", "Al portapapeles", CaptureKind::Region)
            .with_destinations(vec![Destination::Clipboard]);
        assert!(!preset.writes_to_disk());
    }

    #[test]
    fn with_hotkey_attaches_the_shortcut() {
        let preset =
            Preset::new("clip", "Al portapapeles", CaptureKind::Region).with_hotkey("Ctrl+Alt+1");
        assert_eq!(preset.hotkey.as_deref(), Some("Ctrl+Alt+1"));
    }

    #[test]
    fn validate_rejects_a_preset_without_destinations() {
        let preset = Preset::new("x", "Vacío", CaptureKind::Monitor).with_destinations(Vec::new());

        let err = preset.validate().unwrap_err();
        assert!(matches!(err, CoreError::InvalidValue { field: "preset.destinations", .. }));
    }

    #[test]
    fn validate_rejects_a_blank_name() {
        let preset = Preset::new("x", "  ", CaptureKind::Monitor);

        let err = preset.validate().unwrap_err();
        assert!(matches!(err, CoreError::InvalidValue { field: "preset.name", .. }));
    }

    #[test]
    fn validate_accepts_a_well_formed_preset() {
        assert!(Preset::new("x", "Rápida", CaptureKind::Monitor).validate().is_ok());
    }

    #[test]
    fn a_preset_without_hotkey_omits_the_field_in_json() {
        let json =
            serde_json::to_string(&Preset::new("x", "Rápida", CaptureKind::Monitor)).unwrap();
        assert!(!json.contains("hotkey"), "JSON inesperado: {json}");
    }

    #[test]
    fn preset_json_roundtrips() {
        let original = Preset::new("x", "Rápida", CaptureKind::Window)
            .with_destinations(vec![Destination::Clipboard, Destination::Editor])
            .with_hotkey("Ctrl+Alt+2");

        let json = serde_json::to_string(&original).unwrap();
        assert_eq!(serde_json::from_str::<Preset>(&json).unwrap(), original);
    }
}
