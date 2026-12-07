//! Response records: FRAME, DONE and ERROR, their builders and their parsers
//! (adapter-protocol sec 3).
//!
//! Every request draws exactly one DONE or one ERROR on its `seq`, and a bus
//! exchange streams FRAMEs first. The parser is tolerant, as a client is
//! (adapter-protocol sec 4): a response kind it does not know reads as
//! [`Response::Unknown`], to be skipped.

use crate::code::ErrorCode;
use crate::envelope::{self, HEADER, KIND_NONE, Record, SEQ_NONE};
use crate::result::Encode;
use crate::{DecodeError, EncodeError, Parts, kind};

const TB_ADDR_MAX: u32 = 0xFF_FFFF;

/// A response record's body, by kind (adapter-protocol sec 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum Response<'a> {
    /// FRAME, `slot(1) frame`: one clean frame received from the bus.
    Frame {
        /// The reply's position: 0 for a single reply, the list position in a
        /// group read chain, the arrival order under collect, a wrapping
        /// arrival index in a telemetry stream.
        slot: u8,
        /// The frame, read with [`OscFrame::parse`] or [`TbFrame::parse`]
        /// by the request's protocol.
        frame: &'a [u8],
    },
    /// DONE, `kind(1) result`: the last record of a request.
    Done {
        /// The request kind it answers.
        kind: u8,
        /// The kind's result, read with its type in [`crate::result`].
        result: &'a [u8],
    },
    /// ERROR, `kind(1) code(1)`: the last record of a request that failed.
    Error {
        /// The request kind it answers, or [`KIND_NONE`] for the framing
        /// breach.
        kind: u8,
        /// Why it failed.
        code: ErrorCode,
    },
    /// A response kind newer than this crate, skipped by its `len`.
    Unknown {
        /// The record's kind.
        kind: u8,
    },
}

impl<'a> Response<'a> {
    /// Reads a response record's body.
    ///
    /// # Errors
    ///
    /// [`DecodeError::WrongDirection`] for a request kind;
    /// [`DecodeError::Short`] for a FRAME, DONE or ERROR body shorter than
    /// its layout.
    pub fn parse(record: &Record<'a>) -> Result<Self, DecodeError> {
        Ok(match (record.kind, record.body) {
            (kind::FRAME, [slot, frame @ ..]) => Response::Frame { slot: *slot, frame },
            (kind::DONE, [k, result @ ..]) => Response::Done { kind: *k, result },
            (kind::ERROR, [k, c, ..]) => Response::Error {
                kind: *k,
                code: ErrorCode::from_byte(*c),
            },
            (kind::FRAME | kind::DONE | kind::ERROR, _) => return Err(DecodeError::Short),
            (0x83..=0xFF, _) => Response::Unknown { kind: record.kind },
            _ => return Err(DecodeError::WrongDirection),
        })
    }

    /// True for DONE and ERROR, the records that end a request.
    pub const fn ends_request(&self) -> bool {
        matches!(self, Response::Done { .. } | Response::Error { .. })
    }
}

/// An osc FRAME's frame, `id(1) inst(1) payload`: a status frame received,
/// CRC checked (adapter-protocol sec 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct OscFrame<'a> {
    /// The osc id byte.
    pub id: u8,
    /// The osc instruction byte.
    pub inst: u8,
    /// The payload.
    pub payload: &'a [u8],
}

impl<'a> OscFrame<'a> {
    /// Reads the frame of an osc FRAME.
    ///
    /// # Errors
    ///
    /// [`DecodeError::Short`] for fewer than 2 bytes.
    pub fn parse(frame: &'a [u8]) -> Result<Self, DecodeError> {
        match *frame {
            [id, inst, ref payload @ ..] => Ok(OscFrame { id, inst, payload }),
            _ => Err(DecodeError::Short),
        }
    }
}

/// A tinyboot FRAME's frame, `cmd(1) status(1) addr(3) flags(1) data`: the
/// reply with its sync word, length and CRC stripped (adapter-protocol
/// sec 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct TbFrame<'a> {
    /// The tinyboot command byte.
    pub cmd: u8,
    /// The tinyboot status byte.
    pub status: u8,
    /// The address, 24 bits.
    pub addr: u32,
    /// The tinyboot flags byte.
    pub flags: u8,
    /// The data.
    pub data: &'a [u8],
}

