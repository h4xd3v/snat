//! Probar una ventana **en otro proceso** antes de capturarla (incidencia 0001).
//!
//! # El problema que resuelve
//!
//! `capture_image` puede lanzar una excepción del sistema, y una excepción del
//! sistema en Rust **no se puede atrapar**: no hay `Result` que devolver ni
//! `catch_unwind` que sirva —«Rust cannot catch foreign exceptions» es
//! literalmente lo que dice— y el proceso muere con `0xc0000409`. Sin pánico,
//! sin registro, sin nada que leer después: Snat desaparece y el usuario pierde
//! lo que estuviera haciendo.
//!
//! Se quitaron dos disparadores conocidos —las ventanas de herramienta y las de
//! título vacío— pero eso reduce la superficie, no la elimina. Cualquier ventana
//! que Windows Graphics Capture rechace de esa manera sigue pudiendo llevarse la
//! aplicación.
//!
//! # Cómo se rompe la clase, y no el caso
//!
//! Lo único que sobrevive a una excepción del sistema es **no estar en ese
//! proceso**. Snat se llama a sí mismo con `--probar-ventana <id>`; ese proceso
//! intenta la captura y sale con cero si lo consigue. Si revienta, revienta él:
//! aquí solo se ve un código de salida distinto, que es una respuesta.
//!
//! # Por qué probar y no capturar en el hijo
//!
//! Se podría hacer toda la captura fuera y traerse la imagen, pero la panorámica
//! es una sesión con estado —fotogramas que se acumulan, un desplazamiento que
//! se deduce— y sacarla del proceso obligaría a serializar todo eso en cada
//! paso. Probar una vez la ventana que el usuario acaba de elegir cuesta un
//! proceso y quita el disparador: si pasa la prueba, capturarla después es lo
//! mismo que se acaba de hacer.
//!
//! Lo que esto **no** promete: que una ventana que pasó la prueba no pueda
//! empezar a fallar después. Una que cambia de modo gráfico a mitad podría. No
//! se conoce ningún caso así, y la alternativa —sacar la sesión entera de
//! proceso— es mucho más código por un caso que nadie ha visto.

use std::process::{Command, Stdio};
use std::time::Duration;

/// Argumento con el que Snat se pide a sí mismo probar una ventana.
pub const FLAG: &str = "--probar-ventana";

/// Cuánto se le da al hijo antes de darlo por colgado.
///
/// Capturar una ventana son decenas de milisegundos; si en cinco segundos no ha
/// contestado, algo va mal y vale más seguir sin la panorámica que dejar al
/// usuario esperando delante de una interfaz parada.
const PLAZO: Duration = Duration::from_secs(5);

/// `true` si esa ventana se puede capturar sin llevarse el proceso por delante.
///
/// Devuelve `true` también cuando la comprobación no se puede hacer —no se
/// encuentra el ejecutable, el sistema no deja lanzar procesos—: el objetivo es
/// evitar un cierre conocido, no impedir que Snat funcione en un equipo donde
/// esta precaución no se pueda tomar. Queda dicho en el registro.
#[must_use]
pub fn ventana_capturable(id: u32) -> bool {
    let Ok(ejecutable) = std::env::current_exe() else {
        tracing::warn!("no se sabe cuál es el ejecutable; se prueba la ventana sin red");
        return true;
    };

    ventana_capturable_con(&ejecutable, id)
}

