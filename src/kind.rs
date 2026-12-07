//! The record kinds, and what each request kind needs to be admitted.
//!
//! Requests use kinds `0x00..=0x7F` and responses `0x80..=0xFF`. Both sets
//! grow within a version (adapter-protocol sec 4), so kinds are constants and
//! not an enum.

use crate::code::{BusMode, ErrorCode, Features};

/// GET_INFO: the adapter's version, features, limits, bus state and health
/// (adapter-protocol sec 5).
pub const GET_INFO: u8 = 0x00;
/// RAILS: drives or reads the adapter's target power rails (adapter-protocol
/// sec 5).
pub const RAILS: u8 = 0x01;
/// ADAPTER_IAP: hands the adapter to its resident loader (adapter-protocol
/// sec 5).
pub const ADAPTER_IAP: u8 = 0x02;
/// SET_BUS: sets the bus mode and rate together (adapter-protocol sec 6).
pub const SET_BUS: u8 = 0x10;
/// OSC_EXCHANGE: one osc instruction and the replies it owes
/// (adapter-protocol sec 7).
pub const OSC_EXCHANGE: u8 = 0x20;
/// OSC_RESCUE: the rescue pulse, then the bus at 500000 (adapter-protocol
/// sec 7).
pub const OSC_RESCUE: u8 = 0x21;
/// OSC_DEADLINE: sets the response deadline the reply windows are sized from
/// (adapter-protocol sec 7).
pub const OSC_DEADLINE: u8 = 0x22;
/// OSC_STREAM: one osc instruction that arms a telemetry burst, collected in
/// one window (adapter-protocol sec 7).
pub const OSC_STREAM: u8 = 0x23;
/// TB_EXCHANGE: one tinyboot frame and the replies it draws
/// (adapter-protocol sec 8).
pub const TB_EXCHANGE: u8 = 0x30;
/// WIRE_SEND: one break, then raw bytes (adapter-protocol sec 9).
pub const WIRE_SEND: u8 = 0x60;
/// WIRE_BURST: frames back to back, each after its own break
/// (adapter-protocol sec 9).
pub const WIRE_BURST: u8 = 0x61;
/// WIRE_PULSE: the wire held low for a given width (adapter-protocol sec 9).
pub const WIRE_PULSE: u8 = 0x62;
/// WIRE_TRAIN: an announce frame, then bare breaks on a grid
/// (adapter-protocol sec 9).
pub const WIRE_TRAIN: u8 = 0x63;
/// WIRE_BAUD: the adapter's UART at any rate (adapter-protocol sec 9).
pub const WIRE_BAUD: u8 = 0x64;
/// EDGE_DRAIN: the captured wire edges (adapter-protocol sec 9).
pub const EDGE_DRAIN: u8 = 0x65;
/// CAPTURE_RESET: clears the edge capture and its overflow flag
/// (adapter-protocol sec 9).
pub const CAPTURE_RESET: u8 = 0x66;
/// ADAPTER_PANIC: makes the adapter panic, and the panic resets it
/// (adapter-protocol sec 9).
pub const ADAPTER_PANIC: u8 = 0x67;

/// FRAME: one clean frame received from the bus (adapter-protocol sec 3).
pub const FRAME: u8 = 0x80;
/// DONE: the request's kind and its result, the last record of a request
/// (adapter-protocol sec 3).
pub const DONE: u8 = 0x81;
/// ERROR: the request's kind and a code, the last record of a request that
/// failed (adapter-protocol sec 3).
pub const ERROR: u8 = 0x82;

/// How the adapter schedules a request kind (adapter-protocol sec 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub enum Class {
    /// Answered at once, whether or not the bus is busy.
    Immediate,
    /// Owns the bus until its DONE, one at a time.
    Bus,
}

/// What a request kind needs: its class and the feature bits it depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct KindInfo {
    /// Immediate or bus.
    pub class: Class,
    /// The [`Features`] bits the kind needs, 0 for none.
    pub feature: u16,
}

/// The class and feature of a request kind, `None` for a kind version 1 does
/// not define (adapter-protocol sec 3).
pub const fn info(kind: u8) -> Option<KindInfo> {
    let (class, feature) = match kind {
        GET_INFO => (Class::Immediate, 0),
        RAILS => (Class::Immediate, Features::RAILS),
        ADAPTER_IAP => (Class::Bus, Features::ADAPTER_IAP),
        SET_BUS | OSC_EXCHANGE | OSC_RESCUE | OSC_DEADLINE | OSC_STREAM => (Class::Bus, 0),
        TB_EXCHANGE => (Class::Bus, Features::TINYBOOT),
        WIRE_SEND..=WIRE_BAUD => (Class::Bus, Features::INSTRUMENT),
        EDGE_DRAIN..=ADAPTER_PANIC => (Class::Immediate, Features::INSTRUMENT),
        _ => return None,
    };
    Some(KindInfo { class, feature })
}

/// The admission checks ahead of the body, in the spec's order: UNKNOWN_KIND,
/// UNSUPPORTED, WRONG_MODE (adapter-protocol sec 3 and 6).
///
/// The body is checked next, BUSY last.
///
/// # Errors
///
/// The ERROR code of the first check that fails.
pub fn admit(kind: u8, features: Features, mode: BusMode) -> Result<KindInfo, ErrorCode> {
    let k = info(kind).ok_or(ErrorCode::UnknownKind)?;
    if !features.has(k.feature) {
        return Err(ErrorCode::Unsupported);
    }
    let osc_only = matches!(kind, 0x20..=0x2F | WIRE_SEND..=WIRE_BAUD);
    let admitted = match mode {
        BusMode::Osc => kind != TB_EXCHANGE,
        BusMode::Tinyboot => !osc_only,
        _ => !osc_only && kind != TB_EXCHANGE,
    };
    if admitted {
        Ok(k)
    } else {
        Err(ErrorCode::WrongMode)
    }
}
