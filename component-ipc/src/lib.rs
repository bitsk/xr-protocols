// SPDX-License-Identifier: GPL-3.0-or-later
//! Local, same-user, bounded JSON datagrams with SCM_RIGHTS snapshot transport.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io, mem,
    os::{
        fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd},
        unix::ffi::OsStrExt,
    },
    path::Path,
};

mod aether;
pub use aether::*;
mod cognitive;
pub use cognitive::*;
mod widgets;
pub use widgets::*;
pub mod contrast;
pub mod debug_replay;
mod dmabuf;
pub use dmabuf::*;
mod trusted_snapshot;
pub use trusted_snapshot::*;
use xr_protocols::{CAPABILITIES, MAX_METADATA, MAX_PACKET_FDS, Role};

pub struct Packet {
    pub message: Value,
    pub fds: Vec<OwnedFd>,
}
pub struct SeqPacket {
    fd: OwnedFd,
}
impl SeqPacket {
    pub fn from_connected_fd(fd: OwnedFd) -> Result<Self> {
        let mut kind: libc::c_int = 0;
        let mut len = mem::size_of_val(&kind) as libc::socklen_t;
        if unsafe { libc::getsockopt(
            fd.as_raw_fd(), libc::SOL_SOCKET, libc::SO_TYPE, (&mut kind as *mut libc::c_int).cast(), &mut len,
        ) } < 0 {
            return Err(io::Error::last_os_error()).context("read descriptor socket type");
        }
        ensure!(kind == libc::SOCK_SEQPACKET, "expected a Unix seqpacket descriptor");
        let socket = Self { fd };
        ensure!(socket.peer_uid()? == unsafe { libc::geteuid() }, "component peer has different uid");
        Ok(socket)
    }

