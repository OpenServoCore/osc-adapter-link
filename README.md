# osc-adapter-protocol

[![CI](https://github.com/OpenServoCore/osc-adapter-protocol/actions/workflows/ci.yml/badge.svg)](https://github.com/OpenServoCore/osc-adapter-protocol/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)

osc-adapter-protocol builds and parses the records of the OSC adapter protocol, which a client exchanges with an adapter that owns an [OpenServoCore](https://github.com/OpenServoCore) servo bus. The crate is `no_std`, allocation-free and has no required dependencies. [`docs/specification.md`](https://github.com/OpenServoCore/osc-adapter-protocol/blob/main/docs/specification.md) specifies the protocol for a client or an adapter in any language. Its appendix A holds byte examples and appendix B the value tables, and the crate's tests check both.

## Getting started

The crate needs Rust 1.92 or later. It is not on crates.io, so it is taken from git:

```toml
[dependencies]
osc-adapter-protocol = { git = "https://github.com/OpenServoCore/osc-adapter-protocol", branch = "main" }
```

A client opens a session, sends GET_INFO and reads the INFO that answers it:

```rust
use osc_adapter_protocol::envelope;
use osc_adapter_protocol::kind;
use osc_adapter_protocol::request::Request;
use osc_adapter_protocol::response::Response;
use osc_adapter_protocol::result::Info;

let mut out = [0u8; 16];
let n = Request::GetInfo.encode(&mut out, 1)?;
assert_eq!(out[..n], [3, 0, kind::GET_INFO, 1, 0]);
// The client writes `out[..n]` to the adapter.

# let mut stream = [0u8; 64];
# let mut sent = Info::default();
# sent.max_request = 512;
# let len = osc_adapter_protocol::response::done(&mut stream, 1, kind::GET_INFO, &sent)?;
# let stream = &stream[..len];
// `stream` holds the bytes read back from the adapter.
let (record, used) = envelope::split(stream, 256)?.expect("one whole record");
assert_eq!((record.seq, used), (1, stream.len()));
let Response::Done { kind: kind::GET_INFO, result } = Response::parse(&record)? else {
    panic!("no DONE for GET_INFO");
};
let info = Info::parse(result)?;
assert_eq!(info.max_request, 512);
# Ok::<(), Box<dyn core::error::Error>>(())
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.

Unless stated otherwise, any contribution submitted for inclusion in this work is licensed as above, without any additional terms or conditions.
