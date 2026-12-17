use serde::{Deserialize, Serialize};

/// Layout mode for the cover page.
///
/// Controls whether the GA solver or the deterministic cover solver is used for
/// page 0, and which fixed slot geometry the cover solver generates.
///
/// **Default:** `Split` — one photo per front/back panel, aspect-ratio preserved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum CoverMode {
    /// GA solver optimises the cover like any other page (existing behaviour).
    Free,
    /// One photo on the front panel, aspect-ratio preserved and centred.
    Front,
    /// One photo filling the entire front panel (may crop).
    FrontFull,
    /// One photo on the back panel, aspect-ratio preserved and centred.
    Back,
    /// One photo filling the entire back panel (may crop).
    BackFull,
    /// One photo spanning the full spread (over spine), aspect-ratio preserved and centred.
    Spread,
    /// One photo filling the full spread (may crop).
    SpreadFull,
    /// Two photos: slot 0 → front, slot 1 → back, aspect-ratio preserved and centred.
    #[default]
    Split,
    /// Two photos: slot 0 → front, slot 1 → back, each half fully filled (may crop).
    SplitFull,
}

impl CoverMode {
    /// Number of photo slots this mode requires.
    /// Returns `None` for `Free` (any count is valid).
    pub fn required_slots(self) -> Option<usize> {
        match self {
            CoverMode::Free => None,
            CoverMode::Split | CoverMode::SplitFull => Some(2),
            _ => Some(1),
        }
    }

    /// `true` when the GA solver should be used instead of the cover solver.
    pub fn is_free(self) -> bool {
        self == CoverMode::Free
    }

    /// `true` when the mode intentionally fills slots without preserving aspect ratio (cropping modes).
    /// AR mismatch between slot and photo is expected and should not trigger re-solving.
    pub fn allows_ar_mismatch(self) -> bool {
        matches!(
            self,
            CoverMode::FrontFull
                | CoverMode::BackFull
                | CoverMode::SpreadFull
                | CoverMode::SplitFull
        )
    }
}

/// Spine configuration: auto-calculated from page count or fixed by user.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "spine_mode", rename_all = "snake_case")]
pub enum SpineConfig {
    /// Spine width calculated from inner page count: (pages / 10) * spine_mm_per_10_pages.
    /// Affects cover total width.
    Auto { spine_mm_per_10_pages: f64 },
    /// Fixed spine width provided by user. Does NOT affect cover total width in solver,
    /// but is used by the template for display and text sizing.
    Fixed { spine_width_mm: f64 },
}

impl Default for SpineConfig {
    fn default() -> Self {
        SpineConfig::Auto {
            spine_mm_per_10_pages: 1.4,
        }
    }
}

/// Cover configuration. Present only if the project has a cover page.
/// Absence of this block means no cover exists.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CoverConfig {
    /// Whether the first layout entry is treated as the cover page.
    /// false = cover block present but disabled.
    #[serde(default)]
    pub active: bool,
    /// Slot layout mode. `Free` delegates to the GA solver; all other modes use
    /// the deterministic cover solver and bypass the GA entirely.
    #[serde(default)]
    pub mode: CoverMode,
    /// Minimum gap in mm between a photo edge and the spine (for front/back/split modes).
    /// Ignored for spread modes. Default: 5.0.
    #[serde(default = "default_spine_clearance_mm")]
    pub spine_clearance_mm: f64,
    /// Spine configuration: auto or fixed.
    #[serde(default, flatten)]
    pub spine: SpineConfig,
    /// Total cover width in mm (front + back, without spine).
    #[serde(default)]
    pub front_back_width_mm: f64,
    /// Cover height in mm.
    #[serde(default)]
    pub height_mm: f64,
    /// Text printed on the spine. Defaults to `book.title` if absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spine_text: Option<String>,
    #[serde(default)]
    pub bleed_mm: f64,
    #[serde(default)]
    pub margin_mm: f64,
    #[serde(default)]
    pub gap_mm: f64,
    #[serde(default)]
    pub bleed_threshold_mm: f64,
    /// Release builds write the cover to `{name}_final_cover.pdf` and only the
    /// inner pages to `{name}_final.pdf` (e.g. for CEWE). Has no effect while
    /// the cover is inactive or on preview builds. Default: false.
    #[serde(default)]
    pub separate_pdf: bool,
}

