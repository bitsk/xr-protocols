// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer-only spatial input. These samples carry no physical input authority.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    os::unix::fs::{FileTypeExt, MetadataExt},
    path::{Path, PathBuf},
};

pub const RATE: u64 = 800;
pub const TICK_NS: u64 = 1_000_000_000 / RATE;
pub const MAX_AGE_NS: u64 = 100_000_000;
pub const SESSION: &str = "xr-debug-replay";

/// Require the session selected at launch, never a caller-provided socket target.
pub fn session_dir(runtime: &Path, desktop: &Path) -> Result<PathBuf> {
    let dir = runtime.join(SESSION);
    ensure!(
        runtime.is_absolute() && desktop == dir.join("scene.sock"),
        "isolated replay desktop required"
    );
    ensure!(
        fs::canonicalize(&dir)? == dir,
        "replay path contains a link"
    );
    for path in [runtime, dir.as_path()] {
        let m = fs::symlink_metadata(path)?;
        ensure!(
            m.is_dir() && m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o077 == 0,
            "replay runtime must be private to the session user"
        );
    }
    Ok(dir)
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Head {
    pub position: [f32; 3],
    /// World-space yaw, then local pitch and roll in degrees.
    pub angles: [f32; 3],
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Hand {
    pub origin: [f32; 3],
    pub direction: [f32; 3],
    pub trigger: bool,
    pub grip: bool,
    pub menu: bool,
    pub stick: [f32; 2],
}
impl Default for Hand {
    fn default() -> Self {
        Self {
            origin: [0.; 3],
            direction: [0., 0., -1.],
            trigger: false,
            grip: false,
            menu: false,
            stick: [0.; 2],
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Controls {
    pub head: Head,
    pub hands: [Hand; 2],
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sample<T> {
    pub seq: u64,
    pub mono_ns: u64,
    pub value: T,
}
impl<T> Sample<T> {
    pub fn fresh(&self, now: u64) -> bool {
        self.seq != 0
            && now
                .checked_sub(self.mono_ns)
                .is_some_and(|age| age <= MAX_AGE_NS)
    }
}
impl Controls {
    pub fn valid(&self) -> bool {
        self.head.valid() && self.hands.iter().all(Hand::valid)
    }
}
impl Head {
    pub fn valid(&self) -> bool {
        self.position.iter().all(|p| p.abs() <= 25.) && self.angles.iter().all(|a| a.abs() <= 360.)
    }
    pub fn rotation(self) -> [f32; 4] {
        let [(y, cy), (p, cp), (r, cr)] = self.angles.map(|n| (n.to_radians() * 0.5).sin_cos());
        [
            cy * p * cr + y * cp * r,
            y * cp * cr - cy * p * r,
            cy * cp * r - y * p * cr,
            cy * cp * cr + y * p * r,
        ]
    }
}
impl Hand {
    pub fn valid(&self) -> bool {
        self.origin.iter().all(|x| x.abs() <= 25.)
            && (0.999..=1.001).contains(&self.direction.iter().map(|x| x * x).sum::<f32>())
            && self.stick.iter().all(|v| v.abs() <= 1.)
    }
}

fn stream_label(name: &str) -> serde_json::Value {
    serde_json::json!({"type":"IsolatedReplayEndpoint","stream":name,"authority":"virtual-only"})
}

/// Verify the kernel socket and its live receiver before writing any virtual input.
pub fn connect_private(dir: &Path, name: &str) -> Result<crate::SeqPacket> {
    ensure!(
        matches!(name, "tracking.sock" | "input.sock" | "control.sock"),
        "invalid replay socket"
    );
    let path = dir.join(name);
    let before = fs::symlink_metadata(&path)?;
    ensure!(
        before.file_type().is_socket()
            && before.uid() == unsafe { libc::geteuid() }
            && fs::canonicalize(&path)? == path,
        "private replay socket required"
    );
    let socket = crate::SeqPacket::connect(&path)?;
    let after = fs::symlink_metadata(&path)?;
    ensure!(
        (before.dev(), before.ino()) == (after.dev(), after.ino()),
        "replay endpoint changed"
    );
    let welcome = socket
        .recv(2500)?
        .ok_or_else(|| anyhow::anyhow!("replay endpoint did not identify itself"))?;
    ensure!(
        welcome.fds.is_empty() && welcome.message == stream_label(name),
        "wrong replay endpoint"
    );
    Ok(socket)
}

pub fn identify_control(socket: &crate::SeqPacket) -> Result<()> {
    socket.send_nowait(&stream_label("control.sock"))
}

/// A single session-user connection per stream. Freshness and sequence are
/// checked at this boundary. Dropping the owner removes only its socket inode.
pub struct Receiver<T> {
    path: PathBuf,
    label: serde_json::Value,
    inode: u64,
    listener: crate::SeqPacket,
    source: Option<crate::SeqPacket>,
    previous: Option<Sample<T>>,
}
impl<T: serde::de::DeserializeOwned + Copy> Receiver<T> {
    pub fn open(dir: &Path, name: &str) -> Result<Self> {
        ensure!(
            matches!(name, "tracking.sock" | "input.sock"),
            "invalid replay stream"
        );
        let path = dir.join(name);
        let listener = crate::SeqPacket::listen(&path)?;
        let inode = fs::metadata(&path)?.ino();
        Ok(Self {
            path,
            label: stream_label(name),
            inode,
            listener,
            source: None,
            previous: None,
        })
    }
    /// Wait off the scan/scene thread without spinning when no source exists.
    pub fn wait(&self, timeout_ms: i32) -> Result<bool> {
        self.source
            .as_ref()
            .unwrap_or(&self.listener)
            .ready(timeout_ms)
    }
    pub fn latest(&mut self, now: u64, valid: impl Fn(T) -> bool) -> Result<Option<&Sample<T>>> {
        if self.source.is_none() {
            if let Some(socket) = self.listener.accept()? {
                if socket.send_nowait(&self.label).is_ok() {
                    self.source = Some(socket);
                }
            }
        }
        if let Some(socket) = &self.source {
            // Limit the work even when a producer sends malformed packets continuously.
            for _ in 0..256 {
                let packet = match socket.recv(0) {
                    Ok(Some(p)) => p,
                    Ok(None) => break,
                    Err(_) => {
                        self.source = None;
                        self.previous = None;
                        break;
                    }
                };
                if !packet.fds.is_empty() {
                    continue;
                }
                if let Ok(sample) = serde_json::from_value::<Sample<T>>(packet.message)
                    && sample.fresh(now)
                    && valid(sample.value)
                    && self
                        .previous
                        .as_ref()
                        .is_none_or(|old| sample.seq > old.seq && sample.mono_ns >= old.mono_ns)
                {
                    self.previous = Some(sample);
                }
            }
        }
        Ok(self.previous.as_ref().filter(|s| s.fresh(now)))
    }
}
impl<T> Drop for Receiver<T> {
    fn drop(&mut self) {
        if fs::symlink_metadata(&self.path).is_ok_and(|m| m.ino() == self.inode) {
            let _ = fs::remove_file(&self.path);
        }
    }
}