    fn address(path: &Path) -> Result<(libc::sockaddr_un, libc::socklen_t)> {
        let name = path.as_os_str().as_bytes();
        let mut addr: libc::sockaddr_un = unsafe { mem::zeroed() };
        ensure!(
            !name.is_empty() && name.len() < addr.sun_path.len() && !name.contains(&0),
            "invalid socket path"
        );
        addr.sun_family = libc::AF_UNIX as _;
        for (out, b) in addr.sun_path.iter_mut().zip(name) {
            *out = *b as _;
        }
        Ok((
            addr,
            (mem::size_of::<libc::sa_family_t>() + name.len() + 1) as _,
        ))
    }
    fn new() -> Result<Self> {
        let fd =
            unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC, 0) };
        if fd < 0 {
            return Err(io::Error::last_os_error().into());
        }
        Ok(Self {
            fd: unsafe { OwnedFd::from_raw_fd(fd) },
        })
    }
    pub fn connect(path: &Path) -> Result<Self> {
        let socket = Self::new()?;
        let (addr, len) = Self::address(path)?;
        if unsafe { libc::connect(socket.fd.as_raw_fd(), &addr as *const _ as *const _, len) } < 0 {
            return Err(io::Error::last_os_error()).context("connect component socket");
        }
        ensure!(
            socket.peer_uid()? == unsafe { libc::geteuid() },
            "component peer has different uid"
        );
        Ok(socket)
    }
    pub fn listen(path: &Path) -> Result<Self> {
        let socket = Self::new()?;
        let (addr, len) = Self::address(path)?;
        if unsafe { libc::bind(socket.fd.as_raw_fd(), &addr as *const _ as *const _, len) } < 0 {
            return Err(io::Error::last_os_error())
                .context("bind component socket (existing sockets are never removed)");
        }
        if unsafe { libc::listen(socket.fd.as_raw_fd(), 16) } < 0 {
            return Err(io::Error::last_os_error().into());
        }
        Ok(socket)
    }
    pub fn accept(&self) -> Result<Option<Self>> {
        self.accept_for_uid(unsafe { libc::geteuid() })
    }

    fn accept_for_uid(&self, owner: u32) -> Result<Option<Self>> {
        if !self.ready(0)? {
            return Ok(None);
        }
        let fd = unsafe {
            libc::accept4(
                self.fd.as_raw_fd(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                libc::SOCK_CLOEXEC,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error().into());
        }
        let socket = Self {
            fd: unsafe { OwnedFd::from_raw_fd(fd) },
        };
        // A failed credential check is local to this accepted socket. Drop it before Hello.
        if socket.peer_uid().ok() != Some(owner) {
            return Ok(None);
        }
        Ok(Some(socket))
    }
    pub fn peer_uid(&self) -> Result<u32> {
        Ok(self.peer_credentials()?.uid)
    }
    pub fn peer_pid(&self) -> Result<libc::pid_t> {
        Ok(self.peer_credentials()?.pid)
    }
    fn peer_credentials(&self) -> Result<libc::ucred> {
        let mut cred: libc::ucred = unsafe { mem::zeroed() };
        let mut len = mem::size_of_val(&cred) as libc::socklen_t;
        if unsafe {
            libc::getsockopt(
                self.fd.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                &mut cred as *mut _ as *mut _,
                &mut len,
            )
        } < 0
        {
            return Err(io::Error::last_os_error().into());
        }
        Ok(cred)
    }
    pub fn ready(&self, timeout_ms: i32) -> Result<bool> {
        let mut fd = libc::pollfd {
            fd: self.fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let n = unsafe { libc::poll(&mut fd, 1, timeout_ms) };
        if n < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                return Ok(false);
            }
            return Err(e.into());
        }
        Ok(n > 0)
    }
    pub fn send(&self, message: &Value, fds: &[BorrowedFd<'_>]) -> Result<()> {
        self.send_packet(message, fds, false)
    }
    pub fn send_nowait(&self, message: &Value) -> Result<()> {
        self.send_packet(message, &[], true)
    }
    pub fn send_fds_nowait(&self, message: &Value, fds: &[BorrowedFd<'_>]) -> Result<()> {
        self.send_packet(message, fds, true)
    }
    fn send_packet(&self, message: &Value, fds: &[BorrowedFd<'_>], nowait: bool) -> Result<()> {
        let data = serde_json::to_vec(message)?;
        ensure!(
            data.len() <= MAX_METADATA && fds.len() <= MAX_PACKET_FDS,
            "packet exceeds limits"
        );
        let mut iov = libc::iovec {
            iov_base: data.as_ptr() as *mut _,
            iov_len: data.len(),
        };
        let mut hdr: libc::msghdr = unsafe { mem::zeroed() };
        hdr.msg_iov = &mut iov;
        hdr.msg_iovlen = 1;
        let mut control = [0usize; 16];
        if !fds.is_empty() {
            unsafe {
                hdr.msg_control = control.as_mut_ptr() as *mut _;
                hdr.msg_controllen =
                    libc::CMSG_SPACE((fds.len() * mem::size_of::<i32>()) as _) as _;
                let c = libc::CMSG_FIRSTHDR(&hdr);
                (*c).cmsg_level = libc::SOL_SOCKET;
                (*c).cmsg_type = libc::SCM_RIGHTS;
                (*c).cmsg_len = libc::CMSG_LEN((fds.len() * mem::size_of::<i32>()) as _) as _;
                for (index, fd) in fds.iter().enumerate() {
                    std::ptr::write_unaligned(
                        (libc::CMSG_DATA(c) as *mut i32).add(index),
                        fd.as_raw_fd(),
                    );
                }
            }
        }
        if !nowait {
            // Bound a stalled peer without making the render loop wait indefinitely.
            let timeout = libc::timeval {
                tv_sec: 0,
                tv_usec: 20000,
            };
            let configured = unsafe {
                libc::setsockopt(
                    self.fd.as_raw_fd(),
                    libc::SOL_SOCKET,
                    libc::SO_SNDTIMEO,
                    &timeout as *const _ as *const _,
                    mem::size_of_val(&timeout) as _,
                )
            };
            if configured < 0 {
                return Err(io::Error::last_os_error().into());
            }
        }
        let flags = libc::MSG_NOSIGNAL | if nowait { libc::MSG_DONTWAIT } else { 0 };
        let n = unsafe { libc::sendmsg(self.fd.as_raw_fd(), &hdr, flags) };
        if n < 0 {
            return Err(io::Error::last_os_error().into());
        }
        ensure!(n as usize == data.len(), "short datagram");
        Ok(())
    }
    pub fn recv(&self, timeout_ms: i32) -> Result<Option<Packet>> {
        if !self.ready(timeout_ms)? {
            return Ok(None);
        }
        let mut data = vec![0u8; MAX_METADATA];
        let mut control = [0usize; 16];
        let mut iov = libc::iovec {
            iov_base: data.as_mut_ptr() as *mut _,
            iov_len: data.len(),
        };
        let mut hdr: libc::msghdr = unsafe { mem::zeroed() };
        hdr.msg_iov = &mut iov;
        hdr.msg_iovlen = 1;
        hdr.msg_control = control.as_mut_ptr() as *mut _;
        hdr.msg_controllen = mem::size_of_val(&control);
        let n = unsafe { libc::recvmsg(self.fd.as_raw_fd(), &mut hdr, libc::MSG_CMSG_CLOEXEC) };
        if n < 0 {
            return Err(io::Error::last_os_error().into());
        }
        let mut fds = Vec::new();
        unsafe {
            let mut c = libc::CMSG_FIRSTHDR(&hdr);
            while !c.is_null() {
                if (*c).cmsg_level == libc::SOL_SOCKET && (*c).cmsg_type == libc::SCM_RIGHTS {
                    let bytes = (*c).cmsg_len.saturating_sub(libc::CMSG_LEN(0) as usize);
                    for i in 0..bytes / mem::size_of::<i32>() {
                        let fd =
                            std::ptr::read_unaligned((libc::CMSG_DATA(c) as *const i32).add(i));
                        fds.push(OwnedFd::from_raw_fd(fd));
                    }
                }
                c = libc::CMSG_NXTHDR(&hdr, c);
            }
        }
        ensure!(n > 0, "component disconnected");
        ensure!(
            hdr.msg_flags & (libc::MSG_TRUNC | libc::MSG_CTRUNC) == 0
                && fds.len() <= MAX_PACKET_FDS,
            "truncated packet or excessive FDs"
        );
        Ok(Some(Packet {
            message: serde_json::from_slice(&data[..n as usize])?,
            fds,
        }))
    }
}
pub struct Client {
    socket: SeqPacket,
    pub welcome: Value,
    next_request: u64,
}
impl AsFd for Client {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.socket.fd.as_fd()
    }
}

impl Client {
    pub fn connect(path: &Path, endpoint: &str, role: Role, required: &[&str]) -> Result<Self> {
        Self::connect_capabilities(path, endpoint, role, required, CAPABILITIES)
    }
    pub fn connect_capabilities(
        path: &Path,
        endpoint: &str,
        role: Role,
        required: &[&str],
        optional: &[&str],
    ) -> Result<Self> {
        let socket = SeqPacket::connect(path)?;
        socket.send(&json!({"type":"Hello","request_id":"1","payload":{"protocol_major":2,"protocol_minor":0,"endpoint":endpoint,"role":role.name(),"required_capabilities":required,"optional_capabilities":optional}}),&[])?;
        let packet = socket
            .recv(5000)?
            .context("component handshake timed out")?;
        ensure!(
            packet.fds.is_empty() && packet.message["type"] == "Welcome",
            "handshake rejected: {}",
            packet.message
        );
        Ok(Self {
            socket,
            welcome: packet.message["payload"].clone(),
            next_request: 2,
        })
    }
    pub fn send(&mut self, kind: &str, payload: Value, fds: &[BorrowedFd<'_>]) -> Result<String> {
        let id = self.next_request.to_string();
        self.next_request += 1;
        self.socket.send(&json!({"type":kind,"request_id":id,"session_generation":self.welcome["session_generation"],"component_id":self.welcome["component_id"],"component_generation":self.welcome["component_generation"],"payload":payload}),fds)?;
        Ok(id)
    }
    pub fn recv(&self, timeout_ms: i32) -> Result<Option<Packet>> {
        self.socket.recv(timeout_ms)
    }
}

pub use xr_protocols::PANEL_WINDOW_CONTROLS;

/// Typed owner-local navigation, published atomically with its root surface.
/// Paths contain page identifiers only, never labels, account data or text input.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelLayer {
    Task,
    Quick,
    Popover,
    Keyboard,
    Notice,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelRoute {
    pub layer: PanelLayer,
    pub path: Vec<String>,
    pub modal: bool,
}

impl PanelRoute {
    pub fn new(layer: PanelLayer, path: &[&str], modal: bool) -> Self {
        Self { layer, path: path.iter().map(|s| (*s).into()).collect(), modal }
    }

    /// A delayed Back for a page which has already changed must never pop its parent.
    pub fn accepts(&self, command: &Value) -> bool {
        command.get("route").is_none_or(|route| *route == json!(self))
    }
}

/// All rectangles are component-local logical pixels, +X right and +Y down.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Node {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub navigation: Option<PanelRoute>,
    pub node_id: String,
    #[serde(default = "root_id")]
    pub parent_id: String,
    pub kind: String,
    #[serde(default)]
    pub spatial_panel: bool,
    /// Independent panels are world locked unless explicitly opted into the shared taskbar anchor.
    #[serde(default = "world_locked")]
    pub spatial_policy: String,
    #[serde(default)]
    pub logical_size: [f32; 2],
    #[serde(default)]
    pub position_m: [f32; 3],
    #[serde(default)]
    pub size_m: [f32; 2],
    #[serde(default)]
    pub rotation_degrees: [f32; 3],
    #[serde(default)]
    pub yaw_deg: f32,
    #[serde(default)]
    pub pitch_deg: f32,
    #[serde(default)]
    pub distance_m: Option<f32>,
    #[serde(default)]
    pub user_facing_billboard: bool,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub rect: [f32; 4],
    #[serde(default)]
    pub surface_id: String,
    #[serde(default)]
    pub window_server_generation: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub icon_id: String,
    #[serde(default)]
    pub action_id: String,
    #[serde(default = "default_style")]
    pub style_id: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub value: f32,
    #[serde(default)]
    pub min: f32,
    #[serde(default = "one")]
    pub max: f32,
}
fn world_locked() -> String {
    "world_locked".into()
}
fn root_id() -> String {
    "root".into()
}
fn default_style() -> String {
    "ukui.default".into()
}
fn yes() -> bool {
    true
}
fn one() -> f32 {
    1.0
}

/// Pack each validated damage rectangle in wire order, excluding row padding.
///
/// # Safety
/// Each rectangle must be inside the source mapping with the given stride.
/// The kernel reads the client's concurrently writable pages through writev.
pub unsafe fn sealed_snapshot(
    source: *const u8,
    stride: usize,
    rectangles: &[[i32; 4]],
) -> Result<OwnedFd> {
    let fd = unsafe {
        libc::memfd_create(
            c"xr-shm-snapshot".as_ptr(),
            libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error().into());
    }
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    // Pass raw addresses to the kernel: shared client pixels cannot be borrowed
    // as an immutable Rust slice. Tight buffers use one span; for padded rows
    // the iovecs skip client padding, including after a short write.
    for &[x, y, width, height] in rectangles {
        let row_bytes = width as usize * 4;
        let length = row_bytes * height as usize;
        let start = unsafe { source.add(y as usize * stride + x as usize * 4) };
        let mut copied = 0;
        while copied < length {
            let mut spans = [libc::iovec {
                iov_base: std::ptr::null_mut(),
                iov_len: 0,
            }; 64];
            let mut cursor = copied;
            let mut count = 0;
            while cursor < length && count < spans.len() {
                let column = cursor % row_bytes;
                let n = if stride == row_bytes {
                    length - cursor
                } else {
                    row_bytes - column
                };
                let offset = (cursor / row_bytes) * stride + column;
                spans[count] = libc::iovec {
                    iov_base: unsafe { start.add(offset) }.cast_mut().cast(),
                    iov_len: n,
                };
                count += 1;
                cursor += n;
            }
            let n = unsafe { libc::writev(fd.as_raw_fd(), spans.as_ptr(), count as _) };
            if n < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error.into());
            }
            ensure!(n > 0, "short snapshot write");
            copied += n as usize;
        }
    }
    let seals = libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL;
    if unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_ADD_SEALS, seals) } < 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(fd)
}

