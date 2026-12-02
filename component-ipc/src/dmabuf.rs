// SPDX-License-Identifier: GPL-3.0-or-later
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::os::fd::OwnedFd;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmabufFormat {
    pub fourcc: u32,
    pub modifier: u64,
    pub memory_planes: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DmabufFeedback {
    pub render_device: u64,
    pub formats: Vec<DmabufFormat>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct DmabufPlane {
    pub index: u32,
    pub fd_index: usize,
    pub stride: u32,
    pub offset: u32,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct TimelinePoint {
    pub fd_index: usize,
    pub point: u64,
}

#[derive(Debug, Deserialize)]
pub struct DmabufImage {
    #[serde(rename = "width_px")]
    pub width: u32,
    #[serde(rename = "height_px")]
    pub height: u32,
    pub fourcc: u32,
    pub modifier: u64,
    pub planes: Vec<DmabufPlane>,
    #[serde(skip)]
    pub fds: Vec<OwnedFd>,
}

impl DmabufImage {
    fn validate(&self, memory_fds: usize, feedback: &DmabufFeedback) -> Result<()> {
        ensure!(
            (1..=8192).contains(&self.width) && (1..=8192).contains(&self.height),
            "DMA-BUF dimensions outside negotiated limits"
        );
        ensure!(
            (1..=4).contains(&memory_fds) && (1..=4).contains(&self.planes.len()),
            "invalid DMA-BUF memory descriptor or plane count"
        );
        ensure!(
            feedback.formats.contains(&DmabufFormat {
                fourcc: self.fourcc,
                modifier: self.modifier,
                memory_planes: self.planes.len() as u32
            }),
            "unverified DRM format/modifier/plane count"
        );
        let mut used = 0;
        for (i, plane) in self.planes.iter().enumerate() {
            ensure!(
                plane.index as usize == i && plane.fd_index < memory_fds && plane.stride != 0,
                "invalid DMA-BUF plane {i}"
            );
            used |= 1u32 << plane.fd_index;
        }
        ensure!(used == (1u32 << memory_fds) - 1, "unused DMA-BUF memory FD");
        Ok(())
    }
    pub fn from_packet(
        payload: &Value,
        fds: Vec<OwnedFd>,
        feedback: &DmabufFeedback,
    ) -> Result<Self> {
        let mut image = Self::deserialize(payload)?;
        image.validate(fds.len(), feedback)?;
        image.fds = fds;
        Ok(image)
    }
}

#[derive(Debug, Deserialize)]
pub struct DmabufFrame {
    #[serde(flatten)]
    pub image: DmabufImage,
    /// Fully opaque base-texel cells in buffer coordinates, row-major 8 by 8.
    /// The producer's proof belongs only to this committed image.
    #[serde(default)]
    pub opaque_cells: [u32; 2],
    pub acquire: TimelinePoint,
    pub release: TimelinePoint,
}
impl DmabufFrame {
    pub fn from_packet(
        payload: &Value,
        fds: Vec<OwnedFd>,
        feedback: &DmabufFeedback,
    ) -> Result<Self> {
        let mut frame = Self::deserialize(payload)?;
        ensure!(fds.len() >= 3, "missing DMA-BUF timeline descriptors");
        let memory_fds = fds.len() - 2;
        ensure!(
            frame.acquire.fd_index == memory_fds && frame.release.fd_index == memory_fds + 1,
            "unordered DMA-BUF timeline descriptors"
        );
        frame.image.validate(memory_fds, feedback)?;
        frame.image.fds = fds;
        Ok(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SeqPacket;
    use serde_json::json;
    use std::os::fd::{AsFd, AsRawFd, FromRawFd};

    #[test]
    fn shared_memory_planes_and_timelines_survive_seqpacket_delivery() {
        let mut pair = [-1; 2];
        assert_eq!(
            unsafe {
                libc::socketpair(
                    libc::AF_UNIX,
                    libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC,
                    0,
                    pair.as_mut_ptr(),
                )
            },
            0
        );
        let [tx, rx] = pair.map(|fd| SeqPacket {
            fd: unsafe { OwnedFd::from_raw_fd(fd) },
        });
        let fds = [17, 23, 41].map(|value| {
            let fd = unsafe { libc::eventfd(value, libc::EFD_CLOEXEC) };
            assert!(fd >= 0);
            unsafe { OwnedFd::from_raw_fd(fd) }
        });
        let payload = json!({"opaque_cells":[123,456],"width_px":64,"height_px":32,"fourcc":1,"modifier":7,"planes":[{"index":0,"fd_index":0,"stride":256,"offset":0},{"index":1,"fd_index":0,"stride":64,"offset":8192}],"acquire":{"fd_index":1,"point":7},"release":{"fd_index":2,"point":11}});
        tx.send(&payload, &fds.each_ref().map(AsFd::as_fd)).unwrap();
        drop(fds);
        let packet = rx.recv(100).unwrap().unwrap();
        let fb = DmabufFeedback {
            render_device: 1,
            formats: vec![DmabufFormat {
                fourcc: 1,
                modifier: 7,
                memory_planes: 2,
            }],
        };
        let frame = DmabufFrame::from_packet(&packet.message, packet.fds, &fb).unwrap();
        assert_eq!(frame.opaque_cells, [123,456]);
        for (fd, expected) in frame.image.fds.iter().zip([17u64, 23, 41]) {
            let mut value = 0u64;
            assert_eq!(
                unsafe { libc::read(fd.as_raw_fd(), (&mut value as *mut u64).cast(), 8) },
                8
            );
            assert_eq!(value, expected);
        }
        let mut invalid = payload;
        invalid["planes"][1]["fd_index"] = json!(1);
        assert!(DmabufFrame::from_packet(&invalid, frame.image.fds, &fb).is_err());
    }
}
