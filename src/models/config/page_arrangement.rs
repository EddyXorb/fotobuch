use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// How the inner pages of the printed book are arranged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PageArrangement {
    /// Single pages, the first inner page is a left-hand page.
    SingleFirstLeft,
    /// Single pages, the first inner page is a right-hand page.
    #[default]
    SingleFirstRight,
    /// Each page is a full spread (e.g. layflat binding), so there is no spine edge.
    Spread,
}

impl PageArrangement {
    const ALL: [Self; 3] = [Self::SingleFirstLeft, Self::SingleFirstRight, Self::Spread];

    fn as_str(self) -> &'static str {
        match self {
            Self::SingleFirstLeft => "single-first-left",
            Self::SingleFirstRight => "single-first-right",
            Self::Spread => "spread",
        }
    }
}

impl fmt::Display for PageArrangement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PageArrangement {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.to_ascii_lowercase();
        Self::ALL
            .into_iter()
            .find(|a| a.as_str() == s)
            .ok_or_else(|| {
                format!(
                    "invalid page arrangement '{s}', expected one of: \
                     single-first-left, single-first-right, spread"
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_single_first_right() {
        assert_eq!(
            PageArrangement::default(),
            PageArrangement::SingleFirstRight
        );
    }

    #[test]
    fn parse_and_display_round_trip() {
        for a in PageArrangement::ALL {
            assert_eq!(a.to_string().parse::<PageArrangement>(), Ok(a));
        }
        assert_eq!("Spread".parse(), Ok(PageArrangement::Spread));
        assert!("right".parse::<PageArrangement>().is_err());
    }

    #[test]
    fn serde_uses_kebab_case() {
        for a in PageArrangement::ALL {
            let yaml = serde_yaml::to_string(&a).unwrap();
            assert_eq!(yaml.trim(), a.to_string());
            assert_eq!(serde_yaml::from_str::<PageArrangement>(&yaml).unwrap(), a);
        }
    }
}
