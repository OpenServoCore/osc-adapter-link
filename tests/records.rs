//! Record layouts, the stream split, admission and the strict request
//! parser.

use osc_adapter_protocol::code::{BusMode, ErrorCode, Features};
use osc_adapter_protocol::envelope::{self, KIND_NONE, Record, SEQ_NONE};
use osc_adapter_protocol::kind::{self, Class};
use osc_adapter_protocol::request::Request;
use osc_adapter_protocol::response::{self, Response, TbHead};
use osc_adapter_protocol::result::{Info, RailState};
use osc_adapter_protocol::{DecodeError, EncodeError, FramingError, Parts};

#[test]
fn responses_carry_the_envelope() {
    let mut buf = [0u8; 32];
    let n = response::error(&mut buf, 0x1234, kind::OSC_EXCHANGE, ErrorCode::Busy).unwrap();
    assert_eq!(
        buf[..n],
        [5, 0, kind::ERROR, 0x34, 0x12, kind::OSC_EXCHANGE, 0x04]
    );
    let mut rails = RailState::default();
    rails.0 = 0b01;
    let n = response::done(&mut buf, 7, kind::RAILS, &rails).unwrap();
    assert_eq!(buf[..n], [5, 0, kind::DONE, 7, 0, kind::RAILS, 0b01]);
    let n = response::osc_frame(&mut buf, 7, 0, 5, 0x80, (&[1, 2, 3][..]).into()).unwrap();
    assert_eq!(buf[..n], [9, 0, kind::FRAME, 7, 0, 0, 5, 0x80, 1, 2, 3]);
}

#[test]
fn tb_frame_lays_out_the_tinyboot_body() {
    let mut buf = [0u8; 32];
    let head = TbHead {
        cmd: 3,
        status: 2,
        addr: 0x08_0400,
        flags: 0x80,
    };
    let n = response::tb_frame(&mut buf, 7, 1, head, (&[0xDE, 0xAD][..]).into()).unwrap();
    assert_eq!(
        buf[..n],
        [
            12,
            0,
            kind::FRAME,
            7,
            0,
            1,
            3,
            2,
            0x00,
            0x04,
            0x08,
            0x80,
            0xDE,
            0xAD
        ]
    );
}

#[test]
fn a_frame_in_two_parts_keeps_their_order() {
    let mut buf = [0u8; 16];
    let parts = Parts {
        head: &[6, 7],
        tail: &[0, 1],
    };
    let n = response::osc_frame(&mut buf, 7, 0, 5, 0x80, parts).unwrap();
    assert_eq!(buf[..n], [10, 0, kind::FRAME, 7, 0, 0, 5, 0x80, 6, 7, 0, 1]);
    assert_eq!((parts.len(), parts.is_empty()), (4, false));
    assert!(Parts::default().is_empty());
}

/// A payload copied into the record's own room, then sealed, gives the
/// record the one-call builder gives. The room holds stale bytes first.
#[test]
fn room_and_seal_build_the_record_the_one_call_builder_builds() {
    for payload in [&[][..], &[1, 2, 3][..], &[0x5A; 40][..]] {
        let mut want = [0u8; 64];
        let n = response::osc_frame(&mut want, 7, 2, 5, 0x80, payload.into()).unwrap();
        let mut buf = [0xA5u8; 64];
        response::osc_frame_room(&mut buf, payload.len())
            .unwrap()
            .copy_from_slice(payload);
        let sealed = response::osc_frame_seal(&mut buf, 7, 2, 5, 0x80, payload.len());
        assert_eq!(sealed, Ok(n));
        assert_eq!(buf[..n], want[..n], "{} bytes", payload.len());
    }

    let head = TbHead {
        cmd: 3,
        status: 2,
        addr: 0x08_0400,
        flags: 0x80,
    };
    for data in [&[][..], &[0xDE, 0xAD][..]] {
        let mut want = [0u8; 32];
        let n = response::tb_frame(&mut want, 7, 1, head, data.into()).unwrap();
        let mut buf = [0xA5u8; 32];
        response::tb_frame_room(&mut buf, data.len())
            .unwrap()
            .copy_from_slice(data);
        assert_eq!(
            response::tb_frame_seal(&mut buf, 7, 1, head, data.len()),
            Ok(n)
        );
        assert_eq!(buf[..n], want[..n], "{} bytes", data.len());
    }
}

