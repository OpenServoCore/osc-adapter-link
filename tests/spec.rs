//! The specification's appendices are the test input: every byte example of
//! appendix A builds and parses both ways, and every row of appendix B
//! matches the crate. A block or a row this file does not consume fails.

use std::collections::BTreeMap;

use osc_adapter_protocol::bus;
use osc_adapter_protocol::code::{BusMode, ErrorCode, Expect, Features, Outcome};
use osc_adapter_protocol::envelope::{self, KIND_NONE, Record, SEQ_NONE};
use osc_adapter_protocol::kind::{self, Class};
use osc_adapter_protocol::request::Request;
use osc_adapter_protocol::response::{self, OscFrame, Response, TbFrame, TbHead};
use osc_adapter_protocol::result::{self, BusState, Diag, Exchange, Info, RailState};
use osc_adapter_protocol::usb;

const SPEC: &str = include_str!("../docs/specification.md");

/// The text between two headings of the specification.
fn section(from: &str, to: Option<&str>) -> &'static str {
    let start = SPEC.find(from).unwrap_or_else(|| panic!("no {from:?}"));
    let rest = &SPEC[start..];
    match to {
        Some(t) => &rest[..rest.find(t).unwrap_or_else(|| panic!("no {t:?}"))],
        None => rest,
    }
}

/// Appendix A's examples, in order: name and bytes.
fn examples() -> Vec<(String, Vec<u8>)> {
    let text = section("## Appendix A", Some("## Appendix B"));
    let mut out = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if let Some(name) = line.strip_prefix("```hex name=") {
            let mut bytes = Vec::new();
            for l in lines.by_ref().take_while(|l| !l.starts_with("```")) {
                for t in l.split_whitespace() {
                    bytes.push(u8::from_str_radix(t, 16).unwrap_or_else(|_| panic!("{name}: {t}")));
                }
            }
            out.push((name.trim().to_string(), bytes));
        } else {
            assert!(!line.starts_with("```"), "a block without a name: {line}");
        }
    }
    out
}

/// Builds `req` on `seq`, checks the bytes, and parses the bytes back.
fn request(bytes: &[u8], seq: u16, req: Request<'_>) {
    let mut buf = [0u8; 128];
    let n = req.encode(&mut buf, seq).unwrap();
    assert_eq!(&buf[..n], bytes, "{req:?} builds");
    assert_eq!(req.encoded_len(), bytes.len());
    let rec = one(bytes);
    assert_eq!(rec.seq, seq);
    assert_eq!(rec.kind, req.kind());
    assert_eq!(
        Request::parse(rec.kind, rec.body),
        Ok(req),
        "the bytes parse"
    );
}

/// Splits `bytes` as exactly one record.
fn one(bytes: &[u8]) -> Record<'_> {
    let (rec, used) = envelope::split(bytes, bytes.len()).unwrap().unwrap();
    assert_eq!(used, bytes.len());
    rec
}

/// Checks that `built` bytes in `buf` are `bytes`, then parses `bytes` as a
/// response on `seq`.
fn response<'a>(bytes: &'a [u8], buf: &[u8], built: usize, seq: u16) -> Response<'a> {
    assert_eq!(&buf[..built], bytes, "the builder writes the example");
    let rec = one(bytes);
    assert_eq!(rec.seq, seq);
    Response::parse(&rec).unwrap()
}

/// The result of a DONE that answers `req`.
fn done_result(r: Response<'_>, req: u8) -> &[u8] {
    match r {
        Response::Done { kind, result } if kind == req => result,
        other => panic!("not a DONE for {req:#04x}: {other:?}"),
    }
}

fn info() -> Info {
    let mut d = Diag::default();
    d.reset = result::RESET_POWER_ON;
    d.phase = 5;
    d.crash_seq = 3;
    d.cause = 5;
    d.pc = 0x2A1C;
    d.addr = 0x2000_4000;
    d.crystal_fail = 1;
    d.resets = 4;
    d.uptime_ms = 3_733_000;
    let mut i = Info::default();
    i.features = Features(Features::RAILS | Features::ADAPTER_IAP | Features::TINYBOOT);
    i.ticks_per_us = 18;
    i.max_request = 512;
    i.max_response = 300;
    i.max_tb_payload = 252;
    i.mode = BusMode::Osc;
    i.bps = 1_000_000;
    i.deadline_us = 1000;
    i.diag = d;
    i
}

