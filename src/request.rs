//! Request records: every request kind with its body, one parser and one
//! builder (adapter-protocol sec 5 to 9).
//!
//! The parser is strict, as the adapter is (adapter-protocol sec 4): a body
//! longer or shorter than its layout, a reserved bit set or a field out of its
//! range does not parse. The builder refuses what the parser refuses.

use crate::code::{BusMode, Expect};
use crate::envelope::{self, SEQ_NONE};
use crate::{DecodeError, EncodeError, Tail, kind};

const OSC_PAYLOAD_AT: usize = 2;
const STREAM_PAYLOAD_AT: usize = 6;
const TB_DATA_AT: usize = 10;
#[cfg(feature = "instrument")]
const TRAIN_ANNOUNCE_AT: usize = 3;

/// The RAILS bits, bit 0 3V3 and bit 1 5V. The others are reserved.
const RAIL_BITS: u8 = 0b11;
/// The largest address a tinyboot frame carries, 24 bits.
const TB_ADDR_MAX: u32 = 0xFF_FFFF;

/// A request with its body (adapter-protocol sec 5 to 9).
///
/// `id`, `inst` and `cmd` are the osc and tinyboot bytes as sent. The adapter
/// carries them without reading them as types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum Request<'a> {
    /// GET_INFO, empty body (adapter-protocol sec 5).
    GetInfo,
    /// RAILS, `state(1) mask(1)`: only the rails set in `mask` change, and
    /// `mask` 0 reads them (adapter-protocol sec 5).
    Rails {
        /// The new state of the rails in `mask`: bit 0 3V3, bit 1 5V.
        state: u8,
        /// The rails that change.
        mask: u8,
    },
    /// ADAPTER_IAP, empty body (adapter-protocol sec 5).
    AdapterIap,
    /// SET_BUS, `mode(1) bps(4)` (adapter-protocol sec 6).
    SetBus {
        /// The bus mode. A mode the adapter does not have answers
        /// UNSUPPORTED.
        mode: BusMode,
        /// The bus rate in bits per second.
        bps: u32,
    },
    /// OSC_EXCHANGE, `id(1) inst(1) payload` (adapter-protocol sec 7).
    OscExchange {
        /// The osc id byte.
        id: u8,
        /// The osc instruction byte.
        inst: u8,
        /// The instruction's payload.
        payload: &'a [u8],
    },
    /// OSC_STREAM, `window_us(4) id(1) inst(1) payload` (adapter-protocol
    /// sec 7).
    OscStream {
        /// The window the whole burst is collected in, at least 1.
        window_us: u32,
        /// The osc id byte.
        id: u8,
        /// The osc instruction byte.
        inst: u8,
        /// The instruction's payload.
        payload: &'a [u8],
    },
    /// OSC_RESCUE, empty body (adapter-protocol sec 7).
    OscRescue,
    /// OSC_DEADLINE, `us(2)`: any value, 0 included (adapter-protocol sec 7).
    OscDeadline {
        /// The response deadline in microseconds.
        us: u16,
    },
    /// TB_EXCHANGE, `expect(1) window_us(4) cmd(1) addr(3) flags(1) data`
    /// (adapter-protocol sec 8).
    TbExchange {
        /// The replies the command draws, with their window.
        expect: Expect,
        /// The tinyboot command byte.
        cmd: u8,
        /// The address, 24 bits.
        addr: u32,
        /// The tinyboot flags byte.
        flags: u8,
        /// The frame's data.
        data: &'a [u8],
    },
    /// WIRE_SEND, `bytes`: at least one byte (adapter-protocol sec 9).
    #[cfg(feature = "instrument")]
    WireSend {
        /// The bytes sent after the break.
        bytes: &'a [u8],
    },
    /// WIRE_BURST, `[len(1) bytes]+`: at least one frame, none empty
    /// (adapter-protocol sec 9).
    #[cfg(feature = "instrument")]
    WireBurst {
        /// The frames, each after its length byte.
        frames: &'a [u8],
    },
    /// WIRE_PULSE, `us(2)`: at least 1 (adapter-protocol sec 9).
    #[cfg(feature = "instrument")]
    WirePulse {
        /// The width of the low in microseconds.
        us: u16,
    },
    /// WIRE_TRAIN, `gap_us(2) breaks(1) announce`: no field 0 or empty
    /// (adapter-protocol sec 9).
    #[cfg(feature = "instrument")]
    WireTrain {
        /// The spacing of the breaks.
        gap_us: u16,
        /// The number of bare breaks.
        breaks: u8,
        /// The announce frame.
        announce: &'a [u8],
    },
    /// WIRE_BAUD, `bps(4)` (adapter-protocol sec 9).
    #[cfg(feature = "instrument")]
    WireBaud {
        /// The UART rate in bits per second.
        bps: u32,
    },
    /// EDGE_DRAIN, `max(1)` (adapter-protocol sec 9).
    #[cfg(feature = "instrument")]
    EdgeDrain {
        /// The most edges of each polarity in the result.
        max: u8,
    },
    /// CAPTURE_RESET, empty body (adapter-protocol sec 9).
    #[cfg(feature = "instrument")]
    CaptureReset,
    /// ADAPTER_PANIC, empty body (adapter-protocol sec 9).
    #[cfg(feature = "instrument")]
    AdapterPanic,
}

