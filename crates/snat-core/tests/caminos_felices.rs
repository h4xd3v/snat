#![allow(clippy::unwrap_used)]

//! Camino feliz de la configuración y los presets.
//!
//! # Qué comprueba
//!
//! Que un usuario puede tocar cada ajuste que la interfaz ofrece, guardarlo, y
//! volver a arrancar encontrándoselo. Ni más ni menos.
//!
//! Suena trivial y no lo es: la configuración es el único estado que sobrevive
//! al cierre, y un campo que no viaje bien —o que rompa la lectura del archivo
//! anterior— le borra los ajustes a alguien sin decir nada. Ya pasó al añadir la
//! marca de agua, y por eso hay aquí una prueba de que un archivo viejo se sigue
//! leyendo.

use snat_core::{Config, ImageFormat};

/// Guarda una configuración y la vuelve a leer, como haría un reinicio.
fn ida_y_vuelta(config: &Config) -> Config {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");

    config.save_to(&path).unwrap();
    Config::load_from(&path).unwrap()
}

#[test]
fn la_configuracion_por_defecto_es_valida() {
    // Si esto fallara, Snat no arrancaría en una máquina nueva.
    Config::with_defaults().validate().unwrap();
}

#[test]
fn una_configuracion_recien_creada_sobrevive_a_un_reinicio() {
    let original = Config::with_defaults();

    assert_eq!(ida_y_vuelta(&original), original);
}

#[test]
fn hu01_hu06_los_ajustes_de_captura_persisten() {
    let mut config = Config::with_defaults();
    config.capture.include_cursor = true;
    config.capture.delay_seconds = 5;
    config.capture.show_countdown = false;
    config.capture.play_shutter_sound = true;

    let vuelta = ida_y_vuelta(&config);

    assert!(vuelta.capture.include_cursor);
    assert_eq!(vuelta.capture.delay_seconds, 5);
    assert!(!vuelta.capture.show_countdown);
    assert!(vuelta.capture.play_shutter_sound);
}

#[test]
fn hu30_los_ajustes_de_salida_persisten() {
    let mut config = Config::with_defaults();
    config.output.format = ImageFormat::Jpeg;
    config.output.jpeg_quality = 75;
    config.output.copy_to_clipboard = false;
    config.output.auto_save = true;
    config.output.open_editor = true;
    config.output.filename_template = "captura-{yyyy}{MM}{dd}".to_owned();

    let vuelta = ida_y_vuelta(&config);

    assert_eq!(vuelta.output.format, ImageFormat::Jpeg);
    assert_eq!(vuelta.output.jpeg_quality, 75);
    assert!(!vuelta.output.copy_to_clipboard);
    assert!(vuelta.output.open_editor);
    assert_eq!(vuelta.output.filename_template, "captura-{yyyy}{MM}{dd}");
}

#[test]
fn hu30_la_plantilla_de_nombre_produce_un_archivo_valido() {
    use chrono::{Local, TimeZone as _};

    let config = Config::with_defaults();
    let momento = Local.with_ymd_and_hms(2026, 3, 7, 9, 4, 2).unwrap();

    let nombre = config.output.resolve_filename(momento, Some("Brave"));

    assert!(nombre.ends_with(".png"), "salió «{nombre}»");
    assert!(nombre.contains("2026"), "la fecha no se expandió: «{nombre}»");
    // Ningún carácter que Windows prohíba en un nombre de archivo.
    for prohibido in ['<', '>', ':', '"', '/', '\\', '|', '?', '*'] {
        assert!(!nombre.contains(prohibido), "«{nombre}» lleva un {prohibido}");
    }
}