#[test]
fn a_record_past_its_room_does_not_fit() {
    let mut buf = [0u8; 12];
    let no_room = Err(EncodeError::DoesNotFit);
    assert_eq!(
        response::error(&mut buf[..6], 1, kind::RAILS, ErrorCode::Busy),
        no_room
    );
    assert_eq!(response::done(&mut buf[..5], 1, kind::RAILS, &()), no_room);
    assert_eq!(response::done(&mut buf[..6], 1, kind::RAILS, &()), Ok(6));
    assert_eq!(
        response::done(&mut buf, 1, kind::GET_INFO, &Info::default()),
        no_room
    );
    let payload = [1, 2, 3, 4, 5, 6, 7, 8];
    let req = Request::OscExchange {
        id: 1,
        inst: 0x10,
        payload: &payload,
    };
    assert_eq!(req.encode(&mut buf, 1), no_room);
    let fill = |n: usize| -> Parts<'_> { payload[..n].into() };
    assert_eq!(
        response::osc_frame(&mut buf, 1, 0, 5, 0x80, fill(5)),
        no_room
    );
    assert_eq!(
        response::osc_frame(&mut buf, 1, 0, 5, 0x80, fill(4)),
        Ok(12)
    );
    assert_eq!(
        response::osc_frame_room(&mut buf, 5).map(|r| r.len()),
        no_room
    );
    assert_eq!(
        response::osc_frame_room(&mut buf, 4).map(|r| r.len()),
        Ok(4)
    );
    assert_eq!(
        response::osc_frame_seal(&mut buf, 1, 0, 5, 0x80, 5),
        no_room
    );
    assert_eq!(response::osc_frame_seal(&mut buf, 1, 0, 5, 0x80, 4), Ok(12));
    assert_eq!(
        response::tb_frame_room(&mut buf, 1).map(|r| r.len()),
        no_room
    );
    assert_eq!(response::tb_frame_room(&mut buf, 0).map(|r| r.len()), Ok(0));
    let head = TbHead::default();
    assert_eq!(response::tb_frame_seal(&mut buf, 1, 0, head, 1), no_room);
    assert_eq!(response::tb_frame_seal(&mut buf, 1, 0, head, 0), Ok(12));
    assert_eq!(response::framing(&mut buf[..6]), no_room);
}

#[test]
fn a_record_splits_off_a_stream_only_when_whole() {
    let mut stream = [0u8; 32];
    let a = response::error(&mut stream, 1, kind::RAILS, ErrorCode::Unsupported).unwrap();
    let b = response::done(&mut stream[a..], 2, kind::GET_INFO, &()).unwrap();

    assert_eq!(envelope::split(&stream[..0], 300), Ok(None));
    assert_eq!(envelope::split(&stream[..1], 300), Ok(None));
    assert_eq!(envelope::split(&stream[..a - 1], 300), Ok(None));
    let (first, n) = envelope::split(&stream[..a + b], 300).unwrap().unwrap();
    assert_eq!((first.kind, first.seq, n), (kind::ERROR, 1, a));
    let (second, m) = envelope::split(&stream[n..a + b], 300).unwrap().unwrap();
    assert_eq!((second.kind, second.seq, m), (kind::DONE, 2, b));
}

#[test]
fn a_len_below_kind_and_seq_breaches_the_framing() {
    assert_eq!(
        envelope::split(&[2, 0, kind::DONE, 0], 300),
        Err(FramingError::TooShort)
    );
    assert_eq!(envelope::split(&[0, 0], 300), Err(FramingError::TooShort));
    assert_eq!(envelope::split(&[3, 0], 300), Ok(None));
}

