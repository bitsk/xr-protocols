# xr-protocols

Canonical 1.0 protocol, IPC and shared native spatial application SDK repository for openKylin XR 1.0 (Project Lumen).

Split out from legacy `xr-shell` (`protocols`, `component-ipc`) and `xr-files` (`xr-app-sdk`) to eliminate cross-repository directory coupling.

## Workspace Members

- `protocols` (`xr-protocols`): capability-based component roles (`shell_chrome`, `spatial_applet`, `surface_provider`, `cognitive_agent`) and protocol definitions.
- `component-ipc` (`xr-component-ipc`): versioned local Unix socket IPC and DMA-BUF/SHM frame transport descriptors.
- `app-sdk` (`xr-app-sdk`): shared pure-Rust glyph rasterization, SIMD picking, radial geometry and `xr-app-control.v1` (`.ctl`) control protocol.
