//! A region of a DMA ring becomes `Parts` in place, across the ring's end.
#![cfg(feature = "dma-buffers")]

use dma_buffers::ring::Ring;
use osc_adapter_protocol::response::{self, TbHead};
use osc_adapter_protocol::{Parts, kind};

static mut STORAGE: [u8; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

fn ring() -> Ring<[u8; 8]> {
    // SAFETY: nothing writes `STORAGE`.
    unsafe { Ring::from_ptr(&raw const STORAGE) }
}

#[test]
fn a_region_across_the_ring_end_converts_to_two_parts() {
    let p = Parts::from(ring().region(6, 4));
    assert_eq!((p.head, p.tail), (&[6, 7][..], &[0, 1][..]));
    let p = Parts::from(ring().region(1, 3));
    assert_eq!((p.head, p.tail), (&[1, 2, 3][..], &[][..]));
}

#[test]
fn a_frame_across_the_ring_end_keeps_the_order() {
    let mut buf = [0u8; 16];
    let n = response::osc_frame(&mut buf, 7, 0, 5, 0x80, ring().region(6, 4).into()).unwrap();
    assert_eq!(buf[..n], [10, 0, kind::FRAME, 7, 0, 0, 5, 0x80, 6, 7, 0, 1]);
    let n = response::tb_frame(
        &mut buf,
        7,
        1,
        TbHead::default(),
        ring().region(7, 2).into(),
    )
    .unwrap();
    assert_eq!(
        buf[..n],
        [12, 0, kind::FRAME, 7, 0, 1, 0, 0, 0, 0, 0, 0, 7, 0]
    );
}
