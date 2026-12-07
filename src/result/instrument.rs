//! The results of the instrument requests (adapter-protocol sec 9).

use super::Encode;
use crate::{DecodeError, EncodeError};

/// The result of WIRE_SEND, WIRE_BURST, WIRE_PULSE and WIRE_TRAIN, `tick(4)`:
/// the moment the adapter released the wire (adapter-protocol sec 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub struct Released {
    /// The adapter tick at the release.
    pub tick: u32,
}

impl Released {
    /// Reads a wire op's result. Bytes past its layout are ignored.
    ///
    /// # Errors
    ///
    /// [`DecodeError::Short`] for fewer than 4 bytes.
    pub fn parse(result: &[u8]) -> Result<Self, DecodeError> {
        let &b = result.first_chunk::<4>().ok_or(DecodeError::Short)?;
        Ok(Released {
            tick: u32::from_le_bytes(b),
        })
    }
}

impl Encode for Released {
    fn encode(&self, dst: &mut [u8]) -> Result<usize, EncodeError> {
        *dst.first_chunk_mut::<4>().ok_or(EncodeError::DoesNotFit)? = self.tick.to_le_bytes();
        Ok(4)
    }
}

/// A list of edge ticks in an EDGE_DRAIN result, each the low 16 bits of the
/// adapter tick, little-endian, in capture order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Ticks<'a>(&'a [u8]);

impl<'a> Ticks<'a> {
    /// The number of ticks.
    pub const fn len(&self) -> usize {
        self.0.len() / 2
    }

    /// True for no ticks.
    pub const fn is_empty(&self) -> bool {
        self.0.len() < 2
    }

    /// Tick `i`, `None` past the end.
    pub fn get(&self, i: usize) -> Option<u16> {
        let at = i.checked_mul(2)?;
        let &b = self.0.get(at..)?.first_chunk::<2>()?;
        Some(u16::from_le_bytes(b))
    }

    /// The ticks in capture order.
    pub fn iter(&self) -> impl Iterator<Item = u16> + use<'a> {
        let (pairs, _) = self.0.as_chunks::<2>();
        pairs.iter().map(|&p| u16::from_le_bytes(p))
    }
}

/// EDGE_DRAIN's result as read: `flags(1) now(4) fall_n(1) rise_n(1)
/// falls(fall_n x 2) rises(rise_n x 2)` (adapter-protocol sec 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub struct Edges<'a> {
    /// `flags` bit 0: an edge buffer lapped since the last CAPTURE_RESET.
    pub overflow: bool,
    /// The drain's own 32-bit tick, the anchor the edge ticks unwrap against.
    pub now: u32,
    /// The falling edges.
    pub falls: Ticks<'a>,
    /// The rising edges.
    pub rises: Ticks<'a>,
}

impl<'a> Edges<'a> {
    /// Reads an EDGE_DRAIN result. Bytes past the rises are ignored.
    ///
    /// # Errors
    ///
    /// [`DecodeError::Short`] for fewer bytes than the two counts name.
    pub fn parse(result: &'a [u8]) -> Result<Self, DecodeError> {
        let [flags, n0, n1, n2, n3, fall_n, rise_n, ref ticks @ ..] = *result else {
            return Err(DecodeError::Short);
        };
        let (falls, rest) = ticks
            .split_at_checked(2 * usize::from(fall_n))
            .ok_or(DecodeError::Short)?;
        let rises = rest
            .get(..2 * usize::from(rise_n))
            .ok_or(DecodeError::Short)?;
        Ok(Edges {
            overflow: flags & 1 != 0,
            now: u32::from_le_bytes([n0, n1, n2, n3]),
            falls: Ticks(falls),
            rises: Ticks(rises),
        })
    }
}

/// EDGE_DRAIN's result as built by an adapter, from its two lists of edge
/// ticks (adapter-protocol sec 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[non_exhaustive]
pub struct EdgeLists<'a> {
    /// An edge buffer lapped since the last CAPTURE_RESET.
    pub overflow: bool,
    /// The drain's own 32-bit tick.
    pub now: u32,
    /// The falling edges, at most 255.
    pub falls: &'a [u16],
    /// The rising edges, at most 255.
    pub rises: &'a [u16],
}

impl Encode for EdgeLists<'_> {
    /// # Errors
    ///
    /// [`EncodeError::OutOfRange`] for a list of more than 255 ticks;
    /// [`EncodeError::DoesNotFit`] when `dst` is too short.
    fn encode(&self, dst: &mut [u8]) -> Result<usize, EncodeError> {
        let fall_n = u8::try_from(self.falls.len()).map_err(|_| EncodeError::OutOfRange)?;
        let rise_n = u8::try_from(self.rises.len()).map_err(|_| EncodeError::OutOfRange)?;
        let n = 7 + 2 * (usize::from(fall_n) + usize::from(rise_n));
        let dst = dst.get_mut(..n).ok_or(EncodeError::DoesNotFit)?;
        let (head, ticks) = dst
            .split_first_chunk_mut::<7>()
            .ok_or(EncodeError::DoesNotFit)?;
        let [n0, n1, n2, n3] = self.now.to_le_bytes();
        *head = [u8::from(self.overflow), n0, n1, n2, n3, fall_n, rise_n];
        let (pairs, _) = ticks.as_chunks_mut::<2>();
        for (d, t) in pairs.iter_mut().zip(self.falls.iter().chain(self.rises)) {
            *d = t.to_le_bytes();
        }
        Ok(n)
    }
}
