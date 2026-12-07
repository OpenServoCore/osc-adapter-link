//! No parser panics on garbage, and every request body that parses builds
//! back to the same bytes.

use osc_adapter_protocol::envelope::{self, HEADER};
use osc_adapter_protocol::request::Request;
use osc_adapter_protocol::response::{OscFrame, Response, TbFrame};
use osc_adapter_protocol::result::{self, BusState, Exchange, Info, RailState};

/// Every parser on `b`, as a stream, as a request body of `kinds` and as a
/// result.
fn all(b: &[u8], kinds: impl Iterator<Item = u8>) {
    match envelope::split(b, usize::MAX) {
        Ok(Some((rec, used))) => {
            assert!((HEADER..=b.len()).contains(&used));
            let _ = Response::parse(&rec);
            let _ = Request::parse(rec.kind, rec.body);
        }
        Ok(None) => {}
        Err(_) => assert!(b.len() >= 2),
    }
    let _ = OscFrame::parse(b);
    let _ = TbFrame::parse(b);
    let _ = result::version(b);
    let _ = Info::parse(b);
    let _ = Exchange::parse(b);
    let _ = BusState::parse(b);
    let _ = RailState::parse(b);
    instrument(b);
    for kind in kinds {
        let Ok(req) = Request::parse(kind, b) else {
            continue;
        };
        let mut out = vec![0u8; HEADER + b.len()];
        assert_eq!(
            req.encode(&mut out, 0x1234),
            Ok(HEADER + b.len()),
            "{req:?}"
        );
        assert_eq!(&out[HEADER..], b, "{kind:#04x} builds back to its body");
        assert_eq!(req.kind(), kind);
    }
}

#[cfg(feature = "instrument")]
fn instrument(b: &[u8]) {
    use osc_adapter_protocol::result::{Edges, Released};
    let _ = Released::parse(b);
    if let Ok(e) = Edges::parse(b) {
        let _ = (e.falls.iter().count(), e.rises.get(usize::MAX));
    }
}

#[cfg(not(feature = "instrument"))]
fn instrument(_: &[u8]) {}

fn walk(depth: usize, buf: &mut Vec<u8>, alphabet: &[u8], every_kind: bool) {
    if every_kind {
        all(buf, 0..=0xFF);
    } else {
        all(buf, core::iter::empty());
    }
    if depth == 0 {
        return;
    }
    for &a in alphabet {
        buf.push(a);
        walk(depth - 1, buf, alphabet, every_kind);
        buf.pop();
    }
}

#[test]
fn parsers_do_not_panic_on_garbage() {
    let alphabet = [0u8, 1, 2, 3, 4, 5, 0x7F, 0x80, 0x81, 0x82, 0xFF];
    walk(6, &mut Vec::new(), &alphabet, false);
    walk(4, &mut Vec::new(), &alphabet, true);
    let mut s: u64 = 0x9E37_79B9_7F4A_7C15;
    for _ in 0..200_000 {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        let n = (s % 80) as usize;
        let v: Vec<u8> = (0..n).map(|i| (s >> (i % 56)) as u8 ^ i as u8).collect();
        all(&v, [(s >> 24) as u8, (s >> 32) as u8 & 0x7F].into_iter());
    }
}

#[test]
fn every_kind_parses_garbage_bodies_of_every_length_up_to_twelve() {
    for kind in 0..=0xFF {
        for len in 0..=12 {
            for fill in [0x00, 0x01, 0x7F, 0xFF] {
                let body = vec![fill; len];
                all(&body, core::iter::once(kind));
            }
        }
    }
}