#[test]
fn hu07_los_atajos_globales_persisten() {
    let mut config = Config::with_defaults();
    config.hotkeys.fullscreen = "Ctrl+Alt+1".to_owned();
    config.hotkeys.region = "Ctrl+Alt+2".to_owned();
    config.hotkeys.window = "Ctrl+Alt+3".to_owned();

    let vuelta = ida_y_vuelta(&config);

    assert_eq!(vuelta.hotkeys.fullscreen, "Ctrl+Alt+1");
    assert_eq!(vuelta.hotkeys.region, "Ctrl+Alt+2");
    assert_eq!(vuelta.hotkeys.window, "Ctrl+Alt+3");
}

#[test]
fn hu08_los_ajustes_de_grabacion_persisten_y_son_validos() {
    let mut config = Config::with_defaults();
    config.video.fps = 24;
    config.video.quality = snat_core::Quality::Small;
    config.video.microphone = true;
    config.video.system_audio = true;

    config.validate().unwrap();
    let vuelta = ida_y_vuelta(&config);

    assert_eq!(vuelta.video.fps, 24);
    assert_eq!(vuelta.video.quality, snat_core::Quality::Small);
    assert!(vuelta.video.microphone && vuelta.video.system_audio);
}

#[test]
fn hu09_la_camara_superpuesta_persiste() {
    let mut config = Config::with_defaults();
    config.video.camera = true;
    config.video.camera_index = 1;
    config.video.camera_overlay.scale = 25;

    config.validate().unwrap();
    let vuelta = ida_y_vuelta(&config);

    assert!(vuelta.video.camera);
    assert_eq!(vuelta.video.camera_index, 1);
    assert_eq!(vuelta.video.camera_overlay.scale, 25);
}

#[test]
fn hu32_la_marca_de_agua_persiste() {
    let mut config = Config::with_defaults();
    config.watermark.enabled = true;
    config.watermark.logo = Some("mi-empresa.png".to_owned());
    config.watermark.corner = snat_core::WatermarkCorner::TopLeft;
    config.watermark.opacity = 45;

    config.validate().unwrap();
    let vuelta = ida_y_vuelta(&config);

    assert!(vuelta.watermark.enabled);
    assert_eq!(vuelta.watermark.logo.as_deref(), Some("mi-empresa.png"));
    assert_eq!(vuelta.watermark.corner, snat_core::WatermarkCorner::TopLeft);
    assert_eq!(vuelta.watermark.opacity, 45);
}

#[test]
fn una_configuracion_con_todo_tocado_a_la_vez_sigue_siendo_valida() {
    // El caso del usuario que lleva meses usando Snat: nada por defecto.
    let mut config = Config::with_defaults();
    config.capture.include_cursor = true;
    config.capture.delay_seconds = 3;
    config.output.format = ImageFormat::Webp;
    config.output.open_editor = true;
    config.video.fps = 15;
    config.video.camera = true;
    config.watermark.enabled = true;
    config.watermark.logo = Some("logo.png".to_owned());
    config.start_minimized = true;
    config.run_at_startup = true;

    config.validate().unwrap();
    let vuelta = ida_y_vuelta(&config);

    assert_eq!(vuelta, config, "algo no sobrevivió al viaje");
    vuelta.validate().unwrap();
}

#[test]
fn un_archivo_de_una_version_anterior_se_sigue_leyendo() {
    // Actualizar Snat no puede borrarle los ajustes a nadie. Un archivo con solo
    // la versión —lo mínimo que puede haber— tiene que abrirse con el resto por
    // defecto en lugar de fallar.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    std::fs::write(&path, r#"{"schemaVersion": 1}"#).unwrap();

    let config = Config::load_from(&path).unwrap();

    config.validate().unwrap();
    assert_eq!(config.output.format, ImageFormat::Png);
}

#[test]
fn leer_una_configuracion_que_no_existe_da_la_de_por_defecto() {
    // El primer arranque de todos: no hay archivo y no puede ser un error.
    let dir = tempfile::tempdir().unwrap();

    let config = Config::load_from(&dir.path().join("no-existe.json")).unwrap();

    assert_eq!(config, Config::with_defaults());
}
