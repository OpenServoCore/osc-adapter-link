//! Every length and range limit holds at its edge and is refused one past it.

use osc_adapter_protocol::code::Expect;
use osc_adapter_protocol::envelope::{self, HEADER, SEQ_NONE};
use osc_adapter_protocol::kind;
use osc_adapter_protocol::request::Request;
use osc_adapter_protocol::response::{self, TbHead};
use osc_adapter_protocol::result::{Encode, Info};
use osc_adapter_protocol::{DecodeError, EncodeError, FramingError};

/// The longest record, `2 + 0xFFFF`, and its body.
const MAX_RECORD: usize = 65537;
const MAX_BODY: usize = MAX_RECORD - HEADER;

/// A result of `n` raw bytes.
struct Raw(usize);

impl Encode for Raw {
    fn encode(&self, dst: &mut [u8]) -> Result<usize, EncodeError> {
        dst.get_mut(..self.0)
            .ok_or(EncodeError::DoesNotFit)?
            .fill(0xA5);
        Ok(self.0)
    }
}

#[test]
fn a_body_of_65532_bytes_builds_and_one_more_is_too_long() {
    let big = vec![0x5Au8; MAX_BODY + 8];
    let mut out = vec![0u8; MAX_RECORD + 16];
    let exchange = |n: usize| Request::OscExchange {
        id: 1,
        inst: 0x10,
        payload: &big[..n - 2],
    };

    assert_eq!(exchange(MAX_BODY).encode(&mut out, 1), Ok(MAX_RECORD));
    assert_eq!(out[..2], [0xFF, 0xFF]);
    let (rec, used) = envelope::split(&out, MAX_RECORD).unwrap().unwrap();
    assert_eq!((used, rec.body.len()), (MAX_RECORD, MAX_BODY));
    assert_eq!(
        exchange(MAX_BODY + 1).encode(&mut out, 1),
        Err(EncodeError::TooLong)
    );

    assert_eq!(
        response::done(&mut out, 1, kind::GET_INFO, &Raw(MAX_BODY - 1)),
        Ok(MAX_RECORD)
    );
    assert_eq!(
        response::done(&mut out, 1, kind::GET_INFO, &Raw(MAX_BODY)),
        Err(EncodeError::TooLong)
    );

    let osc =
        |n: usize, out: &mut [u8]| response::osc_frame(out, 1, 0, 1, 0x80, big[..n - 3].into());
    assert_eq!(osc(MAX_BODY, &mut out), Ok(MAX_RECORD));
    assert_eq!(osc(MAX_BODY + 1, &mut out), Err(EncodeError::TooLong));

    let tb = |n: usize, out: &mut [u8]| {
        response::tb_frame(out, 1, 0, TbHead::default(), big[..n - 7].into())
    };
    assert_eq!(tb(MAX_BODY, &mut out), Ok(MAX_RECORD));
    assert_eq!(tb(MAX_BODY + 1, &mut out), Err(EncodeError::TooLong));

    let too_long = Err(EncodeError::TooLong);
    let room = |n: usize, out: &mut [u8]| response::osc_frame_room(out, n).map(|r| r.len());
    assert_eq!(room(MAX_BODY - 3, &mut out), Ok(MAX_BODY - 3));
    assert_eq!(room(MAX_BODY - 2, &mut out), too_long);
    assert_eq!(room(usize::MAX, &mut out), too_long);
    let seal = |n: usize, out: &mut [u8]| response::osc_frame_seal(out, 1, 0, 1, 0x80, n);
    assert_eq!(seal(MAX_BODY - 3, &mut out), Ok(MAX_RECORD));
    assert_eq!(seal(MAX_BODY - 2, &mut out), too_long);
    assert_eq!(seal(usize::MAX, &mut out), too_long);

    let room = |n: usize, out: &mut [u8]| response::tb_frame_room(out, n).map(|r| r.len());
    assert_eq!(room(MAX_BODY - 7, &mut out), Ok(MAX_BODY - 7));
    assert_eq!(room(MAX_BODY - 6, &mut out), too_long);
    let seal = |n: usize, out: &mut [u8]| response::tb_frame_seal(out, 1, 0, TbHead::default(), n);
    assert_eq!(seal(MAX_BODY - 7, &mut out), Ok(MAX_RECORD));
    assert_eq!(seal(MAX_BODY - 6, &mut out), too_long);
}

#[test]
fn too_long_is_reported_before_does_not_fit() {
    let big = vec![0u8; MAX_BODY - 1];
    let req = Request::OscExchange {
        id: 1,
        inst: 0x10,
        payload: &big,
    };
    assert_eq!(req.encode(&mut [0u8; 8], 1), Err(EncodeError::TooLong));
    assert_eq!(req.encoded_len(), MAX_RECORD + 1);
}

#[test]
fn split_takes_a_record_of_max_bytes_and_refuses_max_plus_one_on_its_len() {
    let mut out = [0u8; 32];
    let n = Request::OscRescue.encode(&mut out, 3).unwrap();
    assert_eq!(n, HEADER);
    assert!(matches!(envelope::split(&out[..n], n), Ok(Some((_, 5)))));
    assert_eq!(
        envelope::split(&out[..n], n - 1),
        Err(FramingError::TooLong)
    );
    assert_eq!(
        envelope::split(&out[..2], n - 1),
        Err(FramingError::TooLong)
    );
    assert_eq!(envelope::split(&out[..2], n), Ok(None));
    assert_eq!(
        envelope::split(&[0xFF, 0xFF], MAX_RECORD - 1),
        Err(FramingError::TooLong)
    );
    assert_eq!(envelope::split(&[0xFF, 0xFF], MAX_RECORD), Ok(None));
}