fn default_spine_clearance_mm() -> f64 {
    5.0
}

impl Default for CoverConfig {
    fn default() -> Self {
        CoverConfig {
            active: false,
            mode: CoverMode::Split,
            spine_clearance_mm: default_spine_clearance_mm(),
            spine: SpineConfig::default(),
            front_back_width_mm: 0.0,
            height_mm: 0.0,
            spine_text: None,
            bleed_mm: 3.0,
            margin_mm: 0.0,
            gap_mm: 5.0,
            bleed_threshold_mm: 3.0,
            separate_pdf: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_mode_required_slots() {
        assert_eq!(CoverMode::Free.required_slots(), None);
        assert_eq!(CoverMode::Front.required_slots(), Some(1));
        assert_eq!(CoverMode::FrontFull.required_slots(), Some(1));
        assert_eq!(CoverMode::Back.required_slots(), Some(1));
        assert_eq!(CoverMode::BackFull.required_slots(), Some(1));
        assert_eq!(CoverMode::Spread.required_slots(), Some(1));
        assert_eq!(CoverMode::SpreadFull.required_slots(), Some(1));
        assert_eq!(CoverMode::Split.required_slots(), Some(2));
        assert_eq!(CoverMode::SplitFull.required_slots(), Some(2));
    }

    #[test]
    fn cover_mode_is_free() {
        assert!(CoverMode::Free.is_free());
        assert!(!CoverMode::Front.is_free());
        assert!(!CoverMode::Split.is_free());
    }

    #[test]
    fn cover_mode_allows_ar_mismatch() {
        assert!(!CoverMode::Free.allows_ar_mismatch());
        assert!(!CoverMode::Front.allows_ar_mismatch());
        assert!(CoverMode::FrontFull.allows_ar_mismatch());
        assert!(!CoverMode::Back.allows_ar_mismatch());
        assert!(CoverMode::BackFull.allows_ar_mismatch());
        assert!(!CoverMode::Spread.allows_ar_mismatch());
        assert!(CoverMode::SpreadFull.allows_ar_mismatch());
        assert!(!CoverMode::Split.allows_ar_mismatch());
        assert!(CoverMode::SplitFull.allows_ar_mismatch());
    }

    #[test]
    fn cover_mode_serde_roundtrip() {
        let yaml = serde_yaml::to_string(&CoverMode::FrontFull).unwrap();
        assert_eq!(yaml.trim(), "front-full");
        let back: CoverMode = serde_yaml::from_str("back-full").unwrap();
        assert_eq!(back, CoverMode::BackFull);
        let free: CoverMode = serde_yaml::from_str("free").unwrap();
        assert_eq!(free, CoverMode::Free);
    }

    #[test]
    fn cover_mode_default_matches_cover_config_default() {
        assert_eq!(CoverMode::default(), CoverConfig::default().mode);
    }

    #[test]
    fn separate_pdf_defaults_to_false_when_missing() {
        let yaml = "active: true\nspine_mode: fixed\nspine_width_mm: 10.0\n";
        let c: CoverConfig = serde_yaml::from_str(yaml).unwrap();
        assert!(!c.separate_pdf);
        let c: CoverConfig = serde_yaml::from_str(&format!("{yaml}separate_pdf: true\n")).unwrap();
        assert!(c.separate_pdf);
        assert!(!CoverConfig::default().separate_pdf);
    }

    #[test]
    fn spine_clearance_default() {
        let c = CoverConfig::default();
        assert!((c.spine_clearance_mm - 5.0).abs() < 1e-9);
    }
}