/// Igual que [`ventana_capturable`] pero diciendo qué ejecutable lanzar.
///
/// Existe por las pruebas, y no es un capricho: dentro de una prueba
/// `current_exe` es el **binario de pruebas**, no `snat.exe`. Una comprobación
/// que se lanzara a sí misma le pasaría `--probar-ventana` al arnés de `libtest`,
/// que lo rechazaría por argumento desconocido, y el resultado —«esta ventana no
/// se puede capturar»— no diría nada sobre la ventana.
///
/// Pasó: la primera versión de la prueba daba «6 de 6 rechazadas» y parecía un
/// hallazgo. No medía nada.
#[must_use]
pub fn ventana_capturable_con(ejecutable: &std::path::Path, id: u32) -> bool {
    let hijo = Command::new(ejecutable)
        .arg(FLAG)
        .arg(id.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();

    let mut hijo = match hijo {
        Ok(hijo) => hijo,
        Err(err) => {
            tracing::warn!(?err, "no se pudo lanzar la comprobación; se sigue sin ella");
            return true;
        }
    };

    // Espera activa y no `wait()` a secas: `wait()` no tiene plazo, y un hijo
    // colgado dejaría la interfaz esperando para siempre.
    let hasta = std::time::Instant::now() + PLAZO;
    loop {
        match hijo.try_wait() {
            Ok(Some(estado)) => {
                let bien = estado.success();
                if !bien {
                    tracing::warn!(
                        id,
                        codigo = ?estado.code(),
                        "la ventana revienta al capturarla; no se ofrece"
                    );
                }
                return bien;
            }
            Ok(None) if std::time::Instant::now() >= hasta => {
                tracing::warn!(id, "la comprobación de la ventana no contestó a tiempo");
                let _ = hijo.kill();
                return false;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(err) => {
                tracing::warn!(?err, "no se pudo esperar a la comprobación; se sigue sin ella");
                return true;
            }
        }
    }
}

/// Lo que hace el proceso hijo: intentar la captura y decir si pudo.
///
/// Devuelve el código de salida. **Si la ventana revienta, esta función no
/// vuelve**: el proceso muere aquí, que es exactamente para lo que existe.
#[must_use]
pub fn probar_y_salir(id: u32) -> i32 {
    match snat_capture::window::capture_window(id) {
        Ok(_) => 0,
        // Un error normal —la ventana se cerró entre medias— no es lo que se
        // está buscando, pero tampoco sirve para capturar: se responde que no.
        Err(_) => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dónde está `snat.exe` desde el binario de pruebas.
    ///
    /// El de pruebas vive en `target/<perfil>/deps/`, así que el ejecutable
    /// está un directorio más arriba.
    fn snat_compilado() -> Option<std::path::PathBuf> {
        let pruebas = std::env::current_exe().ok()?;
        let candidato = pruebas.parent()?.parent()?.join("snat.exe");
        candidato.is_file().then_some(candidato)
    }

    #[test]
    fn el_mecanismo_de_lanzar_y_esperar_funciona() {
        // Lo que comprueba es **el camino**: lanzar un proceso, esperarlo con
        // plazo y leer su código de salida. No dice nada sobre la ventana 0,
        // porque desde una prueba el hijo es el binario de `libtest` y no Snat
        // —ver `ventana_capturable_con`—; lo que se afirma es que un hijo que
        // sale con código distinto de cero se traduce en `false` sin colgarse.
        assert!(!ventana_capturable(0));
    }

    #[test]
    fn probar_una_ventana_inexistente_responde_que_no() {
        assert_eq!(probar_y_salir(0), 1);
    }

    #[test]
    #[ignore = "recorre las ventanas reales del escritorio; tarda un proceso por cada una"]
    fn ninguna_ventana_del_escritorio_se_lleva_este_proceso() {
        // **Esta es la prueba que demuestra el arreglo.**
        //
        // `todas_las_ventanas_ofrecidas_se_pueden_capturar`, en `snat-capture`,
        // hace lo mismo dentro del proceso: si alguna ventana revienta, la que
        // muere es ella y la tanda entera se corta con 0xc0000409.
        //
        // Esta pasa cada ventana por su propio proceso. Puede haber ventanas que
        // no se puedan capturar —se dirán aquí— pero **este proceso llega al
        // final**, que es justamente lo que antes no pasaba. Si esto termina,
        // la aplicación tampoco se caería.
        // El ejecutable de verdad, no el de pruebas: ver `ventana_capturable_con`.
        let Some(snat) = snat_compilado() else {
            eprintln!("no se encuentra snat.exe compilado; se omite");
            return;
        };

        let ventanas = snat_capture::list_windows().expect("el sistema debería listar ventanas");
        let mut rechazadas = Vec::new();

        for ventana in &ventanas {
            if !ventana_capturable_con(&snat, ventana.id) {
                rechazadas.push(ventana.label().to_owned());
            }
        }

        // Que haya rechazadas no es un fallo: es el sistema diciendo que esas no
        // se pueden capturar, y ahora se puede saber sin morir en el intento.
        println!(
            "{} ventanas probadas, {} rechazadas: {rechazadas:?}",
            ventanas.len(),
            rechazadas.len()
        );
    }
}
