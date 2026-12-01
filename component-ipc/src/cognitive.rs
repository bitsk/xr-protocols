// SPDX-License-Identifier: GPL-3.0-or-later
use crate::AetherTheme;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CognitivePlacement {
    pub target: String,
    pub pose: CognitivePose,
    pub width_deg: f32,
    pub start_ms: u32,
    pub visible: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CognitivePose {
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub distance_m: f32,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CognitiveTransaction {
    #[serde(default)]
    pub placements: Vec<CognitivePlacement>,
    pub theme: Option<AetherTheme>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CognitiveOrbitCard {
    pub surface_id: String,
    pub compact: bool,
    pub lines: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CognitiveOrbitDelta {
    pub surface_id: String,
    pub updates: Vec<(usize, String)>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct SemanticFocus {
    pub surface_id: String,
    pub app_id: Option<String>,
    pub title: Option<String>,
    pub focus_epoch: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticWindow {
    pub surface_id: String,
    pub app_id: Option<String>,
    pub title: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SemanticPointer {
    Left,
    Right,
    Gaze,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SemanticTargetKind {
    Surface,
    Widget,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct SemanticRay {
    pub pointer_id: SemanticPointer,
    pub target_kind: SemanticTargetKind,
    pub id: String,
    pub local_px: [u32; 2],
    pub distance_m: f32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct SemanticScene {
    pub aether_theme: Option<String>,
    pub active_workspace: u32,
    pub focused_target: Option<SemanticFocus>,
    pub windows: Vec<SemanticWindow>,
    pub ray_targets: Vec<SemanticRay>,
    pub horizontal_fov_deg: Option<f32>,
}