/// `Ok` when `body` is exactly `n` bytes.
fn exact(body: &[u8], n: usize) -> Result<(), DecodeError> {
    match body.len().cmp(&n) {
        core::cmp::Ordering::Less => Err(DecodeError::Short),
        core::cmp::Ordering::Greater => Err(DecodeError::Long),
        core::cmp::Ordering::Equal => Ok(()),
    }
}

/// The `expect` byte and `window_us` of TB_EXCHANGE: 0 needs window 0, 1 and
/// 2 need at least 1.
fn expect_of(e: u8, window_us: u32) -> Result<Expect, DecodeError> {
    match (e, window_us) {
        (0, 0) => Ok(Expect::None),
        (1, 1..) => Ok(Expect::One { window_us }),
        (2, 1..) => Ok(Expect::Collect { window_us }),
        _ => Err(DecodeError::OutOfRange),
    }
}

/// Checks a WIRE_BURST body: one or more frames, each `len(1) bytes` with
/// `len` at least 1, ending exactly at the end.
#[cfg(feature = "instrument")]
fn burst(frames: &[u8]) -> Result<(), DecodeError> {
    let mut rest = frames;
    if rest.is_empty() {
        return Err(DecodeError::Short);
    }
    while let Some((&n, after)) = rest.split_first() {
        if n == 0 {
            return Err(DecodeError::OutOfRange);
        }
        rest = after.get(usize::from(n)..).ok_or(DecodeError::Short)?;
    }
    Ok(())
}

impl<'a> Request<'a> {
    /// Parses the body of a request of `kind`, exactly (adapter-protocol
    /// sec 4).
    ///
    /// An adapter answers a refused body with [`DecodeError::code`].
    ///
    /// # Errors
    ///
    /// [`DecodeError::UnknownKind`] for a request kind version 1 does not
    /// define, or an instrument kind without the `instrument` feature;
    /// [`DecodeError::WrongDirection`] for a response kind; otherwise the
    /// first rule of the kind's layout the body breaks.
    pub fn parse(kind: u8, body: &'a [u8]) -> Result<Self, DecodeError> {
        use DecodeError::{OutOfRange, Reserved, Short};
        Ok(match kind {
            kind::GET_INFO => {
                exact(body, 0)?;
                Request::GetInfo
            }
            kind::RAILS => {
                exact(body, 2)?;
                let &[state, mask] = body else {
                    return Err(Short);
                };
                if (state | mask) & !RAIL_BITS != 0 {
                    return Err(Reserved);
                }
                Request::Rails { state, mask }
            }
            kind::ADAPTER_IAP => {
                exact(body, 0)?;
                Request::AdapterIap
            }
            kind::SET_BUS => {
                exact(body, 5)?;
                let &[m, b0, b1, b2, b3] = body else {
                    return Err(Short);
                };
                Request::SetBus {
                    mode: BusMode::from_byte(m),
                    bps: u32::from_le_bytes([b0, b1, b2, b3]),
                }
            }
            kind::OSC_EXCHANGE => match *body {
                [id, inst, ref payload @ ..] => Request::OscExchange { id, inst, payload },
                _ => return Err(Short),
            },
            kind::OSC_STREAM => match *body {
                [w0, w1, w2, w3, id, inst, ref payload @ ..] => {
                    let window_us = u32::from_le_bytes([w0, w1, w2, w3]);
                    if window_us == 0 {
                        return Err(OutOfRange);
                    }
                    Request::OscStream {
                        window_us,
                        id,
                        inst,
                        payload,
                    }
                }
                _ => return Err(Short),
            },
            kind::OSC_RESCUE => {
                exact(body, 0)?;
                Request::OscRescue
            }
            kind::OSC_DEADLINE => {
                exact(body, 2)?;
                let &[u0, u1] = body else {
                    return Err(Short);
                };
                Request::OscDeadline {
                    us: u16::from_le_bytes([u0, u1]),
                }
            }
            kind::TB_EXCHANGE => match *body {
                [e, w0, w1, w2, w3, cmd, a0, a1, a2, flags, ref data @ ..] => Request::TbExchange {
                    expect: expect_of(e, u32::from_le_bytes([w0, w1, w2, w3]))?,
                    cmd,
                    addr: u32::from_le_bytes([a0, a1, a2, 0]),
                    flags,
                    data,
                },
                _ => return Err(Short),
            },
            #[cfg(feature = "instrument")]
            kind::WIRE_SEND => {
                if body.is_empty() {
                    return Err(Short);
                }
                Request::WireSend { bytes: body }
            }
            #[cfg(feature = "instrument")]
            kind::WIRE_BURST => {
                burst(body)?;
                Request::WireBurst { frames: body }
            }
            #[cfg(feature = "instrument")]
            kind::WIRE_PULSE => {
                exact(body, 2)?;
                let &[u0, u1] = body else {
                    return Err(Short);
                };
                let us = u16::from_le_bytes([u0, u1]);
                if us == 0 {
                    return Err(OutOfRange);
                }
                Request::WirePulse { us }
            }
            #[cfg(feature = "instrument")]
            kind::WIRE_TRAIN => match *body {
                [g0, g1, breaks, ref announce @ ..] => {
                    let gap_us = u16::from_le_bytes([g0, g1]);
                    if gap_us == 0 || breaks == 0 {
                        return Err(OutOfRange);
                    }
                    if announce.is_empty() {
                        return Err(Short);
                    }
                    Request::WireTrain {
                        gap_us,
                        breaks,
                        announce,
                    }
                }
                _ => return Err(Short),
            },
            #[cfg(feature = "instrument")]
            kind::WIRE_BAUD => {
                exact(body, 4)?;
                let &[b0, b1, b2, b3] = body else {
                    return Err(Short);
                };
                Request::WireBaud {
                    bps: u32::from_le_bytes([b0, b1, b2, b3]),
                }
            }
            #[cfg(feature = "instrument")]
            kind::EDGE_DRAIN => {
                exact(body, 1)?;
                let &[max] = body else {
                    return Err(Short);
                };
                Request::EdgeDrain { max }
            }
            #[cfg(feature = "instrument")]
            kind::CAPTURE_RESET => {
                exact(body, 0)?;
                Request::CaptureReset
            }
            #[cfg(feature = "instrument")]
            kind::ADAPTER_PANIC => {
                exact(body, 0)?;
                Request::AdapterPanic
            }
            0x80..=0xFF => return Err(DecodeError::WrongDirection),
            _ => return Err(DecodeError::UnknownKind),
        })
    }