impl<'a> TbFrame<'a> {
    /// Reads the frame of a tinyboot FRAME.
    ///
    /// # Errors
    ///
    /// [`DecodeError::Short`] for fewer than 6 bytes.
    pub fn parse(frame: &'a [u8]) -> Result<Self, DecodeError> {
        match *frame {
            [cmd, status, a0, a1, a2, flags, ref data @ ..] => Ok(TbFrame {
                cmd,
                status,
                addr: u32::from_le_bytes([a0, a1, a2, 0]),
                flags,
                data,
            }),
            _ => Err(DecodeError::Short),
        }
    }
}

/// The fields of a tinyboot FRAME ahead of its data, for [`tb_frame`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct TbHead {
    /// The tinyboot command byte.
    pub cmd: u8,
    /// The tinyboot status byte.
    pub status: u8,
    /// The address, 24 bits.
    pub addr: u32,
    /// The tinyboot flags byte.
    pub flags: u8,
}

/// Builds a FRAME record of the fixed fields `fields` followed by `tail`.
fn frame_of<const F: usize>(
    dst: &mut [u8],
    seq: u16,
    fields: [u8; F],
    tail: Parts<'_>,
) -> Result<usize, EncodeError> {
    let body = envelope::open(dst, kind::FRAME, seq, F + tail.len())?;
    let (f, rest) = body
        .split_first_chunk_mut::<F>()
        .ok_or(EncodeError::DoesNotFit)?;
    *f = fields;
    let (a, b) = rest
        .split_at_mut_checked(tail.head.len())
        .ok_or(EncodeError::DoesNotFit)?;
    a.copy_from_slice(tail.head);
    b.copy_from_slice(tail.tail);
    Ok(HEADER + F + tail.len())
}

/// The room for `len` body bytes behind `F` fixed fields in a FRAME record
/// built at the front of `dst`.
fn room_of<const F: usize>(dst: &mut [u8], len: usize) -> Result<&mut [u8], EncodeError> {
    let (_, total) = envelope::lengths(F.saturating_add(len))?;
    dst.get_mut(HEADER + F..total)
        .ok_or(EncodeError::DoesNotFit)
}

/// Writes the header and the fixed fields `fields` of a FRAME record whose
/// `len` body bytes behind them are in place.
fn seal_of<const F: usize>(
    dst: &mut [u8],
    seq: u16,
    fields: [u8; F],
    len: usize,
) -> Result<usize, EncodeError> {
    let body = envelope::open(dst, kind::FRAME, seq, F.saturating_add(len))?;
    let f = body.first_chunk_mut::<F>().ok_or(EncodeError::DoesNotFit)?;
    *f = fields;
    Ok(HEADER + F + len)
}

/// Builds an osc FRAME record, `slot(1) id(1) inst(1) payload`, at the front
/// of `dst` and returns its length (adapter-protocol sec 7).
///
/// # Errors
///
/// [`EncodeError::TooLong`] for a record past 65537 bytes;
/// [`EncodeError::DoesNotFit`] when `dst` is shorter than the record.
pub fn osc_frame(
    dst: &mut [u8],
    seq: u16,
    slot: u8,
    id: u8,
    inst: u8,
    payload: Parts<'_>,
) -> Result<usize, EncodeError> {
    frame_of(dst, seq, [slot, id, inst], payload)
}

/// Returns the room for a `len`-byte payload in an osc FRAME record built at
/// the front of `dst`, for a caller that copies the payload in itself.
/// [`osc_frame_seal`] then writes the rest of the record around it.
///
/// # Errors
///
/// As [`osc_frame`] for a payload of `len` bytes.
pub fn osc_frame_room(dst: &mut [u8], len: usize) -> Result<&mut [u8], EncodeError> {
    room_of::<3>(dst, len)
}

/// Builds an osc FRAME record around the `len` payload bytes already in its
/// room ([`osc_frame_room`]) and returns its length. The record is the one
/// [`osc_frame`] builds from the same payload.
///
/// # Errors
///
/// As [`osc_frame`] for a payload of `len` bytes.
pub fn osc_frame_seal(
    dst: &mut [u8],
    seq: u16,
    slot: u8,
    id: u8,
    inst: u8,
    len: usize,
) -> Result<usize, EncodeError> {
    seal_of(dst, seq, [slot, id, inst], len)
}