#[test]
fn a_body_that_does_not_fit_its_kind_is_short() {
    for (k, body) in [
        (kind::FRAME, &[][..]),
        (kind::DONE, &[]),
        (kind::ERROR, &[]),
        (kind::ERROR, &[1]),
    ] {
        let r = Record {
            kind: k,
            seq: 0,
            body,
        };
        assert_eq!(
            Response::parse(&r),
            Err(DecodeError::Short),
            "{k:#04x} {body:?}"
        );
    }
}

#[test]
fn an_error_body_longer_than_its_layout_reads_its_two_fields() {
    let r = Record {
        kind: kind::ERROR,
        seq: 0,
        body: &[kind::RAILS, 0x02, 0xEE],
    };
    assert_eq!(
        Response::parse(&r),
        Ok(Response::Error {
            kind: kind::RAILS,
            code: ErrorCode::Unsupported
        })
    );
}

#[test]
fn records_of_the_other_direction_are_refused() {
    for k in [0x00, 0x20, 0x7F] {
        let r = Record {
            kind: k,
            seq: 0,
            body: &[0, 0],
        };
        assert_eq!(Response::parse(&r), Err(DecodeError::WrongDirection));
    }
    for k in [kind::FRAME, kind::DONE, kind::ERROR, 0x83, 0xFF] {
        assert_eq!(Request::parse(k, &[]), Err(DecodeError::WrongDirection));
    }
}

#[test]
fn only_done_and_error_end_a_request() {
    assert!(
        Response::Done {
            kind: 0,
            result: &[]
        }
        .ends_request()
    );
    assert!(
        Response::Error {
            kind: 0,
            code: ErrorCode::Busy
        }
        .ends_request()
    );
    assert!(
        !Response::Frame {
            slot: 0,
            frame: &[]
        }
        .ends_request()
    );
}

#[test]
fn the_breach_is_error_framing_on_seq_none() {
    let mut buf = [0u8; 8];
    let n = response::framing(&mut buf).unwrap();
    let (rec, _) = envelope::split(&buf[..n], n).unwrap().unwrap();
    assert_eq!(rec.seq, SEQ_NONE);
    assert_eq!(
        Response::parse(&rec),
        Ok(Response::Error {
            kind: KIND_NONE,
            code: ErrorCode::Framing
        })
    );
}

#[test]
fn admission_checks_kind_then_feature_then_mode() {
    let none = Features(0);
    let all = Features(u16::MAX);
    assert_eq!(
        kind::admit(0x03, all, BusMode::Osc),
        Err(ErrorCode::UnknownKind)
    );
    assert_eq!(
        kind::admit(kind::TB_EXCHANGE, none, BusMode::Osc),
        Err(ErrorCode::Unsupported),
        "the feature is checked before the mode"
    );
    assert_eq!(
        kind::admit(kind::TB_EXCHANGE, all, BusMode::Osc),
        Err(ErrorCode::WrongMode)
    );
    assert_eq!(
        kind::admit(kind::OSC_STREAM, all, BusMode::Tinyboot),
        Err(ErrorCode::WrongMode)
    );
    assert_eq!(
        kind::admit(kind::WIRE_SEND, all, BusMode::Tinyboot),
        Err(ErrorCode::WrongMode)
    );
    assert_eq!(
        kind::admit(kind::EDGE_DRAIN, all, BusMode::Tinyboot).map(|k| k.class),
        Ok(Class::Immediate)
    );
    assert_eq!(
        kind::admit(kind::GET_INFO, none, BusMode::Tinyboot).map(|k| k.class),
        Ok(Class::Immediate)
    );
    assert_eq!(
        kind::admit(kind::SET_BUS, none, BusMode::Other(9)).map(|k| k.class),
        Ok(Class::Bus)
    );
    for k in [kind::OSC_EXCHANGE, kind::TB_EXCHANGE, kind::WIRE_BAUD] {
        assert_eq!(
            kind::admit(k, all, BusMode::Other(9)),
            Err(ErrorCode::WrongMode)
        );
    }
}