    /// The request's kind.
    pub const fn kind(&self) -> u8 {
        match self {
            Request::GetInfo => kind::GET_INFO,
            Request::Rails { .. } => kind::RAILS,
            Request::AdapterIap => kind::ADAPTER_IAP,
            Request::SetBus { .. } => kind::SET_BUS,
            Request::OscExchange { .. } => kind::OSC_EXCHANGE,
            Request::OscStream { .. } => kind::OSC_STREAM,
            Request::OscRescue => kind::OSC_RESCUE,
            Request::OscDeadline { .. } => kind::OSC_DEADLINE,
            Request::TbExchange { .. } => kind::TB_EXCHANGE,
            #[cfg(feature = "instrument")]
            Request::WireSend { .. } => kind::WIRE_SEND,
            #[cfg(feature = "instrument")]
            Request::WireBurst { .. } => kind::WIRE_BURST,
            #[cfg(feature = "instrument")]
            Request::WirePulse { .. } => kind::WIRE_PULSE,
            #[cfg(feature = "instrument")]
            Request::WireTrain { .. } => kind::WIRE_TRAIN,
            #[cfg(feature = "instrument")]
            Request::WireBaud { .. } => kind::WIRE_BAUD,
            #[cfg(feature = "instrument")]
            Request::EdgeDrain { .. } => kind::EDGE_DRAIN,
            #[cfg(feature = "instrument")]
            Request::CaptureReset => kind::CAPTURE_RESET,
            #[cfg(feature = "instrument")]
            Request::AdapterPanic => kind::ADAPTER_PANIC,
        }
    }