#[cfg(test)]
mod listener_tests {
    use super::*;

    #[test]
    fn refusing_a_peer_leaves_the_listener_available() {
        let path = std::env::temp_dir().join(format!("xr-accept-{}.sock", std::process::id()));
        let listener = SeqPacket::listen(&path).unwrap();
        let _first = SeqPacket::connect(&path).unwrap();
        let uid = unsafe { libc::geteuid() };
        assert!(listener.accept_for_uid(uid.wrapping_add(1)).unwrap().is_none());
        let _second = SeqPacket::connect(&path).unwrap();
        assert_eq!(listener.accept().unwrap().unwrap().peer_uid().unwrap(), uid);
        std::fs::remove_file(path).unwrap();
    }
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;
    use std::{fs::File, os::unix::fs::FileExt};

    #[test]
    fn sparse_snapshot_packs_only_the_specified_row_spans() {
        let pixels: Vec<_> = (0u8..96).collect();
        let fd =
            unsafe { sealed_snapshot(pixels.as_ptr(), 24, &[[2, 0, 2, 2], [0, 3, 1, 1]]) }.unwrap();
        let file = File::from(fd);
        assert_eq!(file.metadata().unwrap().len(), 20);
        let mut packed = [0; 20];
        file.read_exact_at(&mut packed, 0).unwrap();
        assert_eq!(&packed[..8], &pixels[8..16]);
        assert_eq!(&packed[8..16], &pixels[32..40]);
        assert_eq!(&packed[16..], &pixels[72..76]);
    }

    #[test]
    fn snapshots_pack_visible_rows_and_remain_immutable_after_release() {
        for (stride, rows) in [(20, 1), (20, 130), (28, 130)] {
            let (row_bytes, offset) = (20, 7);
            let mut pool = vec![0xff; offset + (rows - 1) * stride + row_bytes];
            let mut expected = Vec::new();
            for y in 0..rows {
                let start = offset + y * stride;
                let row = &mut pool[start..start + row_bytes];
                for (x, byte) in row.iter_mut().enumerate() {
                    *byte = (x + y) as u8;
                }
                expected.extend_from_slice(row);
            }
            let fd = unsafe {
                sealed_snapshot(
                    pool.as_ptr().add(offset),
                    stride,
                    &[[0, 0, (row_bytes / 4) as i32, rows as i32]],
                )
            }
            .unwrap();
            pool.fill(0);
            let file = File::from(fd);
            assert_eq!(file.metadata().unwrap().len(), expected.len() as u64);
            let mut snapshot = vec![0; expected.len()];
            file.read_exact_at(&mut snapshot, 0).unwrap();
            assert_eq!(snapshot, expected);
            let seals =
                libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL;
            assert_eq!(
                unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GET_SEALS) },
                seals
            );
        }
    }
}
