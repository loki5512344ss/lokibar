//! Typed errors of the crate.

use std::fmt;
use std::io;
use std::path::PathBuf;

/// Result alias used across the crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Everything that can go wrong while building packets or talking to the keyboard.
#[derive(Debug)]
pub enum Error {
    /// No hidraw node with this usage page belongs to an AK820 (0c45:8009 / 0c45:800a).
    NotFound {
        /// Which interface was missing, e.g. "config (usage page 0xFF13)".
        interface: &'static str,
    },
    /// The hidraw node exists but this user may not open it.
    PermissionDenied {
        /// Node that could not be opened.
        path: PathBuf,
    },
    /// Any other I/O failure.
    Io {
        /// What was being done.
        context: String,
        /// Underlying error.
        source: io::Error,
    },
    /// The keyboard answered a command with a reply that is not `04 <cmd> .. 01`.
    Refused {
        /// Command byte that was refused.
        command: u8,
        /// The 64-byte reply (without report ID).
        reply: [u8; 64],
    },
    /// The keyboard stayed busy (empty or `FF` status reply) after all retries.
    Busy,
    /// The commit reply's checksum did not match the data sent, after all retries.
    Checksum {
        /// Command that announced the data.
        command: u8,
        /// Sum of the data bytes sent.
        expected: u16,
        /// Sum reported by the keyboard.
        received: u16,
    },
    /// No input report arrived on the screen interface after a 4096-byte block.
    NoAck {
        /// One-based block number.
        block: usize,
        /// Total number of blocks.
        total: usize,
    },
    /// A write transferred fewer bytes than requested.
    ShortWrite {
        /// Bytes requested.
        expected: usize,
        /// Bytes written.
        written: usize,
    },
    /// An argument is outside the range the protocol accepts.
    InvalidArgument(String),
    /// Image decoding failed.
    Image(image::ImageError),
}

impl Error {
    /// Wraps an I/O error with context.
    pub fn io(context: impl Into<String>, source: io::Error) -> Self {
        Self::Io {
            context: context.into(),
            source,
        }
    }

    /// Shorthand for [`Error::InvalidArgument`].
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::InvalidArgument(message.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound { interface } => write!(
                f,
                "AK820 {interface} not found: is the keyboard plugged in by cable with the switch on USB?"
            ),
            Self::PermissionDenied { path } => write!(
                f,
                "no permission to open {}: add a udev rule for 0c45:8009 hidraw (uaccess or a group)",
                path.display()
            ),
            Self::Io { context, source } => write!(f, "{context}: {source}"),
            Self::Refused { command, reply } => {
                write!(f, "keyboard refused command 0x{command:02X}, reply")?;
                for b in &reply[..12] {
                    write!(f, " {b:02X}")?;
                }
                Ok(())
            }
            Self::Busy => write!(f, "keyboard stayed busy; wait a few seconds and retry"),
            Self::Checksum {
                command,
                expected,
                received,
            } => write!(
                f,
                "data of command 0x{command:02X} arrived damaged: sum {received:04X}, expected {expected:04X}"
            ),
            Self::NoAck { block, total } => write!(
                f,
                "no acknowledgement for screen block {block}/{total}; commit not sent. Sync the clock to leave the loading screen"
            ),
            Self::ShortWrite { expected, written } => {
                write!(f, "short write: {written} of {expected} bytes")
            }
            Self::InvalidArgument(message) => f.write_str(message),
            Self::Image(e) => write!(f, "image: {e}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Image(e) => Some(e),
            _ => None,
        }
    }
}

impl From<image::ImageError> for Error {
    fn from(e: image::ImageError) -> Self {
        Self::Image(e)
    }
}
