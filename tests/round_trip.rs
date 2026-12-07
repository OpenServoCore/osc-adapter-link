//! Every request kind and every result builds and parses back to itself.

use osc_adapter_protocol::code::{BusMode, Expect, Features, Outcome};
use osc_adapter_protocol::envelope;
use osc_adapter_protocol::kind;
use osc_adapter_protocol::request::Request;
use osc_adapter_protocol::result::{BusState, Diag, Encode, Exchange, Info, RailState};

const PAYLOAD: &[u8] = &[0xDE, 0xAD, 0xBE, 0xEF, 0x01];

/// One request of every kind this build has, with fields that differ from
/// each other.
fn every_request() -> Vec<Request<'static>> {
    let mut all = vec![
        Request::GetInfo,
        Request::Rails {
            state: 0b01,
            mask: 0b11,
        },
        Request::AdapterIap,
        Request::SetBus {
            mode: BusMode::Osc,
            bps: 2_000_000,
        },
        Request::SetBus {
            mode: BusMode::Other(7),
            bps: 1,
        },
        Request::OscExchange {
            id: 0x05,
            inst: 0x21,
            payload: PAYLOAD,
        },
        Request::OscStream {
            window_us: 0x0102_0304,
            id: 0x06,
            inst: 0x30,
            payload: PAYLOAD,
        },
        Request::OscRescue,
        Request::OscDeadline { us: 0xA1B2 },
        Request::TbExchange {
            expect: Expect::None,
            cmd: 0x05,
            addr: 0x12_3456,
            flags: 0x80,
            data: PAYLOAD,
        },
        Request::TbExchange {
            expect: Expect::Collect { window_us: 9 },
            cmd: 0x05,
            addr: 0,
            flags: 0,
            data: &[],
        },
    ];
    instrument(&mut all);
    all
}

#[cfg(feature = "instrument")]
fn instrument(all: &mut Vec<Request<'static>>) {
    all.extend([
        Request::WireSend { bytes: PAYLOAD },
        Request::WireBurst {
            frames: &[2, 0xFF, 0x01, 1, 0x7E],
        },
        Request::WirePulse { us: 1000 },
        Request::WireTrain {
            gap_us: 100,
            breaks: 4,
            announce: PAYLOAD,
        },
        Request::WireBaud { bps: 1_000_123 },
        Request::EdgeDrain { max: 64 },
        Request::CaptureReset,
        Request::AdapterPanic,
    ]);
}

#[cfg(not(feature = "instrument"))]
fn instrument(_: &mut Vec<Request<'static>>) {}

#[test]
fn every_request_kind_builds_and_parses_back() {
    let mut buf = [0u8; 64];
    for (i, req) in every_request().into_iter().enumerate() {
        let seq = 0x0100 + i as u16;
        let n = req.encode(&mut buf, seq).unwrap();
        assert_eq!(n, req.encoded_len(), "{req:?}");
        let (rec, used) = envelope::split(&buf[..n], n).unwrap().unwrap();
        assert_eq!((used, rec.kind, rec.seq), (n, req.kind(), seq));
        assert_eq!(Request::parse(rec.kind, rec.body), Ok(req));
        if let Some(t) = req.tail() {
            assert_eq!(
                &rec.body[t.at..],
                t.bytes,
                "{req:?}: the tail ends the body"
            );
        }
    }
}

#[test]
fn the_request_list_covers_every_kind_of_this_build() {
    let built: Vec<u8> = every_request().iter().map(Request::kind).collect();
    for k in 0..=0x7F {
        let Some(info) = kind::info(k) else {
            assert!(!built.contains(&k));
            continue;
        };
        let has = cfg!(feature = "instrument") || info.feature != Features::INSTRUMENT;
        assert_eq!(built.contains(&k), has, "{k:#04x}");
    }
}

fn round_trip<T: Encode + Copy + PartialEq + core::fmt::Debug>(
    value: T,
    len: usize,
    parse: impl Fn(&[u8]) -> Result<T, osc_adapter_protocol::DecodeError>,
) {
    let mut buf = [0u8; 64];
    assert_eq!(value.encode(&mut buf), Ok(len));
    assert_eq!(parse(&buf[..len]), Ok(value));
    assert!(value.encode(&mut buf[..len - 1]).is_err(), "one byte short");
}

#[test]
fn every_result_builds_and_parses_back() {
    let mut d = Diag::default();
    d.reset = 0x21;
    d.phase = 7;
    d.crash_seq = 0x0102_0304;
    d.cause = 0x1112_1314;
    d.pc = 0x2122_2324;
    d.addr = 0x3132_3334;
    d.crystal_fail = 0x4142_4344;
    d.resets = 0x5152_5354;
    d.uptime_ms = 0x6162_6364;
    let mut info = Info::default();
    info.features = Features(0x8001);
    info.ticks_per_us = 0x7172_7374;
    info.max_request = 0x8182;
    info.max_response = 0x9192;
    info.max_tb_payload = 0xA1A2;
    info.mode = BusMode::Other(9);
    info.bps = 0xB1B2_B3B4;
    info.deadline_us = 0xC1C2;
    info.diag = d;
    round_trip(info, Info::LEN, Info::parse);

    for outcome in [
        Outcome::Sent,
        Outcome::Complete,
        Outcome::Timeout { slot: 3 },
        Outcome::Other(0x40),
    ] {
        let mut x = Exchange::default();
        x.outcome = outcome;
        x.tick = 0xF1F2_F3F4;
        x.frames = 0xE1E2;
        x.garble = 0xD1D2;
        x.trailing = true;
        x.laps = 0xC1C2;
        round_trip(x, Exchange::LEN, Exchange::parse);
    }

    let mut s = BusState::default();
    s.mode = BusMode::Tinyboot;
    s.bps = 921_600;
    round_trip(s, 5, BusState::parse);

    let mut r = RailState::default();
    r.0 = RailState::V5;
    round_trip(r, 1, RailState::parse);

    assert_eq!(().encode(&mut []), Ok(0));
}

#[cfg(feature = "instrument")]
#[test]
fn instrument_results_build_and_parse_back() {
    use osc_adapter_protocol::result::{EdgeLists, Edges, Released};

    let mut r = Released::default();
    r.tick = 0xCAFE_F00D;
    round_trip(r, 4, Released::parse);

    let mut e = EdgeLists::default();
    e.overflow = true;
    e.now = 0x0A0B_0C0D;
    e.falls = &[1, 0x0203, 0xFFFF];
    e.rises = &[0x0405];
    let mut buf = [0u8; 32];
    assert_eq!(e.encode(&mut buf), Ok(7 + 8));
    let got = Edges::parse(&buf[..15]).unwrap();
    assert!(got.overflow);
    assert_eq!(got.now, e.now);
    assert_eq!(got.falls.iter().collect::<Vec<_>>(), e.falls);
    assert_eq!(got.rises.iter().collect::<Vec<_>>(), e.rises);
    assert_eq!(got.falls.len(), 3);
    assert_eq!(got.falls.get(2), Some(0xFFFF));
    assert!(e.encode(&mut buf[..14]).is_err());
}
