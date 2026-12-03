// SPDX-License-Identifier: GPL-3.0-or-later
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AetherPreset {
    Qingkong,
    Liuxia,
    Xingye,
    Lingtou,
    Jingtou,
}

impl AetherPreset {
    pub const ALL: [Self; 5] = [
        Self::Qingkong,
        Self::Liuxia,
        Self::Xingye,
        Self::Lingtou,
        Self::Jingtou,
    ];

    /// Cover image installed by the immutable theme packages.
    pub fn cover_path(self) -> std::path::PathBuf {
        let directory = self.id().trim_start_matches("aether.");
        let dirs = std::env::var_os("XDG_DATA_DIRS")
            .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        let asset = std::path::Path::new("xr/environments")
            .join(directory)
            .join("cover.png");
        std::env::split_paths(&dirs)
            .filter(|root| root.is_absolute())
            .map(|root| root.join(&asset))
            .find(|path| path.is_file())
            .unwrap_or_else(|| std::path::Path::new("/usr/share").join(asset))
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Qingkong => "aether.qingkong",
            Self::Liuxia => "aether.liuxia",
            Self::Xingye => "aether.xingye",
            Self::Lingtou => "aether.lingtou",
            Self::Jingtou => "aether.jingtou",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AetherColorScheme {
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
#[repr(C, align(16))]
pub struct AetherUniformBlock {
    pub sky: [[f32; 4]; 3],
    pub glass: [f32; 4],
    pub foreground: [f32; 4],
    pub accent: [f32; 4],
    pub optics: [f32; 4],
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AetherTheme {
    Official {
        id: AetherPreset,
    },
    Generated {
        id: String,
        block: AetherUniformBlock,
        color_scheme: AetherColorScheme,
    },
}

impl AetherTheme {
    pub fn id(&self) -> &str {
        match self {
            Self::Official { id } => id.id(),
            Self::Generated { id, .. } => id,
        }
    }

    pub fn color_scheme(&self) -> Option<AetherColorScheme> {
        match self {
            Self::Official { id } => match id {
                AetherPreset::Qingkong | AetherPreset::Liuxia => Some(AetherColorScheme::Light),
                AetherPreset::Xingye | AetherPreset::Jingtou => Some(AetherColorScheme::Dark),
                AetherPreset::Lingtou => None,
            },
            Self::Generated { color_scheme, .. } => Some(*color_scheme),
        }
    }
}

fn srgb(rgb: u32, alpha: f32) -> [f32; 4] {
    let channel = |shift: u32| {
        let v = ((rgb >> shift) & 255) as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    [channel(16), channel(8), channel(0), alpha]
}

impl AetherPreset {
    pub fn uniform(self) -> AetherUniformBlock {
        let (stops, glass, alpha, foreground, accent, solar) = match self {
            Self::Lingtou => {
                let mut clear = Self::Qingkong.uniform();
                clear.sky = [[0.; 4]; 3];
                return clear;
            }
            Self::Jingtou => {
                return AetherUniformBlock {
                    sky: [[0.; 4]; 3],
                    glass: srgb(0x101719, 0.72),
                    foreground: srgb(0xf2fcff, 1.),
                    accent: srgb(0xaff2ff, 1.),
                    optics: [0., 0., 0.55, 0.],
                };
            }
            Self::Qingkong => (
                [0x79b8ef, 0xebf2f7, 0xb7cbd7],
                0xe8f0f8,
                0.68,
                0x233047,
                0x3790fa,
                [36., 155.],
            ),
            Self::Liuxia => (
                [0x857899, 0xe8c4a1, 0x998f99],
                0xefece8,
                0.7,
                0x2b2927,
                0x755126,
                [7., 250.],
            ),
            Self::Xingye => (
                [0x101a32, 0x28324b, 0x141b2a],
                0x171f2e,
                0.74,
                0xf0f5fa,
                0x5ca8ff,
                [-24., 290.],
            ),
        };
        AetherUniformBlock {
            sky: stops.map(|color| srgb(color, 1.0)),
            glass: srgb(glass, alpha),
            foreground: srgb(foreground, 1.0),
            accent: srgb(accent, 1.0),
            optics: [solar[0], solar[1], 0.32, 0.0],
        }
    }
}

impl AetherUniformBlock {
    /// A theme change mutates only uniform lanes. Interpolate azimuth on the shortest arc.
    pub fn transition(&self, next: &Self, elapsed: Duration) -> Self {
        let linear = (elapsed.as_secs_f32() / 0.6).min(1.0);
        if linear == 1.0 {
            return *next;
        }
        let t = linear * linear * (3.0 - 2.0 * linear);
        let mix = |a: [f32; 4], b: [f32; 4]| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
        let mut optics = mix(self.optics, next.optics);
        let arc = (next.optics[1] - self.optics[1] + 180.0).rem_euclid(360.0) - 180.0;
        optics[1] = (self.optics[1] + t * arc).rem_euclid(360.0);
        Self {
            sky: std::array::from_fn(|i| mix(self.sky[i], next.sky[i])),
            glass: mix(self.glass, next.glass),
            foreground: mix(self.foreground, next.foreground),
            accent: mix(self.accent, next.accent),
            optics,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uniform_abi_and_transition_endpoints() {
        let day = AetherPreset::Qingkong.uniform();
        let night = AetherPreset::Xingye.uniform();
        assert_eq!(size_of::<AetherUniformBlock>(), 7 * 16);
        assert_eq!(day.transition(&night, Duration::ZERO), day);
        assert_eq!(day.transition(&night, Duration::from_millis(600)), night);
        let mid = day.transition(&night, Duration::from_millis(300));
        for i in 0..3 {
            assert!((mid.sky[0][i] - (day.sky[0][i] + night.sky[0][i]) * 0.5).abs() < 1e-6);
        }
    }
}
