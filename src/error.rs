//! Why a record does not split, build or parse.

use core::fmt;

use crate::code::ErrorCode;

/// A record's `len` that breaks the limits, a framing breach (adapter-protocol
/// sec 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum FramingError {
    /// `len` counts fewer than the 3 bytes of `kind` and `seq`.
    TooShort,
    /// The record, `2 + len`, is longer than the reader accepts.
    TooLong,
}

impl fmt::Display for FramingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            FramingError::TooShort => "the record length leaves no room for kind and seq",
            FramingError::TooLong => "the record is longer than the reader accepts",
        })
    }
}

impl core::error::Error for FramingError {}

/// Why a builder refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum EncodeError {
    /// The record or the result does not fit in the buffer.
    DoesNotFit,
    /// The record would be longer than 65537 bytes, the most `len` can count
    /// (adapter-protocol sec 3).
    TooLong,
    /// A request on `seq` 0xFFFF, which only the framing breach uses
    /// (adapter-protocol sec 3).
    ReservedSeq,
    /// A field value the layout cannot carry or the parser refuses.
    OutOfRange,
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            EncodeError::DoesNotFit => "the record does not fit in the buffer",
            EncodeError::TooLong => "the record is longer than 65537 bytes",
            EncodeError::ReservedSeq => "seq 0xFFFF is reserved",
            EncodeError::OutOfRange => "a field value is out of range",
        })
    }
}

impl core::error::Error for EncodeError {}

/// Why a body or a result does not parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum DecodeError {
    /// Shorter than the layout.
    Short,
    /// Longer than the layout of a request.
    Long,
    /// A reserved bit is set.
    Reserved,
    /// A field has a value the layout does not allow.
    OutOfRange,
    /// No such request kind.
    UnknownKind,
    /// A response kind where a request is read, or a request kind where a
    /// response is read.
    WrongDirection,
    /// An INFO of another protocol version (adapter-protocol sec 4).
    Version(u8),
}

impl DecodeError {
    /// The ERROR code an adapter answers for a request that fails to parse
    /// (adapter-protocol sec 3).
    pub const fn code(self) -> ErrorCode {
        match self {
            DecodeError::UnknownKind => ErrorCode::UnknownKind,
            _ => ErrorCode::Malformed,
        }
    }
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::Short => f.write_str("shorter than the layout"),
            DecodeError::Long => f.write_str("longer than the layout"),
            DecodeError::Reserved => f.write_str("a reserved bit is set"),
            DecodeError::OutOfRange => f.write_str("a field value is out of range"),
            DecodeError::UnknownKind => f.write_str("unknown request kind"),
            DecodeError::WrongDirection => f.write_str("a record kind of the other direction"),
            DecodeError::Version(v) => write!(f, "adapter protocol version {v}"),
        }
    }
}

impl core::error::Error for DecodeError {}
