//! Geometría en coordenadas de escritorio virtual.

use serde::{Deserialize, Serialize};

/// Rectángulo en píxeles físicos del escritorio virtual.
///
/// El origen puede ser negativo: en Windows los monitores situados a la izquierda
/// o por encima del primario tienen coordenadas negativas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    /// Coordenada X de la esquina superior izquierda.
    pub x: i32,
    /// Coordenada Y de la esquina superior izquierda.
    pub y: i32,
    /// Anchura en píxeles.
    pub width: u32,
    /// Altura en píxeles.
    pub height: u32,
}

impl Rect {
    /// Crea un rectángulo a partir de su origen y su tamaño.
    #[must_use]
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self { x, y, width, height }
    }

    /// Crea un rectángulo a partir de dos esquinas opuestas, en cualquier orden.
    ///
    /// Es lo que necesita el overlay de selección (HU-02): el usuario puede
    /// arrastrar en las cuatro direcciones.
    #[must_use]
    pub fn from_corners(x1: i32, y1: i32, x2: i32, y2: i32) -> Self {
        let (left, right) = if x1 <= x2 { (x1, x2) } else { (x2, x1) };
        let (top, bottom) = if y1 <= y2 { (y1, y2) } else { (y2, y1) };
        Self { x: left, y: top, width: right.abs_diff(left), height: bottom.abs_diff(top) }
    }

    /// Coordenada X del borde derecho (exclusiva).
    #[must_use]
    pub const fn right(&self) -> i32 {
        self.x.saturating_add(self.width as i32)
    }

    /// Coordenada Y del borde inferior (exclusiva).
    #[must_use]
    pub const fn bottom(&self) -> i32 {
        self.y.saturating_add(self.height as i32)
    }

    /// `true` si el rectángulo no encierra ningún píxel.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// `true` si el punto cae dentro del rectángulo.
    ///
    /// Los bordes derecho e inferior son exclusivos, igual que en el resto de la
    /// aritmética de rectángulos: un punto en `right()` pertenece al rectángulo
    /// contiguo, no a este.
    #[must_use]
    pub const fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// Número de píxeles que cubre el rectángulo.
    #[must_use]
    pub const fn area(&self) -> u64 {
        (self.width as u64) * (self.height as u64)
    }

    /// Intersección con otro rectángulo, o `None` si no se solapan.
    #[must_use]
    pub fn intersection(&self, other: &Self) -> Option<Self> {
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());

        if right <= left || bottom <= top {
            return None;
        }
        Some(Self::from_corners(left, top, right, bottom))
    }

    /// Traslada el rectángulo para expresarlo relativo a `origin`.
    ///
    /// Convierte coordenadas del escritorio virtual a coordenadas locales de un
    /// monitor, que es lo que espera el recorte de la imagen capturada.
    #[must_use]
    pub fn relative_to(&self, origin: &Self) -> Self {
        Self { x: self.x - origin.x, y: self.y - origin.y, width: self.width, height: self.height }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_corners_normalizes_reversed_drag() {
        let dragged_up_left = Rect::from_corners(300, 200, 100, 50);
        assert_eq!(dragged_up_left, Rect::new(100, 50, 200, 150));
    }

    #[test]
    fn from_corners_handles_negative_origin() {
        let across_monitors = Rect::from_corners(-1920, -100, 0, 980);
        assert_eq!(across_monitors, Rect::new(-1920, -100, 1920, 1080));
    }

    #[test]
    fn zero_width_rect_is_empty() {
        assert!(Rect::new(10, 10, 0, 100).is_empty());
    }

    #[test]
    fn area_does_not_overflow_on_large_canvas() {
        let huge = Rect::new(0, 0, u32::MAX, u32::MAX);
        assert_eq!(huge.area(), u64::from(u32::MAX) * u64::from(u32::MAX));
    }

    #[test]
    fn contains_accepts_an_interior_point() {
        assert!(Rect::new(0, 0, 100, 100).contains(50, 50));
    }

    #[test]
    fn contains_includes_the_top_left_corner() {
        assert!(Rect::new(10, 20, 100, 100).contains(10, 20));
    }

    #[test]
    fn contains_excludes_the_bottom_right_corner() {
        // (110, 120) pertenece al rectángulo contiguo, no a este.
        assert!(!Rect::new(10, 20, 100, 100).contains(110, 120));
    }

    #[test]
    fn contains_works_with_negative_coordinates() {
        assert!(Rect::new(-1920, -100, 1920, 1080).contains(-1000, 0));
    }

    #[test]
    fn contains_rejects_a_point_outside() {
        assert!(!Rect::new(0, 0, 100, 100).contains(-1, 50));
    }

    #[test]
    fn intersection_returns_overlap() {
        let a = Rect::new(0, 0, 100, 100);
        let b = Rect::new(50, 50, 100, 100);
        assert_eq!(a.intersection(&b), Some(Rect::new(50, 50, 50, 50)));
    }

    #[test]
    fn intersection_is_none_when_disjoint() {
        let a = Rect::new(0, 0, 10, 10);
        let b = Rect::new(20, 20, 10, 10);
        assert_eq!(a.intersection(&b), None);
    }

    #[test]
    fn intersection_is_none_when_only_edges_touch() {
        let a = Rect::new(0, 0, 10, 10);
        let b = Rect::new(10, 0, 10, 10);
        assert_eq!(a.intersection(&b), None);
    }

    #[test]
    fn relative_to_translates_into_monitor_space() {
        let monitor = Rect::new(-1920, 0, 1920, 1080);
        let selection = Rect::new(-1820, 100, 400, 300);
        assert_eq!(selection.relative_to(&monitor), Rect::new(100, 100, 400, 300));
    }
}
