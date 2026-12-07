//! A client reads what a newer adapter of the same version sends
//! (adapter-protocol sec 4).

use osc_adapter_protocol::DecodeError;
use osc_adapter_protocol::code::{BusMode, ErrorCode, Features, Outcome};
use osc_adapter_protocol::envelope::Record;
use osc_adapter_protocol::kind;
use osc_adapter_protocol::response::Response;
use osc_adapter_protocol::result::{self, BusState, Encode, Exchange, Info, RailState};

fn info_bytes(info: &Info) -> Vec<u8> {
    let mut b = vec![0u8; Info::LEN];
    assert_eq!(info.encode(&mut b), Ok(Info::LEN));
    b
}

fn sample() -> Info {
    let mut info = Info::default();
    info.features = Features(Features::RAILS | Features::TINYBOOT);
    info.ticks_per_us = 18;
    info.max_request = 512;
    info.max_response = 300;
    info.bps = 1_000_000;
    info.diag.uptime_ms = 7;
    info
}

#[test]
fn an_info_with_a_trailing_byte_parses_equal() {
    let mut b = info_bytes(&sample());
    b.push(0xEE);
    assert_eq!(Info::parse(&b), Ok(sample()));
    assert_eq!(Info::parse(&b[..Info::LEN - 1]), Err(DecodeError::Short));
}

#[test]
fn unknown_feature_bits_survive() {
    let mut info = sample();
    info.features = Features(0xFFF0 | Features::RAILS);
    let got = Info::parse(&info_bytes(&info)).unwrap();
    assert_eq!(got.features, Features(0xFFF2));
    assert!(got.features.has(Features::RAILS));
    assert!(!got.features.has(Features::TINYBOOT));
}

#[test]
fn response_kind_0x83_is_unknown_and_skipped() {
    for k in [0x83, 0xC0, 0xFF] {
        let rec = Record {
            kind: k,
            seq: 4,
            body: &[1, 2, 3],
        };
        let r = Response::parse(&rec).unwrap();
        assert_eq!(r, Response::Unknown { kind: k });
        assert!(!r.ends_request());
    }
    let empty = Record {
        kind: 0x83,
        seq: 4,
        body: &[],
    };
    assert_eq!(
        Response::parse(&empty),
        Ok(Response::Unknown { kind: 0x83 })
    );
}

#[test]
fn error_code_0x0b_and_outcome_3_are_other() {
    let rec = Record {
        kind: kind::ERROR,
        seq: 1,
        body: &[kind::OSC_EXCHANGE, 0x0B],
    };
    let r = Response::parse(&rec).unwrap();
    assert_eq!(
        r,
        Response::Error {
            kind: kind::OSC_EXCHANGE,
            code: ErrorCode::Other(0x0B)
        }
    );
    assert!(r.ends_request());
    assert_eq!(ErrorCode::Other(0x0B).to_string(), "error code 0x0b");

    let mut x = [0u8; Exchange::LEN];
    x[0] = 3;
    x[1] = 9;
    let got = Exchange::parse(&x).unwrap();
    assert_eq!(got.outcome, Outcome::Other(3));
    assert_eq!(BusMode::from_byte(2), BusMode::Other(2));
}

#[test]
fn info_of_version_2_is_a_version_error() {
    let mut b = info_bytes(&sample());
    b[0] = 2;
    assert_eq!(Info::parse(&b), Err(DecodeError::Version(2)));
    assert_eq!(Info::parse(&[2]), Err(DecodeError::Version(2)));
    assert_eq!(result::version(&b), Ok(2));
    assert_eq!(Info::parse(&[]), Err(DecodeError::Short));
}

#[test]
fn an_info_without_a_version_byte_reads_as_its_first_byte() {
    // An INFO of 49 bytes that starts with the features low byte.
    let mut old = vec![0u8; 49];
    old[0] = 0x0E;
    assert_eq!(Info::parse(&old), Err(DecodeError::Version(14)));
}

#[test]
fn every_result_ignores_bytes_past_its_layout() {
    let mut x = Exchange::default();
    x.outcome = Outcome::Timeout { slot: 2 };
    x.tick = 77;
    let mut b = vec![0u8; Exchange::LEN];
    x.encode(&mut b).unwrap();
    b.extend_from_slice(&[1, 2, 3]);
    assert_eq!(Exchange::parse(&b), Ok(x));

    assert_eq!(
        BusState::parse(&[1, 0x00, 0xC2, 0x01, 0x00, 0xAA]).map(|s| (s.mode, s.bps)),
        Ok((BusMode::Tinyboot, 115_200))
    );
    assert_eq!(RailState::parse(&[0b01, 0xAA]).map(|r| r.0), Ok(0b01));
}

#[test]
fn reserved_result_bits_are_ignored() {
    let mut b = [0u8; Exchange::LEN];
    b[0] = 1;
    b[1] = 7;
    b[10] = 0xFE;
    let x = Exchange::parse(&b).unwrap();
    assert_eq!(x.outcome, Outcome::Complete);
    assert!(!x.trailing);

    let rails = RailState::parse(&[0xFD]).unwrap();
    assert!(rails.v3v3());
    assert!(!rails.v5());
}

#[cfg(feature = "instrument")]
#[test]
fn instrument_results_ignore_bytes_past_their_layout() {
    use osc_adapter_protocol::result::{Edges, Released};

    assert_eq!(Released::parse(&[1, 0, 0, 0, 9]).map(|r| r.tick), Ok(1));
    let edges = Edges::parse(&[0xFF, 1, 0, 0, 0, 1, 0, 0x34, 0x12, 0x99]).unwrap();
    assert!(edges.overflow);
    assert_eq!(edges.now, 1);
    assert_eq!(edges.falls.iter().collect::<Vec<_>>(), [0x1234]);
    assert!(edges.rises.is_empty());
}
