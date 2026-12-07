//! The byte codes of the protocol: error codes, bus modes, outcomes, the
//! tinyboot `expect` value and the feature bits.
//!
//! A code from a newer peer reads as `Other` and keeps its byte
//! (adapter-protocol sec 4).

use core::fmt;

macro_rules! open_enum {
    (
        $(#[$m:meta])*
        $name:ident {
            $( $(#[$vm:meta])* $v:ident = $b:literal, )*
        }
    ) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        #[non_exhaustive]
        pub enum $name {
            $( $(#[$vm])* $v, )*
            /// A value this crate does not know, from a newer peer.
            Other(u8),
        }

        impl $name {
            /// The code of a byte, `Other` for a value this crate does not
            /// know.
            pub const fn from_byte(b: u8) -> Self {
                match b {
                    $( $b => Self::$v, )*
                    o => Self::Other(o),
                }
            }

            /// The byte on the wire.
            pub const fn as_byte(self) -> u8 {
                match self {
                    $( Self::$v => $b, )*
                    Self::Other(o) => o,
                }
            }
        }
    };
}

open_enum! {
    /// The code of an ERROR record (adapter-protocol sec 3).
    ErrorCode {
        /// The body does not parse.
        Malformed = 0x00,
        /// No such request kind.
        UnknownKind = 0x01,
        /// The adapter lacks the feature the kind needs, or the bus mode.
        Unsupported = 0x02,
        /// The kind is not valid in the bus's current mode.
        WrongMode = 0x03,
        /// A bus request of this session is outstanding.
        Busy = 0x04,
        /// The mode does not define the rate, or the adapter cannot make it.
        BadRate = 0x05,
        /// osc: the id is not legal for the instruction.
        BadId = 0x06,
        /// osc: the instruction byte is not legal.
        BadInst = 0x07,
        /// osc: the payload does not fit the instruction's shape.
        BadPayload = 0x08,
        /// The frame would exceed the protocol's or the adapter's limit.
        TooLong = 0x09,
        /// A record's `len` broke the limits, a framing breach.
        Framing = 0x0A,
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ErrorCode::Malformed => "MALFORMED: the body does not parse",
            ErrorCode::UnknownKind => "UNKNOWN_KIND: no such request kind",
            ErrorCode::Unsupported => "UNSUPPORTED: the adapter lacks the feature",
            ErrorCode::WrongMode => "WRONG_MODE: not valid in the bus's current mode",
            ErrorCode::Busy => "BUSY: a bus request is outstanding",
            ErrorCode::BadRate => "BAD_RATE: the rate is not defined or cannot be made",
            ErrorCode::BadId => "BAD_ID: the id is not legal for the instruction",
            ErrorCode::BadInst => "BAD_INST: the instruction byte is not legal",
            ErrorCode::BadPayload => "BAD_PAYLOAD: the payload does not fit the instruction",
            ErrorCode::TooLong => "TOO_LONG: the frame exceeds a limit",
            ErrorCode::Framing => "FRAMING: a record length broke the limits",
            ErrorCode::Other(c) => return write!(f, "error code {c:#04x}"),
        })
    }
}

impl core::error::Error for ErrorCode {}

open_enum! {
    /// The protocol the bus runs (adapter-protocol sec 6).
    #[derive(Default)]
    BusMode {
        /// The osc protocol, for servos that run their firmware.
        #[default]
        Osc = 0,
        /// The tinyboot protocol, for servos that wait in their bootloader.
        Tinyboot = 1,
    }
}

/// How an exchange ended, with the slot of a reply that never came
/// (adapter-protocol sec 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum Outcome {
    /// No reply was owed and the wire is done.
    #[default]
    Sent,
    /// Every owed reply arrived, or collect went quiet.
    Complete,
    /// The reply in `slot` never came.
    Timeout {
        /// The slot of the missing reply.
        slot: u8,
    },
    /// An outcome this crate does not know, from a newer peer.
    Other(u8),
}

impl Outcome {
    /// The `outcome` byte on the wire.
    pub const fn as_byte(self) -> u8 {
        match self {
            Outcome::Sent => 0,
            Outcome::Complete => 1,
            Outcome::Timeout { .. } => 2,
            Outcome::Other(o) => o,
        }
    }
}

/// The replies a tinyboot command draws, with the window the client sizes
/// for them (adapter-protocol sec 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum Expect {
    /// No reply: DONE once the frame has left the wire.
    None,
    /// The first clean reply, or TIMEOUT at the end of the window.
    One {
        /// The window, at least 1.
        window_us: u32,
    },
    /// Every clean reply until the window ends.
    Collect {
        /// The window, at least 1.
        window_us: u32,
    },
}

impl Expect {
    /// The `expect` byte on the wire.
    pub const fn as_byte(self) -> u8 {
        match self {
            Expect::None => 0,
            Expect::One { .. } => 1,
            Expect::Collect { .. } => 2,
        }
    }

    /// The `window_us` field on the wire, 0 for `None`.
    pub const fn window_us(self) -> u32 {
        match self {
            Expect::None => 0,
            Expect::One { window_us } | Expect::Collect { window_us } => window_us,
        }
    }
}

/// INFO's `features` (adapter-protocol sec 5). Bits this crate does not know
/// are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Features(pub u16);

impl Features {
    /// Bit 0: the instrument requests (adapter-protocol sec 9).
    pub const INSTRUMENT: u16 = 1 << 0;
    /// Bit 1: the RAILS request (adapter-protocol sec 5).
    pub const RAILS: u16 = 1 << 1;
    /// Bit 2: the ADAPTER_IAP request (adapter-protocol sec 5).
    pub const ADAPTER_IAP: u16 = 1 << 2;
    /// Bit 3: tinyboot mode and TB_EXCHANGE (adapter-protocol sec 8).
    pub const TINYBOOT: u16 = 1 << 3;

    /// True when every bit of `bits` is set.
    pub const fn has(self, bits: u16) -> bool {
        self.0 & bits == bits
    }
}
