//! The results DONE carries, one type per layout, each with a parser and a
//! builder.
//!
//! The parsers are tolerant, as a client is (adapter-protocol sec 4): a result
//! longer than its layout reads the known fields and ignores the rest, and
//! reserved bits are ignored. A result shorter than its layout does not
//! parse. Kinds whose DONE carries no result use `()`.

use crate::code::{BusMode, Features, Outcome};
use crate::{DecodeError, EncodeError};

/// A result that a DONE carries.
pub trait Encode {
    /// Writes the result to the front of `dst` and returns its length.
    ///
    /// # Errors
    ///
    /// [`EncodeError::DoesNotFit`] when `dst` is too short, or another
    /// [`EncodeError`] for a value the layout cannot carry.
    fn encode(&self, dst: &mut [u8]) -> Result<usize, EncodeError>;
}

impl Encode for () {
    fn encode(&self, _dst: &mut [u8]) -> Result<usize, EncodeError> {
        Ok(0)
    }
}

/// The protocol version this crate implements, INFO's first byte
/// (adapter-protocol sec 4).
pub const VERSION: u8 = 1;

/// Reads the version of an INFO of any version, its first byte
/// (adapter-protocol sec 4).
///
/// # Errors
///
/// [`DecodeError::Short`] for an empty result.
pub fn version(info: &[u8]) -> Result<u8, DecodeError> {
    info.first().copied().ok_or(DecodeError::Short)
}

/// INFO `reset` bit 0: pin reset (adapter-protocol sec 5).
pub const RESET_PIN: u8 = 1 << 0;
/// INFO `reset` bit 1: power-on reset (adapter-protocol sec 5).
pub const RESET_POWER_ON: u8 = 1 << 1;
/// INFO `reset` bit 2: software reset (adapter-protocol sec 5).
pub const RESET_SOFTWARE: u8 = 1 << 2;
/// INFO `reset` bit 3: independent watchdog reset (adapter-protocol sec 5).
pub const RESET_WATCHDOG: u8 = 1 << 3;
/// INFO `reset` bit 4: window watchdog reset (adapter-protocol sec 5).
pub const RESET_WINDOW_WATCHDOG: u8 = 1 << 4;
/// INFO `reset` bit 5: low-power reset (adapter-protocol sec 5).
pub const RESET_LOW_POWER: u8 = 1 << 5;

/// INFO `phase` 0: no phase on record. Every other value is the adapter's own
/// (adapter-protocol sec 5).
pub const PHASE_NONE: u8 = 0;

/// INFO `cause` of a panic (adapter-protocol sec 5). A RISC-V chip's code for
/// an exception has bit 31 clear, so it never equals this value.
pub const CAUSE_PANIC: u32 = 0xFFFF_FFFF;

/// Writes fields into a fixed array. Every offset is a constant once the
/// calls are inlined.
struct Writer<'a, const N: usize>(&'a mut [u8; N], usize);

impl<const N: usize> Writer<'_, N> {
    #[inline(always)]
    fn put<const K: usize>(&mut self, v: [u8; K]) {
        if let Some(d) = self.0.get_mut(self.1..self.1 + K) {
            d.copy_from_slice(&v);
        }
        self.1 += K;
    }
    #[inline(always)]
    fn u8(&mut self, v: u8) {
        self.put([v]);
    }
    #[inline(always)]
    fn u16(&mut self, v: u16) {
        self.put(v.to_le_bytes());
    }
    #[inline(always)]
    fn u32(&mut self, v: u32) {
        self.put(v.to_le_bytes());
    }
}

/// Reads fields from a fixed array, as [`Writer`] writes them.
struct Reader<'a, const N: usize>(&'a [u8; N], usize);

impl<const N: usize> Reader<'_, N> {
    #[inline(always)]
    fn get<const K: usize>(&mut self) -> [u8; K] {
        let mut v = [0; K];
        if let Some(s) = self.0.get(self.1..self.1 + K) {
            v.copy_from_slice(s);
        }
        self.1 += K;
        v
    }
    #[inline(always)]
    fn u8(&mut self) -> u8 {
        let [v] = self.get();
        v
    }
    #[inline(always)]
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.get())
    }
    #[inline(always)]
    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.get())
    }
}

/// Adapter health, the end of INFO: `reset(1) phase(1) crash_seq(4) cause(4)
/// pc(4) addr(4) crystal_fail(4) resets(4) uptime_ms(4)` (adapter-protocol
/// sec 5).
///
/// An adapter without these facts, such as a simulator, reports zeros.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub struct Diag {
    /// The reset-cause bits read at the adapter's boot (`RESET_*`).
    pub reset: u8,
    /// Where the adapter's main loop stood when that reset hit, in the
    /// adapter's own values, or [`PHASE_NONE`].
    pub phase: u8,
    /// The number of exceptions trapped and panics, 0 for none on record.
    pub crash_seq: u32,
    /// The chip's code for the last trapped exception, or [`CAUSE_PANIC`].
    pub cause: u32,
    /// The address of the instruction that trapped. For a panic, the return
    /// address in the code that panicked. 0 when unknown.
    pub pc: u32,
    /// The faulting address or other value the trap reports. For a panic,
    /// the return address in the core panic function. 0 when unknown.
    pub addr: u32,
    /// Crystal start failures.
    pub crystal_fail: u32,
    /// Resets since the last power-on.
    pub resets: u32,
    /// Time since boot. It wraps at about 49 days.
    pub uptime_ms: u32,
}

