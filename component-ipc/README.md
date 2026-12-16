# XR component protocol SDK 1.0

`xr-component-ipc` is owned by Shell and consumed as a pinned source SDK by
Dock, system-ui and the Wayland service. `Node` in `src/lib.rs` defines primitive
fields; the Shell validates graph transactions atomically at a frame boundary.
Components negotiate local protocol major 2, minor 0.

The same-user `SOCK_SEQPACKET` endpoint defaults to
`$XDG_RUNTIME_DIR/xr-desktop/shell.sock`. Shell creates its directory as 0700
and socket as 0600, checks peer credentials, and rejects an existing socket.
All JSON metadata is bounded to 65536 bytes. All identity, generation,
revision, epoch, request and frame counters are decimal strings. Dimensions,
rectangles and bounded indices are JSON numbers. SHM commits carry one sealed FD. DMA-BUF packets carry up to four memory FDs
and two explicit synchronization FDs. All other messages carry zero FDs.

Use `Client::connect(path, endpoint, role, required)` with `core.v1` and the needed
capabilities. `welcome` contains negotiated capabilities, all connection
identities, `root_id` and `scene_revision`. `send(kind,payload,fds)` returns a
request ID; `recv(timeout_ms)` yields a `Packet` with the envelope and owned,
close-on-exec FDs. The client owns event dispatch and signal handling.

Endpoints address individual components. Hello major 2 negotiates a typed role
and its permitted capabilities. Shell chrome manages desktop UI, spatial
applets publish interactive scenes, and the surface provider owns window
buffers and focus acknowledgements. Cognitive agents can query coarse topology.
Roles and capability names are defined in the dependency-free xr-protocols crate.

The M0 contract is implemented by these messages:

- `scene.v1`: `SceneTransaction{base_revision,revision,operations}` contains
  flat `upsert_node` fields from `Node`, `remove_node{node_id}`, or
  `set_root_policy{policy,logical_size,size_m,position_m}`. Revisions advance
  by one; invalid transactions return `SceneRejected` without partial state.
  Component-local rectangles use logical pixels, +X right/+Y down. Scene
  roots are metres in +Y-up/-Z-front world coordinates. Policies are
  `world_locked` and `dock_lazy_follow`.
  With negotiated `scene.spatial-policy.v1`, an independent `spatial_panel`
  Group may set `spatial_policy` to either policy (default `world_locked`).
  All `dock_lazy_follow` roots and groups share one Shell-owned rigid anchor,
  including across component processes. Capturing any followed node freezes
  the whole taskbar until release/Cancel. Unrelated panels remain world locked.
- `scene.horizon-spawn.v1`: an independent spatial Group may opt into
  `spatial_policy=head_horizon_spawn` in addition to `scene.spatial-policy.v1`.
  Its `position_m` describes an offset from the design eye `[0,1.6,0]`.
  Shell samples current valid stereo eye height and horizon-projected head yaw,
  computes a user-facing pitch/yaw, and freezes that frame once while the Group
  exists. Removal drops the anchor; re-adding or recentering samples a new one.
  Rendering and ray hits use that same frozen frame. No new group is shown
  until a valid pose is available. This policy does not apply to scene roots.
- `snapshot.v1`: `GetSnapshot`, `Snapshot`, `StateChanged`; the Shell publishes
  windows, active workspace, acknowledged focus epoch, component scene
  revisions and bounded system/clipboard summaries. A revision gap requires
  another snapshot. Node trees are not replicated in these broadcasts.
  Only the window service sends `WindowState` and `WindowRemoved`.
- `scene.semantic-tap.v1`: `SubscribeSemanticScene {}` returns one
  `SemanticScene`, followed by change-driven events at up to 5 Hz on the same
  connection. It carries only active-workspace semantic metadata, the active
  theme, negotiated viewing aperture and available ray hits. No images,
  clipboard contents or file descriptors travel on this subscription.
- `scene.cognitive-transaction.v1`: `GetCognitiveView {}` returns the usable
  horizontal aperture in degrees or null. `CognitiveTransaction` applies
  spherical window placements and an optional Aether theme atomically after
  checking live surface identity and display bounds. `SpatialUndo {}` restores
  both parts in the same desktop frame. Success is `CognitiveApplied`.
