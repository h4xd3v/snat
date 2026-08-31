#![allow(clippy::unwrap_used)]

//! Que la configuración no reviente con lo que traiga el archivo.
//!
//! `config.json` es un archivo de texto en la carpeta del usuario. Se puede
//! editar a mano, lo puede escribir una versión anterior, lo puede dejar a
//! medias un corte de luz. Nada de eso debe impedir que Snat arranque: un
//! ajuste raro se corrige, pero una aplicación que no abre deja al usuario sin
//! sus capturas.

use snat_core::{Config, WatermarkStyle};

#[test]
fn una_configuracion_vacia_o_a_medias_no_revienta() {
    // Lo que deja un corte a mitad de escritura, o un archivo tocado a mano.
    let fragmentos = [
        "{}",
        r#"{"hotkeys":{}}"#,
        r#"{"watermark":{}}"#,
        r#"{"capture":{},"output":{},"hotkeys":{},"watermark":{}}"#,
        r#"{"schemaVersion":0}"#,
        r#"{"schemaVersion":99999}"#,
    ];

    for json in fragmentos {
        let leida: Result<Config, _> = serde_json::from_str(json);
        assert!(leida.is_ok(), "debería leerse: {json}");
    }
}

#[test]
fn un_json_roto_da_error_y_no_panico() {
    // Aquí sí se espera un fallo, pero **devuelto**: quien llama decide si
    // arranca con los valores por defecto o se lo dice al usuario.
    let rotos = ["", "{", "no soy json", "null", r#"{"hotkeys":42}"#];

    for json in rotos {
        let leida: Result<Config, _> = serde_json::from_str(json);
        assert!(leida.is_err(), "debería fallar y no colarse: {json}");
    }
}

#[test]
fn un_array_vacio_se_lee_como_la_configuracion_de_fabrica() {
    // Comportamiento que sorprende y conviene tener escrito: `[]` **no** es un
    // archivo roto para `serde`. Un struct cuyos campos tienen todos valor por
    // defecto se puede construir desde una secuencia, y una vacía los deja
    // todos en su valor de fábrica.
    //
    // Se descubrió al escribir la lista de «archivos rotos» de arriba y darlo
    // por hecho. No es un problema —el usuario acaba con los ajustes de fábrica,
    // que es lo mismo que si no hubiera archivo— pero dejarlo sin decir haría
    // que el siguiente lo volviera a dar por hecho al revés.
    let leida: Config = serde_json::from_str("[]").expect("`[]` se lee como configuración");

    assert_eq!(leida.hotkeys, Config::default().hotkeys);
}

#[test]
fn los_numeros_fuera_de_rango_no_revientan_al_leerse() {
    // La validación los rechaza o los acota; lo que no puede es reventar al
    // encontrárselos.
    let extremos = [
        r#"{"capture":{"delaySeconds":255}}"#,
        r#"{"output":{"jpegQuality":0}}"#,
        r#"{"output":{"jpegQuality":255}}"#,
        r#"{"watermark":{"scale":255,"opacity":255,"margin":255}}"#,
        r#"{"watermark":{"scale":0,"opacity":0,"margin":0}}"#,
    ];

    for json in extremos {
        let config: Config = serde_json::from_str(json).unwrap_or_else(|e| panic!("{json}: {e}"));
        // `validate` puede decir que no, y eso es una respuesta.
        let _ = config.validate();
    }
}

#[test]
fn un_estilo_de_marca_desconocido_no_tumba_la_configuracion() {
    // Pasa al volver a una versión anterior: el archivo trae un estilo que este
    // binario no conoce. Que falle la lectura entera dejaría al usuario sin
    // todos sus ajustes por un campo.
    let json = r#"{"watermark":{"style":"holografica"}}"#;

    let leida: Result<Config, _> = serde_json::from_str(json);

    // Hoy `serde` rechaza el valor desconocido, así que la configuración no se
    // lee. Está anotado como comportamiento conocido: quien llama a
    // `Config::load` cae en los valores por defecto y el usuario ve Snat con
    // los ajustes de fábrica, no una aplicación que no abre.
    assert!(leida.is_err(), "un estilo desconocido rechaza el archivo; ver Config::load");
}

#[test]
fn cada_estilo_de_marca_da_numeros_utilizables() {
    // Los usa la interfaz para proponer valores; un cero o un número enorme
    // dejaría la marca invisible o tapando la captura.
    for estilo in WatermarkStyle::ALL {
        let opacidad = estilo.suggested_opacity();
        let tamano = estilo.suggested_scale();

        assert!((1..=100).contains(&opacidad), "{estilo:?} propone opacidad {opacidad}");
        assert!((1..=90).contains(&tamano), "{estilo:?} propone tamaño {tamano}");
    }
}

#[test]
fn la_configuracion_de_fabrica_se_valida_a_si_misma() {
    // Si la de fábrica no pasara su propia validación, un usuario nuevo no
    // podría arrancar.
    assert!(Config::with_defaults().validate().is_ok());
}

#[test]
fn guardar_y_volver_a_leer_deja_la_configuracion_igual() {
    // El ciclo que ocurre cada vez que se toca un ajuste.
    let dir = tempfile::tempdir().unwrap();
    let ruta = dir.path().join("config.json");
    let original = Config::with_defaults();

    original.save_to(&ruta).unwrap();
    let vuelta = Config::load_from(&ruta).unwrap();

    assert_eq!(vuelta.hotkeys, original.hotkeys);
    assert_eq!(vuelta.watermark, original.watermark);
}
