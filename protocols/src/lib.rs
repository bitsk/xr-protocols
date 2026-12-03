// SPDX-License-Identifier: GPL-3.0-or-later
/// A horizon-spawned panel Group can opt into Shell window controls.
/// The action suffix is the panel name used by ComponentCommand (hide).
pub const PANEL_WINDOW_CONTROLS: &str = "shell:window-controls:";

/// Four memory objects and one descriptor for each explicit synchronization timeline.
pub const MAX_PACKET_FDS: usize = 6;
pub const MAX_METADATA: usize = 65536;
pub const VERSION: &str = "xr-desktop/2.0";
pub const CAPABILITIES: &[&str] = &[
    "core.v1",
    "topology.v1",
    "scene.v1",
    "scene.spatial-policy.v1",
    "scene.horizon-spawn.v1",
    "scene.spherical-placement.v1",
    "taskbar.v1",
    "snapshot.v1",
    "input.v1",
    "shm.damage.v1",
    "dmabuf.syncobj.v1",
    "focus.v1",
    "window.v1",
    "workspace.v1",
    "system.v1",
    "clipboard.v1",
    "scene.semantic-tap.v1",
    "scene.cognitive-transaction.v1",
    "scene.cognitive-widget.v1",
    "trusted-snapshot.v1",
    "companion.v1",
    "aether.v1",
    "settings.v1",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    ShellChrome,
    SpatialApplet,
    SurfaceProvider,
    CognitiveAgent,
    /// Assigned to the compositor-owned confirmation panel. No public Hello can request it.
    ProtectedPanelShell,
}

impl Role {
    pub const fn name(self) -> &'static str {
        match self {
            Self::ShellChrome => "shell_chrome",
            Self::SpatialApplet => "spatial_applet",
            Self::SurfaceProvider => "surface_provider",
            Self::CognitiveAgent => "cognitive_agent",
            Self::ProtectedPanelShell => "xr-panel-shell",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [
            Self::ShellChrome,
            Self::SpatialApplet,
            Self::SurfaceProvider,
            Self::CognitiveAgent,
        ]
        .into_iter()
        .find(|role| role.name() == name)
    }

    pub fn offers(self, capability: &str) -> bool {
        match self {
            Self::CognitiveAgent => matches!(
                capability,
                "core.v1"
                    | "topology.v1"
                    | "scene.semantic-tap.v1"
                    | "scene.cognitive-transaction.v1"
                    | "scene.cognitive-widget.v1"
                    | "trusted-snapshot.v1"
                    | "companion.v1"
            ),
            Self::SpatialApplet => matches!(
                capability,
                "core.v1"
                    | "scene.v1"
                    | "scene.spatial-policy.v1"
                    | "scene.horizon-spawn.v1"
                    | "scene.spherical-placement.v1"
                    | "input.v1"
                    | "window.v1"
            ),
            Self::SurfaceProvider => matches!(
                capability,
                "core.v1"
                    | "snapshot.v1"
                    | "window.v1"
                    | "focus.v1"
                    | "shm.damage.v1"
                    | "dmabuf.syncobj.v1"
                    | "clipboard.v1"
            ),
            Self::ShellChrome => capability != "trusted-snapshot.v1",
            Self::ProtectedPanelShell => false,
        }
    }
}
pub fn message_capability(kind: &str) -> &'static str {
    match kind {
        "TrustedSnapshotRequest" | "TrustedSnapshotPending" | "TrustedSnapshotApproved"
        | "TrustedSnapshotCollect" | "TrustedSnapshotResult" | "TrustedSnapshotCancelled" => {
            "trusted-snapshot.v1"
        }
        "CompanionSkin" | "CompanionPresence" | "CompanionApplied" => "companion.v1",
        "GetSpatialSettings" | "SpatialSettings" | "ApplySavedAether" | "SetSnapshotAccess"
        | "SetCompanionConvergence" => "settings.v1",
        "GetTopology" | "Topology" => "topology.v1",
        "SubscribeSemanticScene" | "SemanticScene" => "scene.semantic-tap.v1",
        "CognitiveWidgetSurface" | "CognitiveWidgetDelta" | "CognitiveWidgetApplied" | "CognitiveWidgetAction" | "CognitiveGhost" => {
            "scene.cognitive-widget.v1"
        }
        "CognitiveTransaction"
        | "SpatialUndo"
        | "CognitiveApplied"
        | "GetCognitiveView"
        | "CognitiveView" => "scene.cognitive-transaction.v1",
        "GetAetherTheme" | "AetherTheme" | "AetherThemeChanged" | "AetherColorScheme" | "GetAetherPresets"
        | "AetherPresets" | "SetAetherPreset" => "aether.v1",
        "GetSnapshot" | "Snapshot" | "StateChanged" | "WindowState" | "WindowRemoved"
        | "WindowAccepted" => "snapshot.v1",
        "GetScene" | "ScenePage" | "GetLayout" | "LayoutPage" | "DebugInput" => "debug.v1",
        "SceneTransaction" | "SceneApplied" | "SceneRejected" => "scene.v1",
        "InputEvent" => "input.v1",
        "ShmBufferCommit" | "BufferRelease" => "shm.damage.v1",
        "DmabufImport" | "DmabufImportResult" | "DmabufBufferCommit" => "dmabuf.syncobj.v1",
        "FocusChanged" | "FocusApplied" | "SurfaceInput" | "SurfaceInputCancelled" => "focus.v1",
        "WindowIntent" | "RequestResult" | "ApplicationFeedback" | "SpatialAppletReady" => {
            "window.v1"
        }
        "TaskbarIntent" | "TaskbarApplied" => "taskbar.v1",
        "ComponentIntent" | "ComponentCommand" | "SystemState" | "TextCommit" | "KeyIntent" => {
            "system.v1"
        }
        "WorkspaceIntent" | "WorkspaceApplied" => "workspace.v1",
        "ClipboardSet" | "ClipboardChanged" | "GetClipboard" => "clipboard.v1",
        // Error, SessionEnding and Cancel remain core control messages. In
        // particular, withdrawing a capture must not depend on optional input.
        _ => "core.v1",
    }
}