- `scene.cognitive-widget.v1`: `CognitiveWidgetSurface` declares a typed native
  widget tree and its data bindings. `CognitiveWidgetDelta` atomically changes
  the existing data keys without changing their types. `CognitiveGhost` previews
  a layout of mapped windows. The compositor sends `CognitiveWidgetAction`
  after resolving an interactive release. Widget surfaces belong to their
  originating socket and expire on timeout or disconnect.

- `aether.v1`: Shell chrome requests `GetAetherTheme {}` and
  `GetAetherPresets {}` for the active theme and supported preset list.
  `SetAetherPreset` takes an official preset ID. The WM emits
  `AetherThemeChanged` with the active typed theme after a committed change.
- `input.v1`: `InputEvent` includes target node, local coordinates, phase,
  action, interaction/capture IDs, pointer/source, monotonic nanoseconds and
  focus epoch. Capture belongs to Shell, survives leaving a hot region, and
  ends on release or `Cancel`. Clients match press/release and Cancel using
  the Kit state machine; an arbitrary release is never an activation.
- `focus.v1`: Shell sends `FocusChanged`; only an acknowledged `FocusApplied`
  permits `SurfaceInput`. Evdev keycodes and Linux BTN codes are explicit;
  the Wayland owner creates serials and performs xkb conversion.
- `shm.damage.v1` carries registered surface, buffer, frame and commit IDs, dimensions,
  pixel format, alpha mode, colour space and buffer-pixel damage rectangles in
  `[x,y,width,height]` order. FD 0 contains the concatenated rows of these rectangles
  with no padding. Its sealed length equals the sum of the dirty areas times four.
  A new buffer shape requires a full first rectangle. Empty damage preserves the last
  content. The compositor acknowledges sealed snapshots with `BufferRelease`.
- `dmabuf.syncobj.v1` supplies `dmabuf_feedback` in the provider's Welcome.
  It identifies the render device by Linux dev_t and lists tested fourcc,
  modifier and memory-plane counts. `DmabufImport` submits an image for a real
  device import and receives `DmabufImportResult` before Wayland buffer creation.
  Each image carries dimensions, fourcc, modifier and ordered planes with explicit
  index, FD index, stride and offset. Multiple planes can use the same FD slot.
  `DmabufBufferCommit` appends acquire and release DRM timeline object FDs to
  the memory FD table and specifies the point for each. The renderer waits before
  sampling and transfers completion of its final use to the release point.
  The window service owns the Wayland buffer through this transfer.

The implementation also defines these explicit extensions:

- On a narrow binocular field, a horizontal controller page gesture or
  `WindowIntent{"intent":"orbit","direction":"next"}` selects the next live
  window. Use `previous` to rotate in reverse. From 44 degrees up to 60
  degrees the edges also accept ray clicks. Below 44 degrees only the active
  window is shown. At 60 degrees the normal desktop placements return.
- A shell chrome or spatial applet can submit a single spatial transaction using
  `WindowIntent{"intent":"layout","windows":[...]}`. Each entry names a live
  `window_server_generation` and `surface_id` and supplies `position_m`.
  Duplicate, grabbed or unknown surfaces reject the entire request. The existing
  `move` intent records a one-window transaction. `WindowIntent{"intent":"undo"}`
  restores the previous placements together, including interrupted animations.
  Grabbing or removing a member retires its transactions.
- `window.v1`: `WindowIntent{intent:launch|focus|close|resize|move,...}` uses
  installed desktop IDs or existing surface keys, never shell commands.
  Launch/resize/close go to the window service. Its `RequestResult` echoes
  `origin_component_id` and `origin_request_id`; success means the operation
  was accepted by that service, not that an application or physical display
  has passed acceptance. Window/task state still comes from actual surfaces.
- `window.v1`: `ApplicationFeedback{app_id,kind:hover|context}` returns
  `RequestResult{routed}`. Only the acknowledged focused application's latest
  controller pointer can receive it; mouse, optical hands, stale pointers and
  focus changes cannot replay controller feedback. Shell coalesces one pending
  pulse per source, expires it after 100ms, and owns the OpenXR haptic action.
  Clients use the installed `xr-shellctl` interface without accessing hardware.
- `workspace.v1`: `WorkspaceIntent{workspace:0..3}` changes Shell visibility
  and focus; `WorkspaceApplied` and snapshots return authoritative state.
- `system.v1`: `SystemState` is published by the system adapter. `KeyIntent`
  and `TextCommit` route only to acknowledged surface focus. `InputAccepted`
  is returned after a successful window-service result, not after queueing.
