# Changelog

## Unreleased

The first release.

- The records of the link for a client: every request and response kind, the error codes, feature bits and bus modes, the builders and parsers of the records, INFO and the exchange result, and the adapter's USB IDs and session request.
- `request` re-exports the bus commands `Command`, `TbExpect` and `Outcome` of `osc-bus-controller`.
- The link specification, in `docs/osc-adapter-link.md`.
- The crash fields of `Diag` are `cause`, `pc` and `addr`. `cause` is the chip's code for the last trapped exception, `pc` the address of the instruction that trapped and `addr` the faulting address.
- ADAPTER_PANIC (`0x67`), an instrument request that makes the adapter's firmware panic, so the crash record can be tested without a debug probe.
- Every record builder returns a `Result`, with `record::Error::DoesNotFit` when the record does not fit in the buffer. No builder panics.