#[test]
fn a_refused_body_answers_malformed_and_an_unknown_kind_unknown_kind() {
    assert_eq!(DecodeError::UnknownKind.code(), ErrorCode::UnknownKind);
    for e in [
        DecodeError::Short,
        DecodeError::Long,
        DecodeError::Reserved,
        DecodeError::OutOfRange,
        DecodeError::WrongDirection,
        DecodeError::Version(2),
    ] {
        assert_eq!(e.code(), ErrorCode::Malformed, "{e:?}");
    }
    assert_eq!(Request::parse(0x03, &[]), Err(DecodeError::UnknownKind));
}

#[test]
fn malformed_bodies() {
    use DecodeError::{Long, Reserved, Short};
    for (k, body, want) in [
        (kind::GET_INFO, &[0][..], Long),
        (kind::RAILS, &[1], Short),
        (kind::RAILS, &[1, 1, 1], Long),
        (kind::RAILS, &[0b100, 0b11], Reserved),
        (kind::RAILS, &[0b01, 0x80], Reserved),
        (kind::ADAPTER_IAP, &[0], Long),
        (kind::SET_BUS, &[0, 0x20, 0xA1, 0x07], Short),
        (kind::SET_BUS, &[0, 0x20, 0xA1, 0x07, 0, 0], Long),
        (kind::OSC_EXCHANGE, &[1], Short),
        (kind::OSC_STREAM, &[1, 0, 0, 0, 1], Short),
        (kind::OSC_RESCUE, &[0], Long),
        (kind::OSC_DEADLINE, &[0], Short),
        (kind::OSC_DEADLINE, &[0, 0, 0], Long),
        (kind::TB_EXCHANGE, &[0; 9], Short),
    ] {
        assert_eq!(Request::parse(k, body), Err(want), "{k:#04x} {body:?}");
    }
    assert_eq!(
        Request::parse(kind::OSC_DEADLINE, &[0, 0]),
        Ok(Request::OscDeadline { us: 0 })
    );
    assert_eq!(
        Request::parse(kind::SET_BUS, &[2, 0, 0, 0, 0]),
        Ok(Request::SetBus {
            mode: BusMode::Other(2),
            bps: 0
        }),
        "a mode this crate does not know parses, for the adapter to answer UNSUPPORTED"
    );
}

#[test]
fn encode_refuses_reserved_rail_bits() {
    let req = Request::Rails {
        state: 0b100,
        mask: 0,
    };
    assert_eq!(req.encode(&mut [0u8; 16], 1), Err(EncodeError::OutOfRange));
}

#[test]
fn the_tail_is_named_by_its_offset_in_the_body() {
    let body = [0x10, 0x27, 0, 0, 5, 0x30, 0xAA, 0xBB];
    let req = Request::parse(kind::OSC_STREAM, &body).unwrap();
    let t = req.tail().unwrap();
    assert_eq!((t.at, t.bytes), (6, &body[6..]));
    assert!(core::ptr::eq(t.bytes, &body[6..]), "no byte is copied");
    let body = [1, 1, 0, 0, 0, 2, 0, 8, 0, 0, 0xDE];
    let t = Request::parse(kind::TB_EXCHANGE, &body)
        .unwrap()
        .tail()
        .unwrap();
    assert_eq!((t.at, t.bytes), (10, &body[10..]));
    let t = Request::parse(kind::OSC_EXCHANGE, &[1, 0x10])
        .unwrap()
        .tail()
        .unwrap();
    assert_eq!((t.at, t.bytes), (2, &[][..]));
    assert_eq!(Request::GetInfo.tail(), None);
}

