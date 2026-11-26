//! Snezhok core: configuration with tray presets.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Snow density preset (tray: «Плотность»).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Density {
    Sparse,
    #[serde(rename = "Normal")]
    Normal,
    Heavy,
}

/// Fall speed preset (tray: «Скорость»).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Speed {
    Slow,
    #[serde(rename = "Normal")]
    Normal,
    Fast,
}

/// Wind preset (tray: «Ветер»).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Wind {
    Calm,
    Light,
    Fresh,
    Storm,
}

/// Flake size preset (tray: «Размер»).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlakeSize {
    Small,
    #[serde(rename = "Medium")]
    Medium,
    Large,
}

/// Everything the tray can tweak, persisted as JSON.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub density: Density,
    pub speed: Speed,
    pub wind: Wind,
    pub size: FlakeSize,
    /// Mix in six-arm crystal sprites.
    pub crystals: bool,
    /// Rare large blurred foreground flakes.
    pub big_flakes: bool,
    /// Accumulate drifts along the bottom edge.
    pub drifts: bool,
    /// Hide snow while the foreground window is maximized
    /// («снег только на рабочем столе»).
    pub desktop_only: bool,
    /// Hide snow while a fullscreen app (game) is in foreground.
    pub pause_in_fullscreen: bool,
    /// Start with Windows (registry Run key).
    pub autostart: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            density: Density::Normal,
            speed: Speed::Normal,
            wind: Wind::Light,
            size: FlakeSize::Medium,
            crystals: true,
            big_flakes: true,
            drifts: true,
            desktop_only: false,
            pause_in_fullscreen: true,
            autostart: false,
        }
    }
}

impl Config {
    /// Simultaneous flakes on screen.
    pub fn target_count(&self) -> usize {
        match self.density {
            Density::Sparse => 150,
            Density::Normal => 380,
            Density::Heavy => 900,
        }
    }

    /// Multiplier for per-flake fall speed.
    pub fn speed_mult(&self) -> f32 {
        match self.speed {
            Speed::Slow => 0.55,
            Speed::Normal => 1.0,
            Speed::Fast => 1.9,
        }
    }

    /// Horizontal wind, px/s.
    pub fn wind_px(&self) -> f32 {
        match self.wind {
            Wind::Calm => 0.0,
            Wind::Light => 60.0,
            Wind::Fresh => 160.0,
            Wind::Storm => 320.0,
        }
    }

    /// Multiplier for flake radius.
    pub fn size_mult(&self) -> f32 {
        match self.size {
            FlakeSize::Small => 0.7,
            FlakeSize::Medium => 1.0,
            FlakeSize::Large => 1.55,
        }
    }

    pub fn load(path: &Path) -> Config {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into());
        std::fs::write(path, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_ordered() {
        let d = |x: Density| {
            Config {
                density: x,
                ..Config::default()
            }
            .target_count()
        };
        assert!(d(Density::Sparse) < d(Density::Normal));
        assert!(d(Density::Normal) < d(Density::Heavy));

        let s = |x: Speed| {
            Config {
                speed: x,
                ..Config::default()
            }
            .speed_mult()
        };
        assert!(s(Speed::Slow) < s(Speed::Normal));
        assert!(s(Speed::Normal) < s(Speed::Fast));

        let w = |x: Wind| {
            Config {
                wind: x,
                ..Config::default()
            }
            .wind_px()
        };
        assert!(w(Wind::Calm) < w(Wind::Light));
        assert!(w(Wind::Light) < w(Wind::Fresh));
        assert!(w(Wind::Fresh) < w(Wind::Storm));

        let z = |x: FlakeSize| {
            Config {
                size: x,
                ..Config::default()
            }
            .size_mult()
        };
        assert!(z(FlakeSize::Small) < z(FlakeSize::Medium));
        assert!(z(FlakeSize::Medium) < z(FlakeSize::Large));
    }

    #[test]
    fn json_roundtrip() {
        let cfg = Config {
            density: Density::Heavy,
            speed: Speed::Fast,
            wind: Wind::Storm,
            size: FlakeSize::Large,
            crystals: false,
            big_flakes: false,
            drifts: false,
            desktop_only: true,
            pause_in_fullscreen: false,
            autostart: true,
        };
        let text = serde_json::to_string(&cfg).unwrap();
        let back: Config = serde_json::from_str(&text).unwrap();
        assert_eq!(back.density, Density::Heavy);
        assert_eq!(back.wind, Wind::Storm);
        assert!(back.autostart && back.desktop_only);
        assert!(!back.crystals);
    }

    #[test]
    fn unknown_fields_and_gaps_fall_back_to_defaults() {
        let back: Config = serde_json::from_str(r#"{"density":"Heavy"}"#).unwrap();
        assert_eq!(back.density, Density::Heavy);
        assert_eq!(back.speed, Speed::Normal);
        assert!(back.pause_in_fullscreen);
        let back: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(back, Config::default());
    }
}
