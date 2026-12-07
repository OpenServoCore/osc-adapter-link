# osc-adapter-protocol

[![CI](https://github.com/OpenServoCore/osc-adapter-protocol/actions/workflows/ci.yml/badge.svg)](https://github.com/OpenServoCore/osc-adapter-protocol/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)
[![Rust 1.92+](https://img.shields.io/badge/rust-1.92%2B-orange)](Cargo.toml)

osc-adapter-protocol is a `no_std` Rust crate that builds and parses the records of the OSC adapter protocol. OSC is short for [OpenServoCore](https://github.com/OpenServoCore). The protocol links a program on a computer to a bus of OpenServoCore servos.

An adapter is a USB device that owns the servo bus and keeps all of the bus timing. A client is a program on a computer that uses the servos through the adapter. The client sends requests, and the adapter answers each one. The crate holds the builders and parsers for both ends. It is for a person who writes a client library or adapter firmware. It does no I/O. A program that only needs to drive servos uses a client library such as [osc-client](https://github.com/OpenServoCore/osc-client). The [specification](docs/specification.md) defines the protocol for any language.

## Highlights

- Builders and parsers for every request, every response and every result of protocol version 1.
- `no_std`, no allocation, no `unsafe` and no required dependencies. Parsers read records in place.
- Strict parsers for requests, and tolerant parsers for responses that read what a newer adapter adds.
- The constants of the USB bulk binding: the device and interface IDs, the endpoints and the request that opens a session.

## Getting started

The crate needs Rust 1.92 or later. It is not on crates.io. Add it as a git dependency:

```toml
[dependencies]
osc-adapter-protocol = { git = "https://github.com/OpenServoCore/osc-adapter-protocol", branch = "main" }
```

A client asks the adapter for INFO. INFO holds the adapter's version, features and limits. In this example both ends run in one program, so it needs no hardware.

```rust
use osc_adapter_protocol::envelope;
use osc_adapter_protocol::kind;
use osc_adapter_protocol::request::Request;
use osc_adapter_protocol::response::{self, Response};
use osc_adapter_protocol::result::Info;

// The client builds GET_INFO on seq 1 and writes the bytes to the adapter.
let mut to_adapter = [0u8; 16];
let n = Request::GetInfo.encode(&mut to_adapter, 1).unwrap();
assert_eq!(to_adapter[..n], [0x03, 0x00, 0x00, 0x01, 0x00]);

// The adapter accepts requests of up to 512 bytes and reports that in INFO.
let mut info = Info::default();
info.max_request = 512;

// The adapter splits the record off its stream. `split` returns the record
// and its length, or `None` while the bytes hold less than one whole record.
// Its second argument is the longest record that this end accepts.
let (record, _) = envelope::split(&to_adapter[..n], 512).unwrap().unwrap();
assert_eq!(Request::parse(record.kind, record.body), Ok(Request::GetInfo));

// It answers with DONE, which echoes the request kind and carries INFO.
let mut to_client = [0u8; 64];
let m = response::done(&mut to_client, record.seq, record.kind, &info).unwrap();

// The client splits the response off its stream, with its 64-byte buffer as
// the limit, and reads INFO.
let (record, _) = envelope::split(&to_client[..m], 64).unwrap().unwrap();
assert_eq!(record.seq, 1);
let Ok(Response::Done { kind: kind::GET_INFO, result }) = Response::parse(&record) else {
    panic!("expected DONE for GET_INFO");
};
let info = Info::parse(result).unwrap();
assert_eq!(info.max_request, 512);
```

## Feature flags

All features are off by default.

| Feature | What it turns on |
|---|---|
| `instrument` | The instrument requests (WIRE_SEND to ADAPTER_PANIC) and their results `Released`, `Edges` and `EdgeLists`. Without it, `Request::parse` reads these kinds as unknown. |
| `dma-buffers` | `Parts::from` for a `Region` of bytes from a ring of the [`dma-buffers`](https://crates.io/crates/dma-buffers) crate. |
| `defmt` | `defmt::Format` for every public type. |

## Concepts

### The three parts of the specification

The specification has three parts, and the crate follows them. Part I is the records. The modules `envelope`, `request`, `response`, `result`, `code`, `kind` and `bus` hold Part I. Each record is a 5-byte header and a body. The header is `len(2) kind(1) seq(2)`, with the widths in bytes. `len` counts the bytes after itself. Every multi-byte field is little-endian. GET_INFO on `seq` 1, for example, is the 5 bytes `03 00 00 01 00`. Part II is the carrier contract. The crate has no code for Part II. The contract lists what the records need from the link, such as two ordered byte streams and a way to open a session. The caller supplies that link. Part III is the carrier bindings. The `usb` module holds Part III. It has the constants of the USB bulk binding. USB bulk is the only binding of version 1.

### Splitting a stream

A record can span USB transfers, and one transfer can hold several records. Each end splits its stream with `envelope::split`, by the `len` field only. `split` returns `Ok(None)` while the bytes hold less than one whole record. The `max` argument is the longest record that the reader accepts. For an adapter it is `max_request`, and for a client it is `max_response`. Both come from INFO. An error from `split` is a framing breach (specification sec 3.5). After a breach, the reader cannot find the start of the next record. An adapter that finds a breach sends the ERROR that `response::framing` builds. The adapter then ignores its stream until the next session opens. A client that finds a breach opens a new session.

### Sessions and requests

Each binding defines how a session opens (specification sec 2). For USB, the control request `usb::OPEN_SESSION` opens it. The first request of a session is GET_INFO. `Info::parse` reads only an INFO of version 1. It returns `DecodeError::Version` for any other version. A client that finds another version sends only GET_INFO and ADAPTER_IAP. The client gives each request in flight its own `seq`. Every response to that request carries the same `seq`. A bus request uses the servo bus. Only one bus request runs at a time. The other requests, such as GET_INFO, are immediate, and the adapter answers them at once (specification sec 3.2). For a bus request, the adapter can send FRAME records first. Every request then ends with exactly one DONE or one ERROR. `Response::ends_request` is true for a DONE or an ERROR and false for every other response. On the adapter, `kind::admit` runs the kind, feature and mode checks. Specification sec 3.4 puts these checks first, before the body check. `DecodeError::code` gives the ERROR code for a body that does not parse.

### Strict requests, tolerant responses

`Request::parse` refuses a body that is too short or too long, has a reserved bit set or has a field out of range. The adapter must refuse the same bodies. `Request::encode` refuses the same values, so a client cannot build a request that the adapter refuses for its layout. The response and result parsers accept a result that is longer than the layout they know. They ignore reserved bits. A response kind, error code, outcome or bus mode that the crate does not know parses as `Response::Unknown` or as an `Other` value.

### Bytes in place

An adapter often keeps bytes in a ring buffer. `Parts` holds bytes in two pieces. The FRAME builders can therefore take a payload that wraps at the end of a ring, with no copy. An adapter that copies a payload into the record itself uses the split builders: `osc_frame_room` or `tb_frame_room` gives the payload's place in the record, and `osc_frame_seal` or `tb_frame_seal` then writes the rest of the record around it. `Request::tail` gives the variable end of a request body as a `Tail`, with its offset in the body. The adapter can then use those bytes where they are.

## Further reading

- [The OSC adapter protocol specification](docs/specification.md): the rules for a client and an adapter in any language. Appendix A has byte examples, and appendix B has the value tables. The tests of this crate check both. The API documentation cites its sections as `adapter-protocol sec N`.
- The API documentation: `cargo doc --open --all-features`.
- [CHANGELOG.md](CHANGELOG.md): the changes in each release.
- [osc-protocol](https://github.com/OpenServoCore/osc-protocol): the OSC protocol, which the adapter speaks to the servos on the bus.
- [osc-client](https://github.com/OpenServoCore/osc-client): a client library for host programs.
- [osc-adapter-core](https://github.com/OpenServoCore/osc-adapter-core): the chip-independent part of the adapter firmware.

## Contributing

Bug reports and pull requests are welcome on [GitHub](https://github.com/OpenServoCore/osc-adapter-protocol). CI runs these on every pull request. A contributor can run them locally first:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features
```

CI also runs clippy and the tests with no features and with each feature alone, the tests on Rust 1.92, and a build for `riscv32imac-unknown-none-elf`.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.

Unless stated otherwise, any contribution submitted for inclusion in this work is licensed as above, without any additional terms or conditions.
