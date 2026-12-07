pub trait CanvasConfig {
    fn page_width_mm(&self) -> f64;
    fn page_height_mm(&self) -> f64;
    /// Bleed that photos near an edge are zoomed into, the same on every edge.
    fn bleed_mm(&self) -> f64;
    fn margin_mm(&self) -> f64;
    fn gap_mm(&self) -> f64;
    fn bleed_threshold_mm(&self) -> f64;
}