- `clipboard.v1`: `ClipboardSet{mime_type,text}`, actual `ClipboardChanged`
  and `GetClipboard`. UTF-8 text is bounded to 60000 bytes. Snapshot preview
  is never a replacement for full selection data.
- `debug.v1` is offered only with Shell `--debug-input`. `GetScene` pages at
  most 16 nodes for one component. `DebugInput` supports explicit local
  pointer/ray/key/text parameters and cancellation. This is a developer
  input channel; it does not manufacture tracked OpenXR poses.

Both scene clients and surfaces are generation-owned. Disconnect removes
owned resources, capture and state; ordinary process reconnect cannot inherit
old IDs. `SessionEnding` precedes normal Shell socket closure. Components
handle it as normal shutdown; unannounced disconnection is a failure.

The renderer caches rasterized glyphs and icons. Vulkan samples window DMA-BUFs
or the retained SHM texture and renders the scene into the two eye swapchains.

- `taskbar.v1`: System UI sends `TaskbarIntent{mode:fixed|follow}` and receives
  `TaskbarApplied{mode}`. The Shell starts fixed, freezes its current rigid
  taskbar pose on fixed, and smoothly resumes shared following on follow.
  Snapshots expose `taskbar_mode`; System UI persists acknowledged choices
  and restores them at startup. Independent world-locked panels stay fixed.

- `scene.spherical-placement.v1` adds `yaw_deg`, `pitch_deg`, `distance_m` and
  `user_facing_billboard` to horizon-spawn Groups. Distances are 0.6–4 m;
  panel centres use yaw ±35° and pitch −25°..+10°. Shell resolves one frozen
  frame from a valid binocular midpoint and its horizontal heading. Older
  horizon offsets remain supported. Kit's `Widget::horizon_panel` emits the
  explicit form; clients must negotiate both horizon and spherical capabilities.
- Controller rays have independent pointer IDs 2/3, hover and capture slots.
  Two hands can grab one window to scale it; the legacy Wayland seat retains a
  single application pointer-button owner. Cancelling one spatial pointer does
  not release another pointer's capture. In debug sessions, ray parameters may
  specify `source=debug_ray:left|debug_ray:right|mouse` and a bounded
  `depth_delta_m`. These are developer parameters, not tracked controller proof.

Spatial backgrounds, rounded geometry, slider tracks, optical lighting and
hover/press appearance are evaluated by Vulkan. The shell caches rasterized glyph/icon tiles and
application snapshots; hover/press alone reuse the same bitmap. Opaque pixel
cores establish depth before sorted translucent UI. Both eyes are recorded in
one batch, with one completion wait before XR release. Per-frame resource rings,
order-independent transparency and native composition-layer promotion remain
separate work.

A top-level `head_horizon_spawn` spatial Group can use an `action_id` with
the SDK prefix `PANEL_WINDOW_CONTROLS` followed by its component panel name.
Shell draws the standard window grab capsule, left and right resize handles,
and the More menu with curve and close actions. Grip can grab anywhere on the
panel. Two grabs and corner drags scale the panel uniformly without changing
its logical layout. Shell owns pose, size, curve and capture, and routes no
client input for those gestures. The close action sends the owning component
`ComponentCommand {panel, intent: "hide"}`. The frame survives scene refreshes
while the Group is present and resets on removal or recenter.

### Managed spatial navigation

`Welcome.host_keyboard_pointer` reports an attached host input seat. Combine it
with the available controller and system services, without inferring a device
model or layout from the CPU architecture.

A visible, enabled head-horizon root with the panel control action publishes
`navigation` in its scene transaction. Its `layer` is `task`, `quick`, `popover`,
`keyboard` or `notice`. The `path` holds up to eight stable child page IDs and
`modal` marks one in-place confirmation. Keep the root ID, action, logical and
physical sizes fixed until the task closes. Never put secrets or user text in IDs.
Only ShellChrome owns quick panels and only system_ui owns the keyboard.

HyperSpace sends `ComponentCommand` with the panel, intent and committed route.
A child or confirmation receives `back`, a root receives `hide`. Check
`PanelRoute::accepts` before changing pages so a delayed event cannot pop the
next page. Notices never consume Back. Surface focus and trusted approval remain
under the compositor's control.

For a spatial applet, the first committed managed task is its mapped window.
The WM sends `AppletMapped` on `window.v1` to the surface provider with the
endpoint as `app_id` and the peer credential `pid`. Complete only a pending
launch with that desktop basename and child PID. A repeated launch of a
mapped task selects its existing panel.