fn check(name: &str, bytes: &[u8]) {
    let mut buf = [0u8; 128];
    match name {
        "get_info" => request(bytes, 1, Request::GetInfo),
        "info" => {
            let n = response::done(&mut buf, 1, kind::GET_INFO, &info()).unwrap();
            let r = response(bytes, &buf, n, 1);
            let result = done_result(r, kind::GET_INFO);
            assert_eq!(result.len(), Info::LEN);
            assert_eq!(result::version(result), Ok(1));
            assert_eq!(Info::parse(result), Ok(info()));
        }
        "ping" => request(
            bytes,
            7,
            Request::OscExchange {
                id: 1,
                inst: 0x10,
                payload: &[],
            },
        ),
        "ping_frame" => {
            let payload = [0x34, 0x12, 0x02, 0x01];
            let n = response::osc_frame(&mut buf, 7, 0, 1, 0x80, payload[..].into()).unwrap();
            let Response::Frame { slot: 0, frame } = response(bytes, &buf, n, 7) else {
                panic!("not a FRAME on slot 0");
            };
            let f = OscFrame::parse(frame).unwrap();
            assert_eq!((f.id, f.inst, f.payload), (1, 0x80, &payload[..]));
        }
        "ping_done" => {
            let mut x = Exchange::default();
            x.outcome = Outcome::Complete;
            x.tick = 0x1000;
            x.frames = 1;
            let n = response::done(&mut buf, 7, kind::OSC_EXCHANGE, &x).unwrap();
            let r = response(bytes, &buf, n, 7);
            assert_eq!(Exchange::parse(done_result(r, kind::OSC_EXCHANGE)), Ok(x));
        }
        "osc_stream" => request(
            bytes,
            8,
            Request::OscStream {
                window_us: 20_000,
                id: 1,
                inst: 0x30,
                payload: &[0x40, 0x00, 0x01],
            },
        ),
        "set_bus" => request(
            bytes,
            9,
            Request::SetBus {
                mode: BusMode::Tinyboot,
                bps: 115_200,
            },
        ),
        "set_bus_done" => {
            let mut s = BusState::default();
            s.mode = BusMode::Tinyboot;
            s.bps = 115_200;
            let n = response::done(&mut buf, 9, kind::SET_BUS, &s).unwrap();
            let r = response(bytes, &buf, n, 9);
            assert_eq!(BusState::parse(done_result(r, kind::SET_BUS)), Ok(s));
        }
        "tb_exchange" => request(
            bytes,
            10,
            Request::TbExchange {
                expect: Expect::One { window_us: 50_000 },
                cmd: 0x02,
                addr: 0x0800,
                flags: 0,
                data: &[0xDE, 0xAD],
            },
        ),
        "tb_frame" => {
            let head = TbHead {
                cmd: 0x02,
                status: 0x01,
                addr: 0x0800,
                flags: 0,
            };
            let n = response::tb_frame(&mut buf, 10, 0, head, (&[][..]).into()).unwrap();
            let Response::Frame { slot: 0, frame } = response(bytes, &buf, n, 10) else {
                panic!("not a FRAME on slot 0");
            };
            let f = TbFrame::parse(frame).unwrap();
            assert_eq!(
                (f.cmd, f.status, f.addr, f.flags, f.data),
                (0x02, 0x01, 0x0800, 0, &[][..])
            );
        }
        "error_busy" => {
            let n = response::error(&mut buf, 11, kind::OSC_EXCHANGE, ErrorCode::Busy).unwrap();
            assert_eq!(
                response(bytes, &buf, n, 11),
                Response::Error {
                    kind: kind::OSC_EXCHANGE,
                    code: ErrorCode::Busy
                }
            );
        }
        "framing" => {
            let n = response::framing(&mut buf).unwrap();
            assert_eq!(
                response(bytes, &buf, n, SEQ_NONE),
                Response::Error {
                    kind: KIND_NONE,
                    code: ErrorCode::Framing
                }
            );
        }
        "edge_drain" => edge_drain(bytes),
        "edge_drain_done" => edge_drain_done(bytes, &mut buf),
        other => panic!("appendix A example {other:?} is not checked"),
    }
}

#[cfg(feature = "instrument")]
fn edge_drain(bytes: &[u8]) {
    request(bytes, 12, Request::EdgeDrain { max: 64 });
}

/// Without `instrument` the crate has no EDGE_DRAIN request, so only the
/// envelope is checked.
#[cfg(not(feature = "instrument"))]
fn edge_drain(bytes: &[u8]) {
    let rec = one(bytes);
    assert_eq!(
        (rec.kind, rec.seq, rec.body),
        (kind::EDGE_DRAIN, 12, &[64][..])
    );
}

