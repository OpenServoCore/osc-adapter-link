# osc-adapter-link

osc-adapter-link holds the records a client exchanges with an OSC USB adapter: the request and response kinds, their builders and parsers, and the adapter's USB identity. A client program on the USB host builds requests with it and parses the adapter's answers, and leaves the USB transfers to its own code. The crate is `no_std` and does no I/O. The link is specified in [`docs/osc-adapter-link.md`](docs/osc-adapter-link.md). It was built for [OpenServoCore](https://github.com/OpenServoCore), an open smart servo project.

## Getting started

```toml
[dependencies]
osc-adapter-link = { git = "https://github.com/OpenServoCore/osc-adapter-link", branch = "main" }
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.

Unless stated otherwise, any contribution submitted for inclusion in this work is licensed as above, without any additional terms or conditions.
