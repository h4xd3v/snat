//! Estado y cronómetro de una grabación (HU-08).
//!
//! El tiempo se lleva aquí y no leyendo el reloj por dentro: cada operación
//! recibe el instante como parámetro, con lo que la contabilidad de pausas
//! —que es la parte con enjundia— se puede probar sin esperar segundos reales.

use std::time::{Duration, Instant};

use serde::Serialize;

/// En qué punto está una grabación.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// No hay grabación en marcha.
    Idle,
    /// Grabando: los fotogramas se están escribiendo.
    Recording,
    /// En pausa: se sigue capturando pero no se escribe nada.
    Paused,
}

/// Cronómetro que descuenta el tiempo en pausa.
///
/// El vídeo no contiene los tramos pausados —pausar deja de escribir
/// fotogramas—, así que el contador que ve el usuario tiene que descontarlos
/// también. Si no, un vídeo de treinta segundos diría «02:15» al terminar.
#[derive(Debug, Clone, Copy, Default)]
pub struct Clock {
    /// Tiempo acumulado en tramos ya cerrados.
    accumulated: Duration,
    /// Instante en que arrancó el tramo actual, si está corriendo.
    running_since: Option<Instant>,
}

impl Clock {
    /// Cronómetro parado a cero.
    #[must_use]
    pub const fn new() -> Self {
        Self { accumulated: Duration::ZERO, running_since: None }
    }

    /// Arranca o reanuda la cuenta. Sobre un reloj ya en marcha no hace nada.
    pub const fn resume(&mut self, now: Instant) {
        if self.running_since.is_none() {
            self.running_since = Some(now);
        }
    }

    /// Detiene la cuenta y guarda lo corrido. Sobre uno ya parado no hace nada.
    pub fn pause(&mut self, now: Instant) {
        if let Some(since) = self.running_since.take() {
            self.accumulated += now.saturating_duration_since(since);
        }
    }

    /// Tiempo grabado hasta el instante indicado, sin contar las pausas.
    #[must_use]
    pub fn elapsed(&self, now: Instant) -> Duration {
        match self.running_since {
            Some(since) => self.accumulated + now.saturating_duration_since(since),
            None => self.accumulated,
        }
    }

    /// `true` si el reloj está corriendo.
    #[must_use]
    pub const fn is_running(&self) -> bool {
        self.running_since.is_some()
    }
}

/// Cuántos fotogramas corresponden a una duración a la cadencia dada.
///
/// Es lo que decide cuándo el escritor debe soltar el siguiente fotograma: se
/// cuenta contra el tiempo transcurrido en vez de dormir un intervalo fijo,
/// porque dormir acumula el retraso de cada vuelta y el vídeo acabaría corriendo
/// más lento que la realidad.
#[must_use]
pub fn frames_due(elapsed: Duration, fps: u8) -> u64 {
    if fps == 0 {
        return 0;
    }
    (elapsed.as_secs_f64() * f64::from(fps)) as u64
}

