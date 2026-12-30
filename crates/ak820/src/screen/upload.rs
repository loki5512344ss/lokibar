//! Screen upload: `04 18 [8]=0`, `04 72 01 [8..10]=blocks`, blocks on 0xFF68 each
//! acknowledged by an input report `01 5A 02`, then `04 02`. No `04 F0`.

use std::time::Duration;

use super::{Frame, SLOT, encode};
use crate::device::{Keyboard, SETTLE};
use crate::error::{Error, Result};
use crate::proto::{checksum, cmd};
use crate::transport::{SCREEN_ACK, SCREEN_BLOCK_LEN, Transport};

/// How long to wait for each block's acknowledgement. Measured: ~130 ms for the
/// first block, ~38 ms for the next, ~115 ms for the last (gha-projects, 800A).
pub const ACK_TIMEOUT: Duration = Duration::from_millis(1000);
/// Stale input reports drained before an upload, at most.
const DRAIN_LIMIT: usize = 64;

/// What happened during an upload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenReport {
    /// Frames sent.
    pub frames: usize,
    /// 4096-byte blocks sent, all acknowledged.
    pub blocks: usize,
    /// Acknowledgements that did not start with `01 5A 02`.
    pub odd_acks: Vec<(usize, [u8; 8])>,
    /// Stale input reports read before the upload.
    pub drained: usize,
    /// 16-bit sum of the payload.
    pub payload_sum: u16,
    /// Sum reported in the commit reply (bytes 4..6); its meaning for images is unknown.
    pub commit_sum: u16,
}

impl<T: Transport> Keyboard<T> {
    /// Uploads one still frame or an animation (1..=140 frames) to the screen.
    /// `progress(done, total)` runs after each acknowledged block.
    ///
    /// The image replaces the stored animation, in flash. On a missing acknowledgement
    /// the commit is not sent; [`Keyboard::sync_clock`] leaves the loading screen.
    pub fn upload_screen(
        &mut self,
        frames: &[Frame],
        mut progress: impl FnMut(usize, usize),
    ) -> Result<ScreenReport> {
        let payload = encode(frames)?;
        let total = payload.len() / SCREEN_BLOCK_LEN;
        let count = u16::try_from(total).map_err(|_| Error::invalid("too many blocks"))?;

        let mut drained = 0;
        while drained < DRAIN_LIMIT && self.transport_mut().read_screen(Duration::ZERO)?.is_some() {
            drained += 1;
        }

        self.begin(0)?;
        self.command(cmd::SCREEN, SLOT, count)?;
        let mut odd_acks = Vec::new();
        for (i, block) in payload.as_chunks::<SCREEN_BLOCK_LEN>().0.iter().enumerate() {
            let transport = self.transport_mut();
            transport.write_screen(block)?;
            let ack = transport.read_screen(ACK_TIMEOUT)?.ok_or(Error::NoAck {
                block: i + 1,
                total,
            })?;
            if ack[..3] != SCREEN_ACK {
                let mut head = [0u8; 8];
                head.copy_from_slice(&ack[..8]);
                odd_acks.push((i + 1, head));
            }
            progress(i + 1, total);
        }
        let reply = self.command(cmd::COMMIT, 0, 0)?;
        self.transport_mut().sleep(SETTLE);
        Ok(ScreenReport {
            frames: frames.len(),
            blocks: total,
            odd_acks,
            drained,
            payload_sum: checksum(&payload),
            commit_sum: u16::from_le_bytes([reply[4], reply[5]]),
        })
    }
}