#[cfg(feature = "instrument")]
fn edge_drain_done(bytes: &[u8], buf: &mut [u8]) {
    use osc_adapter_protocol::result::{EdgeLists, Edges};
    let mut e = EdgeLists::default();
    e.now = 0x0001_2345;
    e.falls = &[0x1000, 0x1200];
    e.rises = &[0x1100];
    let n = response::done(buf, 12, kind::EDGE_DRAIN, &e).unwrap();
    let r = response(bytes, buf, n, 12);
    let edges = Edges::parse(done_result(r, kind::EDGE_DRAIN)).unwrap();
    assert!(!edges.overflow);
    assert_eq!(edges.now, 0x0001_2345);
    assert_eq!(edges.falls.iter().collect::<Vec<_>>(), [0x1000, 0x1200]);
    assert_eq!(edges.rises.iter().collect::<Vec<_>>(), [0x1100]);
}

/// Without `instrument` the crate has no edge result, so only the envelope
/// and the DONE are checked.
#[cfg(not(feature = "instrument"))]
fn edge_drain_done(bytes: &[u8], _buf: &mut [u8]) {
    let rec = one(bytes);
    assert_eq!(rec.seq, 12);
    let result = done_result(Response::parse(&rec).unwrap(), kind::EDGE_DRAIN);
    assert_eq!(result.len(), 13);
}

const EXAMPLES: &[&str] = &[
    "get_info",
    "info",
    "ping",
    "ping_frame",
    "ping_done",
    "osc_stream",
    "set_bus",
    "set_bus_done",
    "tb_exchange",
    "tb_frame",
    "error_busy",
    "framing",
    "edge_drain",
    "edge_drain_done",
];

#[test]
fn every_byte_example_builds_and_parses_both_ways() {
    let examples = examples();
    let names: Vec<&str> = examples.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, EXAMPLES);
    for (name, bytes) in &examples {
        check(name, bytes);
    }
}

/// Appendix B's tables by title, each a list of rows without the header,
/// with the backticks stripped.
fn tables() -> BTreeMap<String, Vec<Vec<String>>> {
    let text = section("## Appendix B", None);
    let mut out: BTreeMap<String, Vec<Vec<String>>> = BTreeMap::new();
    let mut title = None;
    let mut header = false;
    for line in text.lines() {
        if let Some(t) = line.strip_prefix("### ") {
            title = Some(t.to_string());
            header = true;
            continue;
        }
        let Some(row) = line.strip_prefix('|') else {
            continue;
        };
        if header {
            header = false;
            continue;
        }
        if row.starts_with("---") {
            continue;
        }
        let cells = row
            .trim_end_matches('|')
            .split('|')
            .map(|c| c.trim().replace('`', ""))
            .collect();
        let t = title
            .clone()
            .unwrap_or_else(|| panic!("a row outside a table: {line}"));
        out.entry(t).or_default().push(cells);
    }
    out
}

fn row(cells: &[&str]) -> Vec<String> {
    cells.iter().map(|c| c.to_string()).collect()
}

fn hex(b: u8) -> String {
    format!("0x{b:02X}")
}

fn bit(mask: u32) -> String {
    assert_eq!(mask.count_ones(), 1, "{mask:#x} is one bit");
    mask.trailing_zeros().to_string()
}

const REQUEST_NAMES: &[(u8, &str)] = &[
    (kind::GET_INFO, "GET_INFO"),
    (kind::RAILS, "RAILS"),
    (kind::ADAPTER_IAP, "ADAPTER_IAP"),
    (kind::SET_BUS, "SET_BUS"),
    (kind::OSC_EXCHANGE, "OSC_EXCHANGE"),
    (kind::OSC_RESCUE, "OSC_RESCUE"),
    (kind::OSC_DEADLINE, "OSC_DEADLINE"),
    (kind::OSC_STREAM, "OSC_STREAM"),
    (kind::TB_EXCHANGE, "TB_EXCHANGE"),
    (kind::WIRE_SEND, "WIRE_SEND"),
    (kind::WIRE_BURST, "WIRE_BURST"),
    (kind::WIRE_PULSE, "WIRE_PULSE"),
    (kind::WIRE_TRAIN, "WIRE_TRAIN"),
    (kind::WIRE_BAUD, "WIRE_BAUD"),
    (kind::EDGE_DRAIN, "EDGE_DRAIN"),
    (kind::CAPTURE_RESET, "CAPTURE_RESET"),
    (kind::ADAPTER_PANIC, "ADAPTER_PANIC"),
];

const FEATURE_NAMES: &[(u16, &str)] = &[
    (Features::INSTRUMENT, "INSTRUMENT"),
    (Features::RAILS, "RAILS"),
    (Features::ADAPTER_IAP, "ADAPTER_IAP"),
    (Features::TINYBOOT, "TINYBOOT"),
];

