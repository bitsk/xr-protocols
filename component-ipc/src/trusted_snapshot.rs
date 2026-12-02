// SPDX-License-Identifier: GPL-3.0-or-later
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{fs::File, io, os::fd::AsRawFd};

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TrustedSnapshotRequest {
    pub surface_id: String,
}

/// The digest binds approval to one operation and the exact window identity.
/// WM does not accept the unapproved nonce as a receipt.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TrustedSnapshotPending {
    pub operation_sha256: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TrustedSnapshotApproval {
    pub operation_sha256: String,
    pub receipt: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TrustedSnapshotResult {
    pub operation_sha256: String,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub frame: u64,
}

impl TrustedSnapshotResult {
    pub fn verify_file(&self, file: &File) -> Result<()> {
        let flags = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFL) };
        let seals = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GET_SEALS) };
        if flags < 0 || seals < 0 {
            return Err(io::Error::last_os_error().into());
        }
        let required = libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL;
        ensure!(flags & libc::O_ACCMODE == libc::O_RDONLY && seals & required == required,
            "snapshot descriptor must be sealed and read-only");
        ensure!(self.width > 0 && self.height > 0 && self.frame > 0
            && self.width.checked_mul(4) == Some(self.stride)
            && file.metadata()?.len() == u64::from(self.stride) * u64::from(self.height),
            "snapshot descriptor dimensions do not match the response");
        Ok(())
    }
}