impl Diag {
    /// The length of the diag fields.
    pub const LEN: usize = 30;
}

/// GET_INFO's result (adapter-protocol sec 5): `version(1) features(2)
/// ticks_per_us(4) max_request(2) max_response(2) max_tb_payload(2) mode(1)
/// bps(4) deadline_us(2) diag(30)`.
///
/// [`Info::default`] has `version` [`VERSION`] and every other field 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub struct Info {
    /// The protocol version, [`VERSION`] for an INFO that parses.
    pub version: u8,
    /// The features the adapter has.
    pub features: Features,
    /// Adapter ticks per microsecond, the unit of every tick in a result.
    pub ticks_per_us: u32,
    /// The longest request the adapter accepts, `2 + len`.
    pub max_request: u16,
    /// The longest response the adapter sends, `2 + len`.
    pub max_response: u16,
    /// The longest tinyboot data in one frame, either direction. 0 without
    /// [`Features::TINYBOOT`].
    pub max_tb_payload: u16,
    /// The bus mode the session inherited.
    pub mode: BusMode,
    /// The bus rate in bits per second.
    pub bps: u32,
    /// The response deadline the reply windows are sized from.
    pub deadline_us: u16,
    /// Adapter health.
    pub diag: Diag,
}

impl Default for Info {
    fn default() -> Self {
        Info {
            version: VERSION,
            features: Features::default(),
            ticks_per_us: 0,
            max_request: 0,
            max_response: 0,
            max_tb_payload: 0,
            mode: BusMode::default(),
            bps: 0,
            deadline_us: 0,
            diag: Diag::default(),
        }
    }
}

impl Info {
    /// The length of a version 1 INFO.
    pub const LEN: usize = 20 + Diag::LEN;

    /// Reads a version 1 INFO. Bytes past its layout are ignored.
    ///
    /// # Errors
    ///
    /// [`DecodeError::Version`] when the first byte is not [`VERSION`];
    /// [`DecodeError::Short`] for fewer than [`Info::LEN`] bytes.
    pub fn parse(result: &[u8]) -> Result<Self, DecodeError> {
        let v = version(result)?;
        if v != VERSION {
            return Err(DecodeError::Version(v));
        }
        let b = result
            .first_chunk::<{ Info::LEN }>()
            .ok_or(DecodeError::Short)?;
        let mut r = Reader(b, 0);
        Ok(Info {
            version: r.u8(),
            features: Features(r.u16()),
            ticks_per_us: r.u32(),
            max_request: r.u16(),
            max_response: r.u16(),
            max_tb_payload: r.u16(),
            mode: BusMode::from_byte(r.u8()),
            bps: r.u32(),
            deadline_us: r.u16(),
            diag: Diag {
                reset: r.u8(),
                phase: r.u8(),
                crash_seq: r.u32(),
                cause: r.u32(),
                pc: r.u32(),
                addr: r.u32(),
                crystal_fail: r.u32(),
                resets: r.u32(),
                uptime_ms: r.u32(),
            },
        })
    }

    /// The longest `window_us` the adapter accepts, under 2^31 ticks
    /// (adapter-protocol sec 3).
    pub fn max_window_us(&self) -> u32 {
        (u32::MAX / 2)
            .checked_div(self.ticks_per_us)
            .unwrap_or(u32::MAX)
    }
}

impl Encode for Info {
    fn encode(&self, dst: &mut [u8]) -> Result<usize, EncodeError> {
        let dst = dst
            .first_chunk_mut::<{ Info::LEN }>()
            .ok_or(EncodeError::DoesNotFit)?;
        let mut w = Writer(dst, 0);
        w.u8(self.version);
        w.u16(self.features.0);
        w.u32(self.ticks_per_us);
        w.u16(self.max_request);
        w.u16(self.max_response);
        w.u16(self.max_tb_payload);
        w.u8(self.mode.as_byte());
        w.u32(self.bps);
        w.u16(self.deadline_us);
        let d = &self.diag;
        w.u8(d.reset);
        w.u8(d.phase);
        for v in [
            d.crash_seq,
            d.cause,
            d.pc,
            d.addr,
            d.crystal_fail,
            d.resets,
            d.uptime_ms,
        ] {
            w.u32(v);
        }
        Ok(Info::LEN)
    }
}