fn request_kinds() -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    for k in 0..=0x7F {
        let Some(info) = kind::info(k) else {
            continue;
        };
        let name = REQUEST_NAMES
            .iter()
            .find(|(v, _)| *v == k)
            .unwrap_or_else(|| panic!("kind {k:#04x} has no name"))
            .1;
        let class = match info.class {
            Class::Immediate => "immediate",
            Class::Bus => "bus",
            c => panic!("class {c:?}"),
        };
        let feature = match info.feature {
            0 => "-",
            f => {
                FEATURE_NAMES
                    .iter()
                    .find(|(v, _)| *v == f)
                    .unwrap_or_else(|| panic!("feature {f:#x}"))
                    .1
            }
        };
        let all = Features(u16::MAX);
        let modes: Vec<&str> = [(BusMode::Osc, "osc"), (BusMode::Tinyboot, "tinyboot")]
            .into_iter()
            .filter(|(m, _)| kind::admit(k, all, *m).is_ok())
            .map(|(_, n)| n)
            .collect();
        rows.push(row(&[&hex(k), name, class, feature, &modes.join(", ")]));
    }
    assert_eq!(
        rows.len(),
        REQUEST_NAMES.len(),
        "every named kind is defined"
    );
    rows
}

fn response_kinds() -> Vec<Vec<String>> {
    let names = [
        (kind::FRAME, "FRAME"),
        (kind::DONE, "DONE"),
        (kind::ERROR, "ERROR"),
    ];
    for k in 0x80..=0xFF {
        let r = Response::parse(&Record {
            kind: k,
            seq: 0,
            body: &[0, 0],
        });
        let known = !matches!(r, Ok(Response::Unknown { .. }));
        assert_eq!(known, names.iter().any(|(v, _)| *v == k), "{k:#04x}");
    }
    names.iter().map(|(k, n)| row(&[&hex(*k), n])).collect()
}

fn error_codes() -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    for b in 0..=0xFF {
        let c = ErrorCode::from_byte(b);
        assert_eq!(c.as_byte(), b);
        if let ErrorCode::Other(_) = c {
            continue;
        }
        let text = c.to_string();
        let name = text.split(':').next().unwrap_or_default();
        rows.push(row(&[&hex(b), name]));
    }
    rows
}

fn feature_bits() -> Vec<Vec<String>> {
    FEATURE_NAMES
        .iter()
        .map(|(f, n)| row(&[&bit(u32::from(*f)), n]))
        .collect()
}

#[cfg(feature = "instrument")]
fn overflow_bit() -> String {
    let mut e = osc_adapter_protocol::result::EdgeLists::default();
    e.overflow = true;
    let mut buf = [0u8; 8];
    result::Encode::encode(&e, &mut buf).unwrap();
    bit(u32::from(buf[0]))
}

/// Without `instrument` the crate has no edge result to check the bit
/// against.
#[cfg(not(feature = "instrument"))]
fn overflow_bit() -> String {
    "0".to_string()
}

fn flag_bits() -> Vec<Vec<String>> {
    let mut x = Exchange::default();
    x.trailing = true;
    let mut buf = [0u8; Exchange::LEN];
    result::Encode::encode(&x, &mut buf).unwrap();
    for b in 0..8 {
        let rails = 1u8 << b;
        let ok = Request::parse(kind::RAILS, &[rails, rails]).is_ok();
        assert_eq!(
            ok,
            rails & (RailState::V3V3 | RailState::V5) != 0,
            "RAILS bit {b}"
        );
    }
    let rails = "RAILS state and mask";
    vec![
        row(&[
            "exchange result flags",
            &bit(u32::from(buf[10])),
            "TRAILING",
        ]),
        row(&["EDGE_DRAIN result flags", &overflow_bit(), "OVERFLOW"]),
        row(&[rails, &bit(u32::from(RailState::V3V3)), "3V3"]),
        row(&[rails, &bit(u32::from(RailState::V5)), "5V"]),
    ]
}

fn reset_bits() -> Vec<Vec<String>> {
    [
        (result::RESET_PIN, "PIN"),
        (result::RESET_POWER_ON, "POWER_ON"),
        (result::RESET_SOFTWARE, "SOFTWARE"),
        (result::RESET_WATCHDOG, "WATCHDOG"),
        (result::RESET_WINDOW_WATCHDOG, "WINDOW_WATCHDOG"),
        (result::RESET_LOW_POWER, "LOW_POWER"),
    ]
    .iter()
    .map(|(b, n)| row(&[&bit(u32::from(*b)), n]))
    .collect()
}