#[cfg(not(feature = "instrument"))]
#[test]
fn instrument_kinds_do_not_parse_without_the_feature() {
    for k in kind::WIRE_SEND..=kind::ADAPTER_PANIC {
        assert!(kind::info(k).is_some());
        assert_eq!(Request::parse(k, &[]), Err(DecodeError::UnknownKind));
    }
}

#[cfg(feature = "instrument")]
mod instrument {
    use osc_adapter_protocol::DecodeError::{self, Long, OutOfRange, Short};
    use osc_adapter_protocol::kind;
    use osc_adapter_protocol::request::Request;
    use osc_adapter_protocol::response;
    use osc_adapter_protocol::result::EdgeLists;

    #[test]
    fn edges_lay_out_both_polarities() {
        let mut buf = [0u8; 32];
        let mut e = EdgeLists::default();
        e.overflow = true;
        e.now = 0x0403_0201;
        e.falls = &[0x1234];
        e.rises = &[0x5678, 0x9ABC];
        let n = response::done(&mut buf, 7, kind::EDGE_DRAIN, &e).unwrap();
        assert_eq!(
            buf[6..n],
            [
                1, 0x01, 0x02, 0x03, 0x04, 1, 2, 0x34, 0x12, 0x78, 0x56, 0xBC, 0x9A
            ]
        );
    }

    #[test]
    fn wire_ops_refuse_what_the_wire_cannot_send() {
        let cases: [(u8, &[u8], DecodeError); 12] = [
            (kind::WIRE_SEND, &[], Short),
            (kind::WIRE_BURST, &[], Short),
            (kind::WIRE_BURST, &[0], OutOfRange),
            (kind::WIRE_BURST, &[1, 0xFF, 0], OutOfRange),
            (kind::WIRE_BURST, &[2, 0xFF], Short),
            (kind::WIRE_PULSE, &[0, 0], OutOfRange),
            (kind::WIRE_PULSE, &[1], Short),
            (kind::WIRE_TRAIN, &[0, 0, 4, 0xFF], OutOfRange),
            (kind::WIRE_TRAIN, &[100, 0, 0, 0xFF], OutOfRange),
            (kind::WIRE_TRAIN, &[100, 0, 4], Short),
            (kind::WIRE_BAUD, &[0, 0, 0], Short),
            (kind::EDGE_DRAIN, &[1, 2], Long),
        ];
        for (k, body, want) in cases {
            assert_eq!(Request::parse(k, body), Err(want), "{k:#04x} {body:?}");
        }
        assert_eq!(
            Request::parse(kind::WIRE_BAUD, &[0x10, 0, 0, 0]),
            Ok(Request::WireBaud { bps: 16 }),
            "a rate below the floor parses, for the adapter to answer BAD_RATE"
        );
        let mut out = [0u8; 16];
        for req in [
            Request::WireSend { bytes: &[] },
            Request::WireBurst { frames: &[1] },
            Request::WirePulse { us: 0 },
            Request::WireTrain {
                gap_us: 1,
                breaks: 1,
                announce: &[],
            },
        ] {
            assert_eq!(
                req.encode(&mut out, 1),
                Err(osc_adapter_protocol::EncodeError::OutOfRange),
                "{req:?}"
            );
        }
    }

    #[test]
    fn wire_op_tails_name_the_bytes_the_wire_sends() {
        let body = [2, 0xFF, 0x01, 1, 0x7E];
        let t = Request::parse(kind::WIRE_BURST, &body)
            .unwrap()
            .tail()
            .unwrap();
        assert_eq!((t.at, t.bytes), (0, &body[..]));
        let body = [100, 0, 4, 0xAB, 0xCD];
        let t = Request::parse(kind::WIRE_TRAIN, &body)
            .unwrap()
            .tail()
            .unwrap();
        assert_eq!((t.at, t.bytes), (3, &body[3..]));
    }
}
