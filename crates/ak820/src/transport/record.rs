//! A transport that records every operation and answers like a cooperative keyboard.

use std::collections::VecDeque;
use std::fmt;
use std::time::Duration;

use super::{SCREEN_BLOCK_LEN, Transport};
use crate::error::Result;
use crate::proto::{PACKET_LEN, Packet, announces_data, checksum, cmd};

/// The acknowledgement the screen interface sends after each block.
pub const SCREEN_ACK: [u8; 3] = [0x01, 0x5A, 0x02];

/// One recorded operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// SET_FEATURE with this payload.
    SetFeature(Packet),
    /// GET_FEATURE that returned this reply.
    GetFeature(Packet),
    /// One screen block.
    ScreenWrite(Box<[u8; SCREEN_BLOCK_LEN]>),
    /// A screen read with its timeout and result.
    ScreenRead(Duration, Option<Packet>),
    /// A pause.
    Sleep(Duration),
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SetFeature(p) => write!(f, "SET_FEATURE  {}", hex(p)),
            Self::GetFeature(p) => write!(f, "GET_FEATURE  {}", hex(&p[..16])),
            Self::ScreenWrite(b) => write!(
                f,
                "SCREEN_OUT   {} ... ({} bytes, sum {:04X})",
                hex(&b[..32]),
                b.len(),
                checksum(&b[..])
            ),
            Self::ScreenRead(t, r) => match r {
                Some(r) => write!(
                    f,
                    "SCREEN_IN    {} (timeout {} ms)",
                    hex(&r[..8]),
                    t.as_millis()
                ),
                None => write!(f, "SCREEN_IN    none (timeout {} ms)", t.as_millis()),
            },
            Self::Sleep(d) => write!(f, "sleep {} ms", d.as_millis()),
        }
    }
}

/// Records operations and simulates replies: commands are echoed with status `01`,
/// the commit reply carries the sum of the announced data, every block is acknowledged.
#[derive(Debug)]
pub struct Recorder {
    /// Everything that happened, in order.
    pub events: Vec<Event>,
    /// Stop acknowledging screen blocks after this many (fault injection).
    pub ack_limit: Option<usize>,
    /// Number of upcoming commits whose checksum is reported wrong (fault injection).
    pub bad_commits: usize,
    /// Replies to return instead of the simulated ones, first in first out.
    pub scripted: VecDeque<Packet>,
    reply: Packet,
    pending_data: u16,
    sum: u16,
    acks: VecDeque<Packet>,
    blocks: usize,
}

impl Default for Recorder {
    fn default() -> Self {
        Self {
            events: Vec::new(),
            ack_limit: None,
            bad_commits: 0,
            scripted: VecDeque::new(),
            reply: [0; PACKET_LEN],
            pending_data: 0,
            sum: 0,
            acks: VecDeque::new(),
            blocks: 0,
        }
    }
}

impl Recorder {
    /// An empty recorder.
    pub fn new() -> Self {
        Self::default()
    }

    /// Payloads of all SET_FEATURE events.
    pub fn features(&self) -> Vec<Packet> {
        self.events
            .iter()
            .filter_map(|e| match e {
                Event::SetFeature(p) => Some(*p),
                _ => None,
            })
            .collect()
    }

    /// All screen blocks.
    pub fn screen_blocks(&self) -> Vec<&[u8; SCREEN_BLOCK_LEN]> {
        self.events
            .iter()
            .filter_map(|e| match e {
                Event::ScreenWrite(b) => Some(&**b),
                _ => None,
            })
            .collect()
    }

    /// The screen payload: all blocks concatenated.
    pub fn screen_payload(&self) -> Vec<u8> {
        self.screen_blocks()
            .into_iter()
            .flatten()
            .copied()
            .collect()
    }
}

impl Transport for Recorder {
    fn set_feature(&mut self, packet: &Packet) -> Result<()> {
        self.events.push(Event::SetFeature(*packet));
        self.reply = *packet;
        if self.pending_data > 0 {
            self.pending_data -= 1;
            self.sum = self.sum.wrapping_add(checksum(packet));
            return Ok(());
        }
        if packet[0] != 0x04 {
            return Ok(());
        }
        self.reply[3] = 0x01;
        let command = packet[1];
        if command == cmd::COMMIT {
            let mut sum = self.sum;
            if self.bad_commits > 0 {
                self.bad_commits -= 1;
                sum = sum.wrapping_add(1);
            }
            self.reply[4..6].copy_from_slice(&sum.to_le_bytes());
        } else if announces_data(command) {
            self.pending_data = u16::from_le_bytes([packet[8], packet[9]]);
            self.sum = 0;
        } else if command == cmd::MACRO_ERASE || command == cmd::SCREEN {
            self.sum = 0;
        }
        Ok(())
    }

    fn get_feature(&mut self) -> Result<Packet> {
        let reply = self.scripted.pop_front().unwrap_or(self.reply);
        self.events.push(Event::GetFeature(reply));
        Ok(reply)
    }

    fn write_screen(&mut self, block: &[u8; SCREEN_BLOCK_LEN]) -> Result<()> {
        self.events.push(Event::ScreenWrite(Box::new(*block)));
        self.blocks += 1;
        if self.ack_limit.is_none_or(|limit| self.blocks <= limit) {
            let mut ack = [0u8; PACKET_LEN];
            ack[..3].copy_from_slice(&SCREEN_ACK);
            self.acks.push_back(ack);
        }
        Ok(())
    }

    fn read_screen(&mut self, timeout: Duration) -> Result<Option<Packet>> {
        let ack = self.acks.pop_front();
        self.events.push(Event::ScreenRead(timeout, ack));
        Ok(ack)
    }

    fn sleep(&mut self, duration: Duration) {
        self.events.push(Event::Sleep(duration));
    }
}
