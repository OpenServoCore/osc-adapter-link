//! The record envelope, either direction: `len(2 LE) kind(1) seq(2 LE) body`
//! (adapter-protocol sec 3).
//!
//! `len` counts every byte after itself, so a record is `2 + len` bytes and a
//! reader splits its stream by `len` only.

use crate::{EncodeError, FramingError};

/// The record header, `len kind seq`, in bytes.
pub const HEADER: usize = 5;
/// The `seq` of the framing breach, the only record on it (adapter-protocol
/// sec 3). No request uses it.
pub const SEQ_NONE: u16 = 0xFFFF;
/// The kind the framing breach echoes, no request kind (adapter-protocol
/// sec 3).
pub const KIND_NONE: u8 = 0xFF;

/// One record split at its envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Record<'a> {
    /// The record kind: a request below `0x80`, a response from `0x80`.
    pub kind: u8,
    /// The request's sequence number, echoed by every response to it.
    pub seq: u16,
    /// Everything after the header.
    pub body: &'a [u8],
}

/// Splits the first record off the front of `src`.
///
/// Returns the record and the bytes it takes in `src`, or `Ok(None)` while
/// `src` holds less than one whole record. `max` is the longest record the
/// reader accepts, `2 + len`: INFO's `max_request` or `max_response`.
///
/// # Errors
///
/// A [`FramingError`] as soon as `len` is read and `2 + len` is below
/// [`HEADER`] or above `max`, before the rest of the record arrives
/// (adapter-protocol sec 3).
pub fn split(src: &[u8], max: usize) -> Result<Option<(Record<'_>, usize)>, FramingError> {
    let Some(&[l0, l1]) = src.first_chunk::<2>() else {
        return Ok(None);
    };
    let total = 2 + usize::from(u16::from_le_bytes([l0, l1]));
    if total < HEADER {
        return Err(FramingError::TooShort);
    }
    if total > max {
        return Err(FramingError::TooLong);
    }
    let Some(rec) = src.get(..total) else {
        return Ok(None);
    };
    let Some((&[_, _, kind, s0, s1], body)) = rec.split_first_chunk::<HEADER>() else {
        return Ok(None);
    };
    let seq = u16::from_le_bytes([s0, s1]);
    Ok(Some((Record { kind, seq, body }, total)))
}

/// The `len` field and the record length for a body of `body_len` bytes.
pub(crate) fn lengths(body_len: usize) -> Result<(u16, usize), EncodeError> {
    let len = body_len
        .checked_add(HEADER - 2)
        .and_then(|n| u16::try_from(n).ok())
        .ok_or(EncodeError::TooLong)?;
    Ok((len, 2 + usize::from(len)))
}

/// Writes the header of a record of `body_len` bytes of body to the front of
/// `dst` and returns the body, `body_len` bytes after it.
pub(crate) fn open(
    dst: &mut [u8],
    kind: u8,
    seq: u16,
    body_len: usize,
) -> Result<&mut [u8], EncodeError> {
    let (len, total) = lengths(body_len)?;
    let rec = dst.get_mut(..total).ok_or(EncodeError::DoesNotFit)?;
    let (head, body) = rec
        .split_first_chunk_mut::<HEADER>()
        .ok_or(EncodeError::DoesNotFit)?;
    seal(head, kind, seq, len);
    Ok(body)
}

/// Writes a record header.
pub(crate) fn seal(head: &mut [u8; HEADER], kind: u8, seq: u16, len: u16) {
    let [l0, l1] = len.to_le_bytes();
    let [s0, s1] = seq.to_le_bytes();
    *head = [l0, l1, kind, s0, s1];
}