fn outcomes() -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    for b in 0..=0xFF {
        let mut r = [0u8; Exchange::LEN];
        r[0] = b;
        let o = Exchange::parse(&r).unwrap().outcome;
        assert_eq!(o.as_byte(), b);
        let name = match o {
            Outcome::Sent => "SENT",
            Outcome::Complete => "COMPLETE",
            Outcome::Timeout { .. } => "TIMEOUT",
            _ => continue,
        };
        rows.push(row(&[&b.to_string(), name]));
    }
    rows
}

fn bus_modes() -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    for b in 0..=0xFF {
        let m = BusMode::from_byte(b);
        assert_eq!(m.as_byte(), b);
        let name = match m {
            BusMode::Osc => "osc",
            BusMode::Tinyboot => "tinyboot",
            _ => continue,
        };
        rows.push(row(&[&b.to_string(), name]));
    }
    rows
}

fn expects() -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    for b in 0..=0xFF {
        let window: u8 = if b == 0 { 0 } else { 1 };
        let body = [b, window, 0, 0, 0, 0, 0, 0, 0, 0];
        let Ok(Request::TbExchange { expect, .. }) = Request::parse(kind::TB_EXCHANGE, &body)
        else {
            continue;
        };
        assert_eq!(expect.as_byte(), b);
        let name = match expect {
            Expect::None => "none",
            Expect::One { .. } => "one",
            Expect::Collect { .. } => "collect",
            e => panic!("{e:?}"),
        };
        rows.push(row(&[&b.to_string(), name]));
    }
    rows
}

fn rates(rates: &[u32]) -> Vec<Vec<String>> {
    rates.iter().map(|r| row(&[&r.to_string()])).collect()
}

fn other_values() -> Vec<Vec<String>> {
    vec![
        row(&["protocol version", &result::VERSION.to_string()]),
        row(&["record header", &format!("{} bytes", envelope::HEADER)]),
        row(&["breach seq", &format!("0x{SEQ_NONE:04X}")]),
        row(&["breach kind", &hex(KIND_NONE)]),
        row(&["INFO length", &format!("{} bytes", Info::LEN)]),
        row(&["diag length", &format!("{} bytes", Diag::LEN)]),
        row(&[
            "exchange result length",
            &format!("{} bytes", Exchange::LEN),
        ]),
        row(&["OSC_RESCUE rate", &bus::RESCUE_BPS.to_string()]),
        row(&["tinyboot request status", &hex(bus::TB_STATUS_REQUEST)]),
        row(&["panic cause", &format!("0x{:08X}", result::CAUSE_PANIC)]),
        row(&["no phase", &result::PHASE_NONE.to_string()]),
        row(&["USB vendor ID", &format!("0x{:04X}", usb::VID)]),
        row(&["USB product ID", &format!("0x{:04X}", usb::PID)]),
        row(&["USB interface", &usb::INTERFACE.to_string()]),
        row(&["USB interface class", &hex(usb::INTERFACE_CLASS)]),
        row(&["USB interface subclass", &hex(usb::INTERFACE_SUBCLASS)]),
        row(&["USB interface protocol", &hex(usb::INTERFACE_PROTOCOL)]),
        row(&["USB interface string", usb::INTERFACE_STRING]),
        row(&["USB bulk OUT endpoint", &hex(usb::EP_OUT)]),
        row(&["USB bulk IN endpoint", &hex(usb::EP_IN)]),
        row(&["USB OPEN_SESSION bRequest", &hex(usb::OPEN_SESSION)]),
    ]
}

#[test]
fn every_table_row_matches_the_crate() {
    let mut want = BTreeMap::new();
    for (title, rows) in [
        ("B.1 Request kinds", request_kinds()),
        ("B.2 Response kinds", response_kinds()),
        ("B.3 Error codes", error_codes()),
        ("B.4 Feature bits", feature_bits()),
        ("B.5 Flag bits", flag_bits()),
        ("B.6 Reset bits", reset_bits()),
        ("B.7 Outcomes", outcomes()),
        ("B.8 Bus modes", bus_modes()),
        ("B.9 TB_EXCHANGE expect", expects()),
        ("B.10 osc rates", rates(bus::OSC_RATES)),
        ("B.11 tinyboot rates", rates(bus::TB_RATES)),
        ("B.12 Other values", other_values()),
    ] {
        want.insert(title.to_string(), rows);
    }
    let got = tables();
    assert_eq!(
        got.keys().collect::<Vec<_>>(),
        want.keys().collect::<Vec<_>>()
    );
    for (title, rows) in &want {
        assert_eq!(&got[title], rows, "table {title}");
    }
}