#[test]
fn seq_0xffff_is_refused_and_0xfffe_builds() {
    let mut out = [0u8; 16];
    assert_eq!(
        Request::GetInfo.encode(&mut out, SEQ_NONE),
        Err(EncodeError::ReservedSeq)
    );
    assert_eq!(Request::GetInfo.encode(&mut out, 0xFFFE), Ok(HEADER));
    assert_eq!(out[..HEADER], [3, 0, kind::GET_INFO, 0xFE, 0xFF]);
}

#[test]
fn an_address_of_24_bits_builds_and_2_pow_24_is_out_of_range() {
    let mut out = [0u8; 32];
    let tb = |addr: u32| Request::TbExchange {
        expect: Expect::None,
        cmd: 0,
        addr,
        flags: 0,
        data: &[],
    };
    assert_eq!(tb(0xFF_FFFF).encode(&mut out, 1), Ok(HEADER + 10));
    assert_eq!(out[HEADER + 6..HEADER + 9], [0xFF, 0xFF, 0xFF]);
    assert_eq!(
        tb(1 << 24).encode(&mut out, 1),
        Err(EncodeError::OutOfRange)
    );

    let head = |addr: u32| TbHead {
        addr,
        ..TbHead::default()
    };
    assert_eq!(
        response::tb_frame(&mut out, 1, 0, head(0xFF_FFFF), (&[][..]).into()),
        Ok(HEADER + 7)
    );
    assert_eq!(
        response::tb_frame(&mut out, 1, 0, head(1 << 24), (&[][..]).into()),
        Err(EncodeError::OutOfRange)
    );
    assert_eq!(
        response::tb_frame_seal(&mut out, 1, 0, head(0xFF_FFFF), 0),
        Ok(HEADER + 7)
    );
    assert_eq!(
        response::tb_frame_seal(&mut out, 1, 0, head(1 << 24), 0),
        Err(EncodeError::OutOfRange)
    );
}

#[test]
fn a_window_of_0_is_refused_for_one_collect_and_osc_stream() {
    let mut out = [0u8; 32];
    let tb = |expect| Request::TbExchange {
        expect,
        cmd: 0,
        addr: 0,
        flags: 0,
        data: &[],
    };
    let stream = |window_us| Request::OscStream {
        window_us,
        id: 1,
        inst: 0x10,
        payload: &[],
    };
    for req in [
        tb(Expect::One { window_us: 0 }),
        tb(Expect::Collect { window_us: 0 }),
        stream(0),
    ] {
        assert_eq!(
            req.encode(&mut out, 1),
            Err(EncodeError::OutOfRange),
            "{req:?}"
        );
    }
    for req in [
        tb(Expect::One { window_us: 1 }),
        tb(Expect::Collect { window_us: 1 }),
        stream(1),
    ] {
        let n = req.encode(&mut out, 1).unwrap();
        let (rec, _) = envelope::split(&out[..n], n).unwrap().unwrap();
        assert_eq!(Request::parse(rec.kind, rec.body), Ok(req));
    }

    let body = |e: u8, w: u8| [e, w, 0, 0, 0, 0, 0, 0, 0, 0];
    for (e, w) in [(0, 1), (1, 0), (2, 0), (3, 1)] {
        assert_eq!(
            Request::parse(kind::TB_EXCHANGE, &body(e, w)),
            Err(DecodeError::OutOfRange),
            "expect {e} window {w}"
        );
    }
    assert_eq!(
        Request::parse(kind::OSC_STREAM, &[0, 0, 0, 0, 1, 0x10]),
        Err(DecodeError::OutOfRange)
    );
}

#[test]
fn max_window_us_is_the_longest_window_under_2_pow_31_ticks() {
    for ticks_per_us in [1u32, 18, 48, 144, 1000] {
        let mut info = Info::default();
        info.ticks_per_us = ticks_per_us;
        let w = info.max_window_us();
        assert!(u64::from(w) * u64::from(ticks_per_us) <= u64::from(u32::MAX / 2));
        assert!(u64::from(w + 1) * u64::from(ticks_per_us) > u64::from(u32::MAX / 2));
    }
    let mut info = Info::default();
    info.ticks_per_us = 18;
    assert_eq!(info.max_window_us(), 119_304_647);
    info.ticks_per_us = 0;
    assert_eq!(info.max_window_us(), u32::MAX);
}

#[cfg(feature = "instrument")]
#[test]
fn edge_lists_of_255_build_and_256_are_out_of_range() {
    use osc_adapter_protocol::result::{EdgeLists, Edges};

    let ticks: Vec<u16> = (0..256).collect();
    let mut out = vec![0u8; 7 + 4 * 256];
    let lists = |falls: usize, rises: usize| {
        let mut e = EdgeLists::default();
        e.falls = &ticks[..falls];
        e.rises = &ticks[..rises];
        e
    };
    assert_eq!(lists(255, 255).encode(&mut out), Ok(7 + 4 * 255));
    let edges = Edges::parse(&out).unwrap();
    assert_eq!((edges.falls.len(), edges.rises.len()), (255, 255));
    assert_eq!(edges.rises.get(254), Some(254));
    assert_eq!(edges.rises.get(255), None);
    assert_eq!(lists(256, 0).encode(&mut out), Err(EncodeError::OutOfRange));
    assert_eq!(lists(0, 256).encode(&mut out), Err(EncodeError::OutOfRange));
}