    /// The variable end of the body, a payload, data or bytes, with its offset
    /// in the body. `None` for a kind with a fixed body.
    pub fn tail(&self) -> Option<Tail<'a>> {
        let (at, bytes) = match *self {
            Request::OscExchange { payload, .. } => (OSC_PAYLOAD_AT, payload),
            Request::OscStream { payload, .. } => (STREAM_PAYLOAD_AT, payload),
            Request::TbExchange { data, .. } => (TB_DATA_AT, data),
            #[cfg(feature = "instrument")]
            Request::WireSend { bytes } => (0, bytes),
            #[cfg(feature = "instrument")]
            Request::WireBurst { frames } => (0, frames),
            #[cfg(feature = "instrument")]
            Request::WireTrain { announce, .. } => (TRAIN_ANNOUNCE_AT, announce),
            _ => return None,
        };
        Some(Tail { at, bytes })
    }

    /// The fixed fields of the body ahead of the tail, and their count.
    fn fixed(&self) -> ([u8; TB_DATA_AT], usize) {
        let mut f = [0; TB_DATA_AT];
        let n = match *self {
            Request::Rails { state, mask } => put(&mut f, &[state, mask]),
            Request::SetBus { mode, bps } => {
                let [b0, b1, b2, b3] = bps.to_le_bytes();
                put(&mut f, &[mode.as_byte(), b0, b1, b2, b3])
            }
            Request::OscExchange { id, inst, .. } => put(&mut f, &[id, inst]),
            Request::OscStream {
                window_us,
                id,
                inst,
                ..
            } => {
                let [w0, w1, w2, w3] = window_us.to_le_bytes();
                put(&mut f, &[w0, w1, w2, w3, id, inst])
            }
            Request::OscDeadline { us } => put(&mut f, &us.to_le_bytes()),
            Request::TbExchange {
                expect,
                cmd,
                addr,
                flags,
                ..
            } => {
                let [w0, w1, w2, w3] = expect.window_us().to_le_bytes();
                let [a0, a1, a2, _] = addr.to_le_bytes();
                put(
                    &mut f,
                    &[expect.as_byte(), w0, w1, w2, w3, cmd, a0, a1, a2, flags],
                )
            }
            #[cfg(feature = "instrument")]
            Request::WirePulse { us } => put(&mut f, &us.to_le_bytes()),
            #[cfg(feature = "instrument")]
            Request::WireTrain { gap_us, breaks, .. } => {
                let [g0, g1] = gap_us.to_le_bytes();
                put(&mut f, &[g0, g1, breaks])
            }
            #[cfg(feature = "instrument")]
            Request::WireBaud { bps } => put(&mut f, &bps.to_le_bytes()),
            #[cfg(feature = "instrument")]
            Request::EdgeDrain { max } => put(&mut f, &[max]),
            _ => 0,
        };
        (f, n)
    }

    /// The fields the parser would refuse.
    fn check(&self) -> Result<(), EncodeError> {
        let ok = match *self {
            Request::Rails { state, mask } => (state | mask) & !RAIL_BITS == 0,
            Request::OscStream { window_us, .. } => window_us != 0,
            Request::TbExchange { expect, addr, .. } => {
                addr <= TB_ADDR_MAX && expect_of(expect.as_byte(), expect.window_us()).is_ok()
            }
            #[cfg(feature = "instrument")]
            Request::WireSend { bytes } => !bytes.is_empty(),
            #[cfg(feature = "instrument")]
            Request::WireBurst { frames } => burst(frames).is_ok(),
            #[cfg(feature = "instrument")]
            Request::WirePulse { us } => us != 0,
            #[cfg(feature = "instrument")]
            Request::WireTrain {
                gap_us,
                breaks,
                announce,
            } => gap_us != 0 && breaks != 0 && !announce.is_empty(),
            _ => true,
        };
        if ok {
            Ok(())
        } else {
            Err(EncodeError::OutOfRange)
        }
    }

    /// The length of the whole record, header included. A client checks it
    /// against INFO's `max_request` (adapter-protocol sec 5).
    pub fn encoded_len(&self) -> usize {
        let tail = self.tail().map_or(0, |t| t.bytes.len());
        envelope::HEADER + self.fixed().1 + tail
    }

    /// Builds the request record on `seq` at the front of `dst` and returns
    /// its length.
    ///
    /// # Errors
    ///
    /// [`EncodeError::ReservedSeq`] for `seq` 0xFFFF;
    /// [`EncodeError::OutOfRange`] for a field the parser refuses, such as
    /// an `addr` past 24 bits or a window of 0;
    /// [`EncodeError::TooLong`] for a record past 65537 bytes;
    /// [`EncodeError::DoesNotFit`] when `dst` is shorter than the record.
    pub fn encode(&self, dst: &mut [u8], seq: u16) -> Result<usize, EncodeError> {
        if seq == SEQ_NONE {
            return Err(EncodeError::ReservedSeq);
        }
        self.check()?;
        let (f, n) = self.fixed();
        let fixed = f.get(..n).unwrap_or_default();
        let tail = self.tail().map_or(&[][..], |t| t.bytes);
        let body = envelope::open(dst, self.kind(), seq, n + tail.len())?;
        let (head, rest) = body
            .split_at_mut_checked(n)
            .ok_or(EncodeError::DoesNotFit)?;
        head.copy_from_slice(fixed);
        rest.copy_from_slice(tail);
        Ok(envelope::HEADER + n + tail.len())
    }
}

/// Copies `src` to the front of `f` and returns its length.
fn put(f: &mut [u8; TB_DATA_AT], src: &[u8]) -> usize {
    for (d, s) in f.iter_mut().zip(src) {
        *d = *s;
    }
    src.len()
}