/// Duración en `mm:ss`, o `h:mm:ss` cuando pasa de la hora.
///
/// Es el contador que se ve mientras se graba.
#[must_use]
pub fn format_duration(elapsed: Duration) -> String {
    let total = elapsed.as_secs();
    let (hours, minutes, seconds) = (total / 3600, (total % 3600) / 60, total % 60);

    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Instante base fijo del que colgar los demás.
    fn origin() -> Instant {
        Instant::now()
    }

    fn after(base: Instant, seconds: u64) -> Instant {
        base + Duration::from_secs(seconds)
    }

    #[test]
    fn a_new_clock_reads_zero() {
        let start = origin();
        assert_eq!(Clock::new().elapsed(start), Duration::ZERO);
    }

    #[test]
    fn a_new_clock_is_not_running() {
        assert!(!Clock::new().is_running());
    }

    #[test]
    fn a_running_clock_counts_forward() {
        let start = origin();
        let mut clock = Clock::new();
        clock.resume(start);

        assert_eq!(clock.elapsed(after(start, 5)), Duration::from_secs(5));
    }

    #[test]
    fn a_paused_clock_stops_counting() {
        let start = origin();
        let mut clock = Clock::new();
        clock.resume(start);
        clock.pause(after(start, 5));

        // Pasan otros diez segundos, pero en pausa no cuentan.
        assert_eq!(clock.elapsed(after(start, 15)), Duration::from_secs(5));
    }

    #[test]
    fn resuming_continues_from_where_it_stopped() {
        let start = origin();
        let mut clock = Clock::new();
        clock.resume(start);
        clock.pause(after(start, 5));
        clock.resume(after(start, 15));

        // 5 grabados + 3 desde la reanudación; los 10 de pausa no están.
        assert_eq!(clock.elapsed(after(start, 18)), Duration::from_secs(8));
    }

    #[test]
    fn several_pauses_all_get_discounted() {
        let start = origin();
        let mut clock = Clock::new();

        clock.resume(start);
        clock.pause(after(start, 2));
        clock.resume(after(start, 10));
        clock.pause(after(start, 13));
        clock.resume(after(start, 30));

        // 2 + 3 + 1 grabados de 31 segundos de reloj de pared.
        assert_eq!(clock.elapsed(after(start, 31)), Duration::from_secs(6));
    }

    #[test]
    fn resuming_a_running_clock_does_not_restart_it() {
        let start = origin();
        let mut clock = Clock::new();
        clock.resume(start);
        clock.resume(after(start, 5));

        assert_eq!(clock.elapsed(after(start, 10)), Duration::from_secs(10));
    }

    #[test]
    fn pausing_a_stopped_clock_does_not_lose_time() {
        let start = origin();
        let mut clock = Clock::new();
        clock.resume(start);
        clock.pause(after(start, 5));
        clock.pause(after(start, 9));

        assert_eq!(clock.elapsed(after(start, 20)), Duration::from_secs(5));
    }

    #[test]
    fn a_clock_never_goes_backwards() {
        // `Instant` es monótono, pero la resta protegida evita que un instante
        // anterior al de arranque produzca una duración disparatada.
        let start = origin();
        let mut clock = Clock::new();
        clock.resume(after(start, 10));

        assert_eq!(clock.elapsed(start), Duration::ZERO);
    }

    #[test]
    fn no_frames_are_due_at_the_start() {
        assert_eq!(frames_due(Duration::ZERO, 30), 0);
    }

    #[test]
    fn one_second_owes_a_full_second_of_frames() {
        assert_eq!(frames_due(Duration::from_secs(1), 30), 30);
    }

    #[test]
    fn frames_due_grows_with_the_frame_rate() {
        assert_eq!(frames_due(Duration::from_secs(2), 60), 120);
    }

    #[test]
    fn frames_due_truncates_instead_of_rounding_up() {
        // Medio fotograma todavía no toca escribirlo.
        assert_eq!(frames_due(Duration::from_millis(16), 30), 0);
        assert_eq!(frames_due(Duration::from_millis(34), 30), 1);
    }

    #[test]
    fn a_frame_rate_of_zero_owes_nothing() {
        assert_eq!(frames_due(Duration::from_secs(10), 0), 0);
    }

    #[test]
    fn a_short_recording_reads_as_minutes_and_seconds() {
        assert_eq!(format_duration(Duration::from_secs(9)), "00:09");
    }

    #[test]
    fn minutes_are_padded() {
        assert_eq!(format_duration(Duration::from_secs(65)), "01:05");
    }

    #[test]
    fn an_hour_adds_its_own_field() {
        assert_eq!(format_duration(Duration::from_secs(3661)), "1:01:01");
    }

    #[test]
    fn just_under_an_hour_stays_in_minutes() {
        assert_eq!(format_duration(Duration::from_secs(3599)), "59:59");
    }
}