/// An exchange's result (adapter-protocol sec 7): `outcome(1) slot(1)
/// tick(4) frames(2) garble(2) flags(1) laps(2)`. OSC_EXCHANGE, OSC_STREAM,
/// OSC_RESCUE and TB_EXCHANGE answer with it.
///
/// `slot` is 0 unless the outcome is TIMEOUT, and `flags` bits 1 to 7 are
/// reserved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub struct Exchange {
    /// How the exchange ended.
    pub outcome: Outcome,
    /// The adapter tick at which the exchange finished.
    pub tick: u32,
    /// Clean frames delivered.
    pub frames: u16,
    /// Received bytes that formed no clean frame.
    pub garble: u16,
    /// `flags` bit 0: garble arrived after the last clean frame.
    pub trailing: bool,
    /// Whole receive buffers lost before the adapter read them.
    pub laps: u16,
}

impl Exchange {
    /// The length of an exchange result.
    pub const LEN: usize = 13;

    /// Reads an exchange result. Bytes past its layout are ignored.
    ///
    /// # Errors
    ///
    /// [`DecodeError::Short`] for fewer than [`Exchange::LEN`] bytes.
    pub fn parse(result: &[u8]) -> Result<Self, DecodeError> {
        let b = result
            .first_chunk::<{ Exchange::LEN }>()
            .ok_or(DecodeError::Short)?;
        let mut r = Reader(b, 0);
        let (o, slot) = (r.u8(), r.u8());
        let outcome = match o {
            0 => Outcome::Sent,
            1 => Outcome::Complete,
            2 => Outcome::Timeout { slot },
            o => Outcome::Other(o),
        };
        Ok(Exchange {
            outcome,
            tick: r.u32(),
            frames: r.u16(),
            garble: r.u16(),
            trailing: r.u8() & 1 != 0,
            laps: r.u16(),
        })
    }
}

impl Encode for Exchange {
    fn encode(&self, dst: &mut [u8]) -> Result<usize, EncodeError> {
        let dst = dst
            .first_chunk_mut::<{ Exchange::LEN }>()
            .ok_or(EncodeError::DoesNotFit)?;
        let slot = match self.outcome {
            Outcome::Timeout { slot } => slot,
            _ => 0,
        };
        let mut w = Writer(dst, 0);
        w.u8(self.outcome.as_byte());
        w.u8(slot);
        w.u32(self.tick);
        w.u16(self.frames);
        w.u16(self.garble);
        w.u8(u8::from(self.trailing));
        w.u16(self.laps);
        Ok(Exchange::LEN)
    }
}

/// SET_BUS's result, `mode(1) bps(4)`: the bus state after the switch
/// (adapter-protocol sec 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub struct BusState {
    /// The bus mode.
    pub mode: BusMode,
    /// The bus rate in bits per second.
    pub bps: u32,
}

impl BusState {
    /// Reads a SET_BUS result. Bytes past its layout are ignored.
    ///
    /// # Errors
    ///
    /// [`DecodeError::Short`] for fewer than 5 bytes.
    pub fn parse(result: &[u8]) -> Result<Self, DecodeError> {
        match *result {
            [m, b0, b1, b2, b3, ..] => Ok(BusState {
                mode: BusMode::from_byte(m),
                bps: u32::from_le_bytes([b0, b1, b2, b3]),
            }),
            _ => Err(DecodeError::Short),
        }
    }
}

impl Encode for BusState {
    fn encode(&self, dst: &mut [u8]) -> Result<usize, EncodeError> {
        let d = dst.first_chunk_mut::<5>().ok_or(EncodeError::DoesNotFit)?;
        let [b0, b1, b2, b3] = self.bps.to_le_bytes();
        *d = [self.mode.as_byte(), b0, b1, b2, b3];
        Ok(5)
    }
}

/// RAILS's result, `state(1)`: the rails after the change, bit 0 3V3 and bit
/// 1 5V (adapter-protocol sec 5). The other bits are reserved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub struct RailState(pub u8);

impl RailState {
    /// Bit 0: the 3V3 rail.
    pub const V3V3: u8 = 1 << 0;
    /// Bit 1: the 5V rail.
    pub const V5: u8 = 1 << 1;

    /// True when the 3V3 rail is on.
    pub const fn v3v3(self) -> bool {
        self.0 & Self::V3V3 != 0
    }

    /// True when the 5V rail is on.
    pub const fn v5(self) -> bool {
        self.0 & Self::V5 != 0
    }

    /// Reads a RAILS result. Bytes past its layout are ignored.
    ///
    /// # Errors
    ///
    /// [`DecodeError::Short`] for an empty result.
    pub fn parse(result: &[u8]) -> Result<Self, DecodeError> {
        result
            .first()
            .map(|&s| RailState(s))
            .ok_or(DecodeError::Short)
    }
}

impl Encode for RailState {
    fn encode(&self, dst: &mut [u8]) -> Result<usize, EncodeError> {
        *dst.first_mut().ok_or(EncodeError::DoesNotFit)? = self.0;
        Ok(1)
    }
}

#[cfg(feature = "instrument")]
mod instrument;
#[cfg(feature = "instrument")]
pub use instrument::{EdgeLists, Edges, Released, Ticks};
