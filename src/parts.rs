/// Bytes in one or two pieces: a slice, or a region that wraps the end of a
/// ring. The bytes are `head` followed by `tail`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Parts<'a> {
    /// The first piece.
    pub head: &'a [u8],
    /// The second piece, empty for bytes in one piece.
    pub tail: &'a [u8],
}

impl Parts<'_> {
    /// The length of both pieces together.
    pub const fn len(&self) -> usize {
        self.head.len() + self.tail.len()
    }

    /// True when both pieces are empty.
    pub const fn is_empty(&self) -> bool {
        self.head.is_empty() && self.tail.is_empty()
    }
}

impl<'a> From<&'a [u8]> for Parts<'a> {
    fn from(bytes: &'a [u8]) -> Self {
        Parts {
            head: bytes,
            tail: &[],
        }
    }
}

#[cfg(feature = "dma-buffers")]
impl<'a> From<dma_buffers::ring::Region<'a, u8>> for Parts<'a> {
    /// The bytes of a region of a DMA ring, in place. A region that wraps the
    /// end of the ring gives two pieces.
    fn from(region: dma_buffers::ring::Region<'a, u8>) -> Self {
        let (head, tail) = region.segments();
        Parts { head, tail }
    }
}

/// The variable end of a request body: where it starts in the body, and its
/// bytes. An adapter names the bytes by their place in its buffer and copies
/// none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Tail<'a> {
    /// The offset of the bytes in the body.
    pub at: usize,
    /// The bytes.
    pub bytes: &'a [u8],
}
