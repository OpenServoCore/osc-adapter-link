# Changelog

## Unreleased

The first release, protocol version 1.

- `envelope`: the record header, `split` to cut a record off a byte stream with the framing check, and the reserved `seq` and kind of the framing breach.
- `request::Request`: every request kind with its body. `parse` reads a body strictly and in place, `tail` names the variable bytes by their offset in the body, and `encode` builds the record and refuses what the parser refuses.
- `response`: `Response::parse` for FRAME, DONE and ERROR, with newer response kinds read as `Unknown`; the osc and tinyboot frame parsers; the FRAME, DONE, ERROR and framing-breach builders. The FRAME builders also come split as `osc_frame_room` / `osc_frame_seal` and `tb_frame_room` / `tb_frame_seal`, for a payload that the caller copies into the record.
- `result`: INFO with its protocol version and `Diag`, the exchange result, the SET_BUS and RAILS results, all with tolerant parsers and an `Encode` builder.
- `code`: the error codes, bus modes, outcomes, the tinyboot `expect` value and the feature bits, with an `Other` value for a code from a newer peer.
- `kind`: the request and response kinds, and `admit` for the admission checks in the specification's order.
- `bus`: the osc and tinyboot rates, the rescue rate and the tinyboot request status.
- `usb`: the USB bulk binding's identity, interface, endpoints and the session-open request.
- `Parts` and `Tail` for bytes in two pieces and for in-place tails.
- Feature `instrument`: the instrument requests and their results, `Released`, `Edges` and `EdgeLists`.
- Feature `dma-buffers`: `Parts` from a `dma_buffers::ring::Region`.
- Feature `defmt`: `defmt::Format` for every public type.
- The specification, `docs/specification.md`, with byte examples (appendix A) and the value tables (appendix B) that the tests check.
