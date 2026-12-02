// SPDX-License-Identifier: GPL-3.0-or-later
use crate::AetherPreset;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(try_from = "String")]
pub struct WidgetId(String);

impl TryFrom<String> for WidgetId {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.starts_with(|c: char| c.is_ascii_alphanumeric())
            && value.len() <= 96
            && value
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        {
            Ok(Self(value))
        } else {
            Err("invalid registered identifier")
        }
    }
}

impl WidgetId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetContainer {
    #[default]
    OrbitCard,
    AttachedBadge,
    SpatialToast,
    GhostVolume,
    RadialQuickRing,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WidgetAnchor {
    #[default]
    WorldOrbit,
    WindowEdge {
        target: WidgetId,
    },
    HandWrist {
        hand: WidgetHand,
    },
    GazeToast,
    AvatarAura,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetHand {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub enum WidgetMaterial {
    #[serde(rename = "lumen.mist_card")]
    MistCard,
    #[serde(rename = "lumen.ghost_wireframe")]
    GhostWireframe,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetSize {
    CompactPill,
    GlanceCard,
    ActionSheet,
    InspectorPanel,
}

impl WidgetSize {
    pub fn max_atoms(self) -> usize {
        match self {
            Self::CompactPill => 1,
            Self::GlanceCard => 2,
            Self::ActionSheet => 4,
            Self::InspectorPanel => 6,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(untagged)]
pub enum WidgetValue {
    Text(String),
    Number(f32),
    Toggle(bool),
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonTone {
    #[default]
    Secondary,
    Primary,
    Danger,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WidgetAtom {
    Label {
        text: String,
    },
    StatusChip {
        binding: WidgetId,
    },
    MetricGauge {
        label: String,
        binding: WidgetId,
        min: f32,
        max: f32,
    },
    DiffPreview {
        label: String,
        before: WidgetId,
        after: WidgetId,
    },
    TimelineStep {
        label: String,
        binding: WidgetId,
    },
    MediaPreview {
        label: String,
        media: AetherPreset,
    },
    SpatialButton {
        label: String,
        action: WidgetId,
        hit_deg: f32,
        #[serde(default)]
        tone: ButtonTone,
    },
    PrecisionSlider {
        label: String,
        binding: WidgetId,
        action: WidgetId,
        min: f32,
        max: f32,
        step: f32,
        hit_deg: f32,
    },
    TogglePill {
        label: String,
        binding: WidgetId,
        action: WidgetId,
        hit_deg: f32,
    },
    OptionCarousel {
        label: String,
        binding: WidgetId,
        action: WidgetId,
        options: Vec<String>,
        hit_deg: f32,
    },
    VoiceOrTextInput {
        label: String,
        binding: WidgetId,
        action: WidgetId,
        hit_deg: f32,
    },
}

impl WidgetAtom {
    pub fn minimum_hit_angle(&self) -> Option<f32> {
        match self {
            Self::SpatialButton { hit_deg, .. }
            | Self::PrecisionSlider { hit_deg, .. }
            | Self::TogglePill { hit_deg, .. }
            | Self::OptionCarousel { hit_deg, .. }
            | Self::VoiceOrTextInput { hit_deg, .. } => Some(*hit_deg),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CognitiveWidgetSurface {
    pub surface_id: WidgetId,
    pub material: WidgetMaterial,
    pub size_preset: WidgetSize,
    #[serde(default)]
    pub container: WidgetContainer,
    #[serde(default)]
    pub anchor: WidgetAnchor,
    pub ttl_ms: Option<u32>,
    pub widgets: Vec<WidgetAtom>,
    #[serde(default)]
    pub data_model: BTreeMap<WidgetId, WidgetValue>,
}

fn valid_text(value: &str) -> bool {
    value.len() <= 256 && !value.chars().any(char::is_control)
}

fn valid_value(value: &WidgetValue) -> bool {
    match value {
        WidgetValue::Text(value) => valid_text(value),
        WidgetValue::Number(value) => value.is_finite(),
        WidgetValue::Toggle(_) => true,
    }
}

impl CognitiveWidgetSurface {
    pub fn validate(&self) -> Result<(), &'static str> {
        use WidgetAtom::*;
        let row_count = self.widgets.len();
        if row_count == 0 || row_count > self.size_preset.max_atoms() {
            return Err("widget count exceeds the size preset");
        }
        if self
            .ttl_ms
            .is_some_and(|ttl| !(250..=120_000).contains(&ttl))
        {
            return Err("widget lifetime must be between 250 and 120000 ms");
        }
        if self.container == WidgetContainer::AttachedBadge
            && !matches!(self.anchor, WidgetAnchor::WindowEdge { .. })
        {
            return Err("AttachedBadge requires a window-edge anchor");
        }
        if (self.container == WidgetContainer::GhostVolume)
            != (self.material == WidgetMaterial::GhostWireframe)
        {
            return Err("ghost wireframe material belongs exclusively to GhostVolume");
        }
        if self.container == WidgetContainer::RadialQuickRing
            && (!(4..=6).contains(&row_count)
                || !self
                    .widgets
                    .iter()
                    .all(|atom| matches!(atom, SpatialButton { .. })))
        {
            return Err("RadialQuickRing requires four to six spatial buttons");
        }
        if self.data_model.len() > 16 || !self.data_model.values().all(valid_value) {
            return Err("widget data model exceeds its size or value bounds");
        }
        let value = |key: &WidgetId| self.data_model.get(key);
        let mut primary = 0;
        for atom in &self.widgets {
            if let Some(angle) = atom.minimum_hit_angle() {
                if !(2.2..=20.).contains(&angle) {
                    return Err("interactive hit angle must be between 2.2 and 20 degrees");
                }
                if matches!(
                    self.container,
                    WidgetContainer::GhostVolume | WidgetContainer::SpatialToast
                ) {
                    return Err("ghosts and toasts cannot own interactive controls");
                }
            }
            let text = match atom {
                Label { text } => text,
                StatusChip { binding } => {
                    if !matches!(value(binding), Some(WidgetValue::Text(_))) {
                        return Err("status chip requires a text binding");
                    }
                    continue;
                }
                MetricGauge {
                    label,
                    binding,
                    min,
                    max,
                }
                | PrecisionSlider {
                    label,
                    binding,
                    min,
                    max,
                    ..
                } => {
                    if !min.is_finite()
                        || !max.is_finite()
                        || max <= min
                        || !(max - min).is_finite()
                        || !matches!(value(binding), Some(WidgetValue::Number(n)) if (*min..=*max).contains(n))
                    {
                        return Err("numeric control requires a finite in-range binding");
                    }
                    if let PrecisionSlider { step, .. } = atom {
                        if !step.is_finite()
                            || *step <= 0.
                            || *step > max - min
                            || !((max - min) / step).is_finite()
                        {
                            return Err("slider step must be finite and within the control range");
                        }
                    }
                    label
                }
                DiffPreview {
                    label,
                    before,
                    after,
                } => {
                    if ![before, after]
                        .into_iter()
                        .all(|key| matches!(value(key), Some(WidgetValue::Text(_))))
                    {
                        return Err("diff preview requires text before and after bindings");
                    }
                    label
                }
                TimelineStep { label, binding } => {
                    if !matches!(value(binding), Some(WidgetValue::Text(s)) if ["pending", "active", "done", "failed"].contains(&s.as_str()))
                    {
                        return Err("timeline status must be pending, active, done, or failed");
                    }
                    label
                }
                MediaPreview { label, .. } => label,
                SpatialButton { label, tone, .. } => {
                    primary += usize::from(*tone == ButtonTone::Primary);
                    label
                }
                TogglePill { label, binding, .. } => {
                    if !matches!(value(binding), Some(WidgetValue::Toggle(_))) {
                        return Err("toggle pill requires a boolean binding");
                    }
                    label
                }
                OptionCarousel {
                    label,
                    binding,
                    options,
                    ..
                } => {
                    if !(2..=8).contains(&options.len())
                        || !options
                            .iter()
                            .all(|item| !item.is_empty() && item.len() <= 64 && valid_text(item))
                        || options.iter().collect::<BTreeSet<_>>().len() != options.len()
                        || !matches!(value(binding), Some(WidgetValue::Text(s)) if options.contains(s))
                    {
                        return Err(
                            "carousel requires two to eight unique choices and a declared selection",
                        );
                    }
                    label
                }
                VoiceOrTextInput { label, binding, .. } => {
                    if !matches!(value(binding), Some(WidgetValue::Text(_))) {
                        return Err("text input requires a text binding");
                    }
                    label
                }
            };
            if text.is_empty() || !valid_text(text) {
                return Err("widget label must be a bounded nonempty single line");
            }
        }
        if primary > 2 {
            return Err("a surface can have at most two primary actions");
        }
        Ok(())
    }

    pub fn apply_delta(&mut self, delta: WidgetDelta) -> Result<(), &'static str> {
        if self.surface_id != delta.surface_id {
            return Err("delta surface differs from its owner");
        }
        let mut next = self.clone();
        for patch in delta.patch {
            let (key, value) = patch.into_replacement()?;
            let previous = next
                .data_model
                .get_mut(&key)
                .ok_or("patch key is outside the declared data model")?;
            if std::mem::discriminant(previous) != std::mem::discriminant(&value) {
                return Err("patch cannot change the type of a declared binding");
            }
            *previous = value;
        }
        next.validate()?;
        *self = next;
        Ok(())
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WidgetDelta {
    pub surface_id: WidgetId,
    pub patch: Vec<WidgetPatch>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum WidgetPatch {
    Replace { path: String, value: WidgetValue },
}

fn patch_key(path: &str, value: &WidgetValue) -> Result<WidgetId, &'static str> {
    if !valid_value(value) {
        return Err("patch value exceeds its bounds");
    }
    path.strip_prefix("/data_model/")
        .ok_or("patch must target /data_model/<key>")?
        .to_owned()
        .try_into()
}

impl WidgetDelta {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(1..=16).contains(&self.patch.len()) {
            return Err("delta requires between one and sixteen replacements");
        }
        let mut keys = BTreeSet::new();
        for WidgetPatch::Replace { path, value } in &self.patch {
            if !keys.insert(patch_key(path, value)?) {
                return Err("duplicate binding in widget delta");
            }
        }
        Ok(())
    }
}

impl WidgetPatch {
    fn into_replacement(self) -> Result<(WidgetId, WidgetValue), &'static str> {
        let Self::Replace { path, value } = self;
        Ok((patch_key(&path, &value)?, value))
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WidgetAction {
    pub surface_id: WidgetId,
    pub action: WidgetId,
    pub value: Option<WidgetValue>,
}
