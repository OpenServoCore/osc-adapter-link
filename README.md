# osc-adapter-link

[![CI](https://github.com/OpenServoCore/osc-adapter-link/actions/workflows/ci.yml/badge.svg)](https://github.com/OpenServoCore/osc-adapter-link/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)
[![Rust 1.92+](https://img.shields.io/badge/rust-1.92%2B-orange)](Cargo.toml)

osc-adapter-link holds the records that a client exchanges with the OSC USB adapter, and the specification of that link.

The OSC USB adapter connects a PC to a bus of [OpenServoCore](https://github.com/OpenServoCore) smart servos. It is a WCH-LinkE debug probe that runs the [osc-adapter-ch32](https://github.com/OpenServoCore/osc-adapter-ch32) firmware. The adapter runs the bus and keeps every timing rule of the [OSC protocol](https://github.com/OpenServoCore/osc-protocol) itself, so a client on the PC never touches the wire. The client sends requests over USB as length-prefixed records, and reads the adapter's answers as records too. This crate builds and parses those records in Rust, and [`docs/osc-adapter-link.md`](docs/osc-adapter-link.md) specifies them for a client written in any language.

## Highlights

- Builders and parsers for every request and response record of the link.
- Every request gets exactly one final `DONE` or `ERROR`, matched by its sequence number. A bus exchange streams the servos' replies before it.
- `no_std`, allocation-free and no I/O. Builders write into the caller's buffer and parsers borrow from it.
- A Rust program that only wants to drive servos can use [osc-client](https://github.com/OpenServoCore/osc-client) instead. osc-client also opens the session, moves the USB transfers and runs the jobs that take many steps.

## Getting started

The crate needs Rust 1.92 or later. It is not on crates.io, so it is taken from git:

```toml
[dependencies]
osc-adapter-link = { git = "https://github.com/OpenServoCore/osc-adapter-link", branch = "main" }
```

A client finds the adapter by `osc_adapter_link::usb::VID` and `PID`, claims interface 0 and sends the vendor control request `USB_REQ_OPEN_SESSION` on endpoint 0. That opens a session. The client then writes request records to bulk endpoint 1 OUT and reads response records from bulk endpoint 1 IN. The first request of a session is `GET_INFO`:

```rust
use osc_adapter_link::record::{self, Info, Record, Response};

/// Builds GET_INFO on sequence number 1, with an empty body, into `buf`.
/// The client writes the returned bytes to endpoint 1 OUT with its USB library.
fn info_request(buf: &mut [u8]) -> Result<&[u8], record::Error> {
    record::request(buf, record::GET_INFO, 1, &[])
}

/// Splits the bytes read from endpoint 1 IN into records and returns the
/// INFO of the DONE that answers sequence number 1.
fn read_info(mut stream: &[u8]) -> Option<Info> {
    // `Ok(None)` means the rest is the start of a record that the next read completes.
    while let Ok(Some((rec, used))) = Record::parse(stream) {
        stream = &stream[used..];
        if rec.seq != 1 {
            continue;
        }
        match Response::parse(&rec) {
            Some(Response::Done { kind: record::GET_INFO, result }) => return Info::parse(result),
            Some(Response::Error { .. }) => return None,
            _ => {}
        }
    }
    None
}
```

INFO reports the adapter's features, its size limits, its tick rate and the bus state that the session starts with.

## Concepts

**Sessions.** A session is one client's ownership of the adapter. Opening one drops every record the adapter had not yet sent, cancels a bus request that is still running and returns the bus to osc mode. In osc mode the bus runs the OSC protocol. The bus rate, the response deadline and the power rails belong to the bus and stay as they were. A client opens a new session each time it connects, so it never reads a record left over from the client before it.

**One answer per request.** Every record is `len kind seq body`. The client picks `seq`, and every response to that request carries it. A request draws exactly one `DONE` or `ERROR`, and a bus exchange may stream `FRAME` records with the servos' replies before it. Records can span USB packets and transfers, so a client splits the stream by record length and never by packet.

**Immediate and bus requests.** A bus request owns the bus until its `DONE`. Only one bus request is outstanding at a time. The adapter answers another bus request sent meanwhile with `ERROR BUSY`. The adapter answers immediate requests, such as `GET_INFO`, at once, even while a bus request runs.

**Bus modes.** The bus runs one of two protocols. The OSC protocol is for servos that run their firmware. The protocol of [tinyboot](https://github.com/OpenServoCore/tinyboot) is for servos that wait in the tinyboot bootloader. `SET_BUS` names the mode and the rate together. The adapter answers `WRONG_MODE` to a request that does not belong to the current mode. Thus a client cannot mix the two protocols on the wire.

**Matching builds.** Before 1.0, the crate does not promise that a client and an adapter built from different source revisions work together. Therefore both are built from the same revision of this crate. A client reads the adapter's features from INFO and never probes for one.

## Further reading

- [The link specification](docs/osc-adapter-link.md): sessions, every record and its body, the error codes, the bus modes, the USB carrier and the instrument requests for the bench.
- The API docs, built with `cargo doc --open` from a project that depends on the crate.
- [OSC protocol specification](https://github.com/OpenServoCore/osc-protocol/blob/main/docs/specification.md): the frames inside `OSC_EXCHANGE` requests and `FRAME` records.
- [osc-client](https://github.com/OpenServoCore/osc-client): the Rust client library built on this crate.
- [osc-adapter-core](https://github.com/OpenServoCore/osc-adapter-core) and [osc-adapter-ch32](https://github.com/OpenServoCore/osc-adapter-ch32): the adapter firmware, the other end of the link.

## Contributing

There is no separate contributing guide. CI runs these checks on every pull request, and they can be run locally first:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
```

CI also runs the tests on Rust 1.92 and under Miri (`cargo +nightly miri test`).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.

Unless stated otherwise, any contribution submitted for inclusion in this work is licensed as above, without any additional terms or conditions.