/// Builds a tinyboot FRAME record, `slot(1) cmd(1) status(1) addr(3)
/// flags(1) data`, at the front of `dst` and returns its length
/// (adapter-protocol sec 8).
///
/// # Errors
///
/// [`EncodeError::OutOfRange`] for an `addr` past 24 bits;
/// [`EncodeError::TooLong`] for a record past 65537 bytes;
/// [`EncodeError::DoesNotFit`] when `dst` is shorter than the record.
pub fn tb_frame(
    dst: &mut [u8],
    seq: u16,
    slot: u8,
    head: TbHead,
    data: Parts<'_>,
) -> Result<usize, EncodeError> {
    if head.addr > TB_ADDR_MAX {
        return Err(EncodeError::OutOfRange);
    }
    let [a0, a1, a2, _] = head.addr.to_le_bytes();
    let fields = [slot, head.cmd, head.status, a0, a1, a2, head.flags];
    frame_of(dst, seq, fields, data)
}

/// Returns the room for `len` data bytes in a tinyboot FRAME record built at
/// the front of `dst`, for a caller that copies the data in itself.
/// [`tb_frame_seal`] then writes the rest of the record around it.
///
/// # Errors
///
/// [`EncodeError::TooLong`] for a record past 65537 bytes;
/// [`EncodeError::DoesNotFit`] when `dst` is shorter than the record.
pub fn tb_frame_room(dst: &mut [u8], len: usize) -> Result<&mut [u8], EncodeError> {
    room_of::<7>(dst, len)
}

/// Builds a tinyboot FRAME record around the `len` data bytes already in its
/// room ([`tb_frame_room`]) and returns its length. The record is the one
/// [`tb_frame`] builds from the same data.
///
/// # Errors
///
/// As [`tb_frame`] for data of `len` bytes.
pub fn tb_frame_seal(
    dst: &mut [u8],
    seq: u16,
    slot: u8,
    head: TbHead,
    len: usize,
) -> Result<usize, EncodeError> {
    if head.addr > TB_ADDR_MAX {
        return Err(EncodeError::OutOfRange);
    }
    let [a0, a1, a2, _] = head.addr.to_le_bytes();
    seal_of(
        dst,
        seq,
        [slot, head.cmd, head.status, a0, a1, a2, head.flags],
        len,
    )
}

/// Builds a DONE record on `seq` that echoes the request kind `req`, with
/// `result`, at the front of `dst` and returns its length (adapter-protocol
/// sec 3).
///
/// # Errors
///
/// The result's own error; [`EncodeError::TooLong`] for a record past 65537
/// bytes; [`EncodeError::DoesNotFit`] when `dst` is shorter than the record.
pub fn done(dst: &mut [u8], seq: u16, req: u8, result: &impl Encode) -> Result<usize, EncodeError> {
    let (head, rest) = dst
        .split_first_chunk_mut::<HEADER>()
        .ok_or(EncodeError::DoesNotFit)?;
    let (k, room) = rest.split_first_mut().ok_or(EncodeError::DoesNotFit)?;
    let n = result.encode(room)?;
    if n > room.len() {
        return Err(EncodeError::DoesNotFit);
    }
    let (len, total) = envelope::lengths(1 + n)?;
    *k = req;
    envelope::seal(head, kind::DONE, seq, len);
    Ok(total)
}

/// Builds an ERROR record on `seq` that echoes the request kind `req`, with
/// `code`, at the front of `dst` and returns its length, 7 (adapter-protocol
/// sec 3).
///
/// # Errors
///
/// [`EncodeError::DoesNotFit`] when `dst` is shorter than 7 bytes.
pub fn error(dst: &mut [u8], seq: u16, req: u8, code: ErrorCode) -> Result<usize, EncodeError> {
    let body = envelope::open(dst, kind::ERROR, seq, 2)?;
    let b = body.first_chunk_mut::<2>().ok_or(EncodeError::DoesNotFit)?;
    *b = [req, code.as_byte()];
    Ok(HEADER + 2)
}

/// Builds the framing breach, ERROR FRAMING on `seq` 0xFFFF with kind 0xFF,
/// at the front of `dst` and returns its length, 7 (adapter-protocol sec 3).
///
/// # Errors
///
/// [`EncodeError::DoesNotFit`] when `dst` is shorter than 7 bytes.
pub fn framing(dst: &mut [u8]) -> Result<usize, EncodeError> {
    error(dst, SEQ_NONE, KIND_NONE, ErrorCode::Framing)
}
