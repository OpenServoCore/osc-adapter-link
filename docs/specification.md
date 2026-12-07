# OSC adapter protocol

This document specifies the OSC adapter protocol. A client uses it to
reach the servos on a bus through an adapter. The client is a program on a
host computer. The adapter is the device that owns the servo bus and runs
every deadline of the bus protocols itself. The client never touches the
wire. It sends requests, and the adapter answers with responses.

The servo bus carries two protocols, and the adapter speaks both. Running
servos speak the OSC protocol. Servos that wait in their bootloader speak
tinyboot. One of the two is live at a time (sec 6). The adapter enforces
this, so a client cannot mix the two on the wire.

The adapter owns the wire. Framing, CRC, breaks, reply windows and pacing
are the adapter's work. A request names what to exchange, and the adapter
decides how.

## 1. Scope and conventions

Every statement in this document is a rule. It binds every client and
every adapter. A paragraph that starts with "Note:" and all of sec 12 are
the exceptions. They explain the rules and bind nobody.

### 1.1 Terms

- **Client.** The program that sends requests.
- **Adapter.** The device that owns the servo bus and answers requests.
- **Record.** One message of this protocol, a header and a body (sec 3.1).
- **Request, response.** A record from the client to the adapter is a
  request. A record from the adapter to the client is a response.
- **Result.** What a request returns. It is the body of the DONE that ends
  the request, after the echoed kind (sec 3.3).
- **Carrier.** What moves the two byte streams between the client and the
  adapter.
- **Binding.** The specification of one carrier. It says how that carrier
  meets the carrier contract (sec 10).
- **Session.** One client's ownership of the carrier, from one open to the
  next (sec 2).
- **osc, tinyboot.** The two bus protocols. osc is the OSC protocol.
  tinyboot is the protocol of the servo bootloader.
- **Tick.** One count of the adapter's free-running clock (sec 3.7).
- **Break, bare break, byte-time, status.** As in protocol sec 1.1.

### 1.2 Conventions

- Every multi-byte field is little-endian.
- A layout lists its fields in order as `name(width)`, with the width in
  bytes. A field with no width runs to the end of the body.
- A range written `a..=b` includes both ends. `0x2_` means the kinds
  `0x20` to `0x2F`.
- Rates are in bits per second.
- A sender writes every reserved bit as 0. A client ignores reserved bits
  in a response (sec 4). An adapter refuses a request with a reserved bit
  set (sec 3.4).
- A bare "sec N" is a section of this document. "protocol sec N" is a
  section of the
  [OSC protocol specification](https://github.com/OpenServoCore/osc-protocol/blob/main/docs/specification.md).

### 1.3 Three parts

- **Part I, records (secs 2 to 9).** The records and what each one does.
  Nothing in Part I depends on the carrier.
- **Part II, the carrier contract (sec 10).** The properties that the
  records need from a carrier.
- **Part III, carrier bindings (secs 11 and 12).** How a carrier provides
  those properties. USB bulk (sec 11) is the one binding of version 1.
  Sec 12 is informative.

### 1.4 Optional parts

Some requests need a feature that an adapter may not have. INFO's
`features` lists the features the adapter has (sec 5.1). The optional
features are RAILS (sec 5.2), ADAPTER_IAP (sec 5.3), TINYBOOT (sec 8) and
INSTRUMENT (sec 9). Everything else is required. An adapter answers
UNSUPPORTED to a request whose feature it does not have.

# Part I. Records

## 2. Sessions

A session is one client's ownership of the carrier. The client opens it
with the open that its binding defines (sec 10, property 5, and sec 11.3
for USB). A session ends when the next one opens, or when the carrier
reports the adapter's end (sec 10, property 6).

When a session opens, the adapter does three things:

- It drops every response that it has not yet delivered and any request
  that it has received only in part.
- It cancels a bus request that is still running. It stops driving the
  wire and collecting replies, and it sends no record for that request.
  The new session's first bus request is accepted at once. Its frame waits
  until no reply to the old request can still arrive. That is the rest of
  the old reply window and then 64 byte-times of silence (protocol
  sec 3.4). A byte received in that time extends the old window as it
  would have for the old request. A stream window and a tinyboot window
  are fixed (sec 7.2, sec 8.1), and no byte extends them.
- It returns the bus to osc mode (sec 6). The rate stays when it is an osc
  rate. Otherwise the rate becomes 500000.

The bus rate as the rule above leaves it, the response deadline
(sec 7.5), the rails (sec 5.2), the edge capture (sec 9.2) and the
adapter's health fields (sec 5.1) persist across sessions. They belong
to the bus and the adapter, and not to the client. INFO reports the bus
state (sec 5.1).

The first request of a session is GET_INFO. The open dropped the old
responses, so its answer is the first record that the client reads. The
client checks INFO's `version` before it sends anything else (sec 4).

## 3. Records

### 3.1 The envelope

Every record, in either direction, has this layout:

| Field | Width | Content |
|---|---|---|
| `len` | 2 | the number of bytes after this field |
| `kind` | 1 | the record kind |
| `seq` | 2 | the sequence number of the request |
| `body` | `len - 3` | as the kind defines |

A record is `2 + len` bytes long. `len` is at least 3, so a record is 5 to
65537 bytes long. Each end splits its stream into records by `len` only
(sec 10, property 2).

- Request kinds are `0x00..=0x7F`. Response kinds are `0x80..=0xFF`.
- The client chooses the `seq` of each request. Every response to that
  request carries the same `seq`. Responses to requests in flight are told
  apart by `seq`, so a client gives each of them its own `seq`.
- `seq` `0xFFFF` is reserved. The framing breach is the only record that
  uses it (sec 3.5). A request on `seq` `0xFFFF` is a framing breach.
- INFO's `max_request` is the longest request that the adapter accepts,
  and `max_response` is the longest response that it sends (sec 5.1). Both
  count the whole record, `2 + len`.

### 3.2 Request classes

- **Immediate requests** are answered at once, whether or not the bus is
  busy. They are GET_INFO, RAILS, EDGE_DRAIN, CAPTURE_RESET and
  ADAPTER_PANIC. ADAPTER_PANIC resets the adapter in place of an answer
  (sec 9.3).
- **Bus requests** own the bus until their DONE. Every other kind is a bus
  request. One bus request is outstanding at a time. Another bus request
  sent in that time answers ERROR BUSY.

A client may send immediate requests while a bus request is outstanding.
Their responses interleave with those of the bus request, and `seq` tells
them apart. Appendix B.1 gives the class of every request kind.

### 3.3 Responses

| Kind | Response | Body |
|---|---|---|
| `0x80` | FRAME | `slot(1) frame` |
| `0x81` | DONE | `kind(1) result` |
| `0x82` | ERROR | `kind(1) code(1)` |

Every request draws exactly one DONE or one ERROR, and no response with
that `seq` follows it. There are two exceptions. An ADAPTER_PANIC that the
adapter accepts draws no response (sec 9.3). A request behind an
ADAPTER_IAP that the adapter accepts draws no response either (sec 5.3).
A bus request may draw FRAMEs before its DONE.

- **FRAME** carries one clean frame received from the bus, with its
  framing and CRC checked and removed. `slot` is the position of the
  reply. It is 0 for a single reply, the list position in a group read
  chain, the arrival order under collect, and an arrival index that wraps
  in a telemetry stream. The layout of `frame` depends on the bus protocol
  (sec 7.1, sec 8.2).
- **DONE** echoes the kind of the request, and then the kind's result.
  Secs 5 to 9 give each result. A kind with an empty result draws a DONE
  with a body of one byte.
- **ERROR** echoes the kind of the request, and then an error code
  (sec 3.4). A request that draws an ERROR did nothing on the wire.

The adapter sends no FRAME or DONE that no request owns. It drops a bus
event that arrives while no request is outstanding, such as a status frame
after a DONE.

A FRAME, DONE or ERROR with a body shorter than its layout is malformed.
A client skips a response kind that it does not know (sec 4).

### 3.4 Error codes

| Code | Name | Meaning |
|---|---|---|
| `0x00` | MALFORMED | The body breaks the layout or the rules of its kind. It is too short or too long, has a reserved bit set, or has a field out of its range. |
| `0x01` | UNKNOWN_KIND | No request kind has this number. |
| `0x02` | UNSUPPORTED | The adapter does not have the feature that the kind needs (INFO `features`), or the bus mode that a SET_BUS names. |
| `0x03` | WRONG_MODE | The kind is not valid in the current bus mode (sec 6). |
| `0x04` | BUSY | Another bus request is outstanding. |
| `0x05` | BAD_RATE | The mode does not define the rate, or the adapter cannot make it. |
| `0x06` | BAD_ID | The osc id is not legal for the instruction. |
| `0x07` | BAD_INST | The osc instruction byte is not legal, or the instruction does not suit the request. |
| `0x08` | BAD_PAYLOAD | The osc payload does not fit the shape of the instruction. |
| `0x09` | TOO_LONG | The frame would be longer than the bus protocol or the adapter allows. |
| `0x0A` | FRAMING | A framing breach (sec 3.5). |

The adapter checks a request in this order, and it answers the first check
that fails:

1. The kind. UNKNOWN_KIND for a kind that version 1 does not define.
2. The feature. UNSUPPORTED when the adapter does not have the feature
   that the kind needs.
3. The mode. WRONG_MODE when the current bus mode does not admit the kind
   (sec 6).
4. The body. MALFORMED when the body breaks the layout or the rules of its
   kind, a `window_us` limit of sec 3.7 included. UNSUPPORTED for a bus
   mode that the adapter does not have (sec 6).
5. The bus. BUSY for a bus request while another bus request is
   outstanding.
6. The content. BAD_RATE, BAD_ID, BAD_INST, BAD_PAYLOAD and TOO_LONG.

For example, a malformed bus request sent while another bus request runs
answers MALFORMED.

### 3.5 Framing breaches

A stream of records with a length prefix has no point where a reader can
find the start of a record again. The adapter therefore treats a broken
envelope as a framing breach. A breach is one of these:

- a request with a `len` below 3, which leaves no room for `kind` and
  `seq`
- a request longer than `max_request` bytes, `2 + len`
- a request on `seq` `0xFFFF`

The adapter finds a `len` breach as soon as it has read `len`, before the
rest of the record arrives. On a breach the adapter drops everything it
has received, sends ERROR with `seq` `0xFFFF`, kind `0xFF` and code
FRAMING, and ignores the stream until the next session opens. Responses to
requests that the adapter took before the breach can still follow it. The
client opens a new session (sec 2). The open does not travel in the
stream, so it ends the breach (sec 10, property 5).

A client that reads a response with a `len` below 3, or one longer than
`max_response` bytes, has lost the stream in the same way. It opens a new
session.

### 3.6 Flow control

The carrier holds a writer back without loss while the other end takes no
bytes (sec 10, property 4). The adapter takes a request only when the
request is whole and only while it has room for the request's answer. It
sends a response only when the carrier takes it, and it drops no
response. A client that stops reading responses therefore also stops the
adapter from reading requests, and the client's writes then wait.

A client keeps reading responses while it writes requests. A client that
writes a batch of requests before it reads any response can deadlock.

The bus does not wait for the client. While responses wait, the frames
that the adapter receives from the bus wait in its receive buffer. A
telemetry burst can then lap that buffer (sec 7.2).

### 3.7 Ticks

Times in results are raw adapter ticks. The tick count is a free-running
`u32` that wraps. INFO reports `ticks_per_us` once, so records never
convert. A tick in a result is a moment. The difference of two ticks is a
span.

A `window_us` in a request spans less than 2^31 ticks, which is
`window_us x ticks_per_us < 2^31`. The adapter tells a deadline from a
moment already past by the half of the tick range ahead of it. A longer
window answers MALFORMED. The longest window is
`(2^31 - 1) / ticks_per_us` microseconds, rounded down.

## 4. Versions and forward compatibility

INFO's first byte is `version`. This document defines version 1.

**The stable core.** Every version keeps these parts unchanged, so that
any client can learn an adapter's version and replace its firmware:

- the envelope (sec 3.1)
- DONE `0x81` and ERROR `0x82` with their bodies
- the error codes `0x00` to `0x0A`
- GET_INFO (kind `0x00`, empty body) and INFO's first byte
- ADAPTER_IAP (kind `0x02`, empty body, empty result)
- the session open of each binding

**Additions keep the version.** Within a version the protocol only grows.
It can gain request kinds, response kinds, error codes, outcomes, bus
modes, feature bits, flag bits, and new fields at the end of a result. No
field changes its position, width or meaning, and no request layout
changes. A request that needs a new field is a new kind. Any other change
increments `version`.

**A reader of responses is tolerant.**

- A reader reads the fields it knows of a result that is longer than it
  knows, and ignores the rest. A result shorter than its layout in the
  reader's version is malformed.
- A reader ignores feature bits, flag bits and reserved bits that it does
  not know.
- A reader skips a response kind that it does not know, by its `len`. Only
  DONE or ERROR ends a request.
- An error code that a reader does not know means that the request failed
  and that nothing happened on the wire. The reader reports the number.
- A reader reports an outcome or a bus mode that it does not know as a
  number. An adapter sends a new outcome only to a request that uses the
  kind or the value introduced with it. A client that sends only what it
  knows therefore never receives one.

**The adapter is strict with requests.** A body longer or shorter than the
layout of its kind, or a reserved bit set, answers MALFORMED. An unknown
kind answers UNKNOWN_KIND. A bus mode that the adapter does not have
answers UNSUPPORTED.

**What a client does with the version.** The adapter never learns the
client's version. A client checks `version` in the first INFO of a
session. On a version that it implements, it goes on. On any other
version, newer or older, it sends nothing but GET_INFO and ADAPTER_IAP,
and it reports both numbers. A client tests a feature bit before it sends
the requests of that feature, and it never probes.

## 5. Adapter requests (`0x0_`)

| Kind | Request | Body | DONE result |
|---|---|---|---|
| `0x00` | GET_INFO | empty | INFO (sec 5.1) |
| `0x01` | RAILS | `state(1) mask(1)` | `state(1)` |
| `0x02` | ADAPTER_IAP | empty | empty |

### 5.1 GET_INFO

GET_INFO has an empty body. Its result is INFO, 50 bytes:

`version(1) features(2) ticks_per_us(4) max_request(2) max_response(2)
max_tb_payload(2) mode(1) bps(4) deadline_us(2) diag(30)`

- **`version`.** The protocol version, 1 (sec 4).
- **`features`.** Bit 0 is INSTRUMENT (sec 9), bit 1 RAILS (sec 5.2),
  bit 2 ADAPTER_IAP (sec 5.3) and bit 3 TINYBOOT (sec 8). The other bits
  are reserved. Every adapter has osc mode, so it has no bit.
- **`ticks_per_us`.** Adapter ticks per microsecond (sec 3.7).
- **`max_request`, `max_response`.** The longest record in each
  direction, in bytes, `2 + len`. A client checks the length of each
  request against `max_request` before it sends it. A longer request is a
  framing breach (sec 3.5). Until a client has read INFO it does not know
  `max_response`, and the room that it has for a response is its only
  limit. INFO can gain fields within a version (sec 4), so a client leaves
  room for an INFO longer than 50 bytes.
- **`max_tb_payload`.** The longest tinyboot data that the adapter
  carries in one frame, in either direction. It is 0 without TINYBOOT.
- **`mode`, `bps`, `deadline_us`.** The bus state that the session
  inherited (sec 2). They are the mode and the rate (sec 6) and the
  response deadline (sec 7.5). A client that learns the rate of the fleet
  from INFO does not have to search for it.
- **`diag`.** The adapter's health, `reset(1) phase(1) crash_seq(4)
  cause(4) pc(4) addr(4) crystal_fail(4) resets(4) uptime_ms(4)`.
  - `reset` holds the reset-cause flags that the adapter read at its boot.
    Bit 0 is pin, 1 power-on, 2 software, 3 independent watchdog, 4 window
    watchdog and 5 low power (appendix B.6). A chip that does not record a
    cause leaves its bit 0.
  - `phase` is where the adapter's main loop was when that reset came. 0
    means none on record. The other values name the steps of the adapter's
    own loop.
  - `crash_seq`, `cause`, `pc` and `addr` are the last exception that the
    adapter trapped, or its last panic. The adapter keeps them across
    resets. For an exception, `cause` is the chip's code for it, `pc` the
    address of the instruction that trapped, and `addr` the faulting
    address or the other value that the trap reports. On a RISC-V chip
    they are `mcause`, `mepc` and `mtval`. A panic has `cause`
    `0xFFFFFFFF`, `pc` the return address in the code that panicked, and
    `addr` the return address in the core panic function that it called.
    Either address is 0 when the adapter could not read it. `crash_seq`
    counts exceptions and panics together, and 0 means none on record.
  - `crystal_fail` counts crystal start failures. `resets` counts resets
    since power-on.
  - `uptime_ms` is live and wraps after about 49 days. A value shorter
    than the time since the client last saw the adapter means that the
    adapter restarted.

  An adapter without these facts, such as a simulator, reports zeros.

### 5.2 RAILS

RAILS drives the adapter's target power rails, on an adapter that has
them (RAILS feature). Bit 0 is 3V3, and bit 1 is 5V. Bits 2 to 7 are
reserved, in `state` and in `mask`. Which rails an adapter has, and which
are on at boot, is a fact of its board. A rail that the board does not
have reads 0, and a request to turn it on changes nothing.

Only the rails set in `mask` change, to their bits in `state`. `mask` 0
reads the rails and drives none. The result `state(1)` is the state of the
rails after the change, with the same bits.

### 5.3 ADAPTER_IAP

ADAPTER_IAP hands the adapter to its resident loader, which replaces the
adapter's own firmware (ADAPTER_IAP feature). It is a bus request, so it
waits until the bus is idle. Its DONE, with an empty result, is the last
record of the session: the adapter ignores every request behind an
ADAPTER_IAP that it accepts, as it ignores the stream after a framing
breach (sec 3.5). The adapter then leaves the carrier and comes back as
its loader (sec 10, property 6). This request updates the adapter itself.
Updating a servo is a different matter (sec 8).

Note: the adapter waits a short time for the client to read the DONE
before it hands over. A client that stops reading after it sends
ADAPTER_IAP can miss the DONE.

## 6. Bus modes (`0x1_`)

| Kind | Request | Body | DONE result |
|---|---|---|---|
| `0x10` | SET_BUS | `mode(1) bps(4)` | `mode(1) bps(4)` |

The bus is in one mode at a time. Mode 0 is osc. Mode 1 is tinyboot, and
it needs the TINYBOOT feature. SET_BUS always names both the mode and the
rate, so the rate after a switch is never one left from before.

- **osc rates.** 500000, 1000000, 2000000 and 3000000. 500000 is the
  rescue rate of every servo (protocol sec 2, sec 8.1).
- **tinyboot rates.** 9600, 19200, 38400, 57600, 115200, 230400, 460800,
  500000, 921600, 1000000, 1500000, 2000000, 2500000 and 3000000, less any
  rate that the adapter cannot make within 2%.

SET_BUS answers UNSUPPORTED for a mode other than 0 and 1, and for mode 1
on an adapter without TINYBOOT. It answers BAD_RATE for a rate that the
mode does not list, or one that the adapter cannot make. Its result is the
bus state after the switch, `mode(1) bps(4)`.

A switch is a bus request, so it waits until the bus is idle. After every
SET_BUS the adapter keeps the wire quiet for 64 byte-times at the new rate
before the next frame. This is a margin. No receiver's framing depends on
it (protocol sec 3.4).

The modes admit these kinds:

| Kinds | osc mode | tinyboot mode |
|---|---|---|
| `0x00..=0x02` adapter, `0x10` SET_BUS | yes | yes |
| `0x20..=0x23` osc | yes | WRONG_MODE |
| `0x30` TB_EXCHANGE | WRONG_MODE | yes |
| `0x60..=0x64` wire ops | yes | WRONG_MODE |
| `0x65..=0x67` EDGE_DRAIN, CAPTURE_RESET, ADAPTER_PANIC | yes | yes |

The mode sets how the adapter finds replies, and what it puts on the
wire. In osc mode every frame follows a break, and the adapter finds
replies by their breaks. In tinyboot mode the adapter never puts a break
or a pulse on the wire, and it finds replies by their sync word
(sec 8.2). The mode keeps the wire free of osc traffic whatever the client
sends. For this reason the osc requests and the wire ops answer
WRONG_MODE in tinyboot mode.

Tinyboot mode assumes that no running servo listens. The client moves
every servo on the wire to its bootloader before the first TB_EXCHANGE,
and it resets all of them to their firmware after the last. Every
bootloader on the wire can be addressed, and it stays silent until it is
selected. The whole fleet can therefore wait in tinyboot mode together.

Note: a running servo starts a frame only at a break. Bytes with no break
ahead of them never delay its next frame, at any tinyboot rate (protocol
sec 3.4). A tinyboot rate below the servo's rate can hold the wire low
long enough to read as a break. At 19200 and below, a `0x00` byte is long
enough to read as a rescue pulse (protocol sec 8.1).

A new session returns the bus to osc mode (sec 2). A client that stops in
the middle of an update leaves no adapter in tinyboot mode. The servos
wait in their bootloaders for the next session to find them.

## 7. osc requests (`0x2_`)

| Kind | Request | Body | DONE result |
|---|---|---|---|
| `0x20` | OSC_EXCHANGE | `id(1) inst(1) payload` | exchange (sec 7.3) |
| `0x21` | OSC_RESCUE | empty | exchange (sec 7.3) |
| `0x22` | OSC_DEADLINE | `us(2)` | empty |
| `0x23` | OSC_STREAM | `window_us(4) id(1) inst(1) payload` | exchange (sec 7.3) |

### 7.1 OSC_EXCHANGE

OSC_EXCHANGE sends one instruction of the OSC protocol, of any opcode,
management included. `id`, `inst` and `payload` are the instruction's ID,
instruction byte and payload (protocol sec 3.1). The adapter adds the
break, the length and the CRC. It finds the shape of the instruction from
`id`, `inst` and `payload` (protocol sec 4). It answers BAD_ID, BAD_INST,
BAD_PAYLOAD or TOO_LONG before anything goes on the wire. It then sends
the frame and collects what the shape owes:

- **No reply.** For NOREPLY, a silent broadcast, a group write or a CAL,
  the DONE comes when the frame, or the CAL train, has left the wire. The
  outcome is SENT.
- **One reply**, or a **chain** of replies for a group read (protocol
  sec 5). The outcome is COMPLETE when every reply arrived.
- **Collect until quiet** for a broadcast ENUM (protocol sec 8.2). The
  outcome is COMPLETE when the window ends.

The adapter sizes every reply window itself. It uses the response
deadline (sec 7.5), the wire time of the reply and the flash time that the
instruction is allowed (protocol sec 8.4). A window starts when the frame
has left the wire, and every byte received starts it again. A window that
ends before an owed reply arrives ends the request with TIMEOUT.

The `frame` of an osc FRAME is `id(1) inst(1) payload`. Each status frame
received with a correct CRC draws one FRAME.

Status frames that arrive after the DONE belong to no request, and the
adapter drops them (sec 3.3). A client that arms a telemetry burst
(protocol sec 4.4) collects it with OSC_STREAM.

A CAL broadcast (protocol sec 8.3) is followed by its train of
`gaps + 1` bare breaks. The adapter sends the first break `gap_us` after
the CAL frame has left the wire. It sends each later break `gap_us` after
the time set for the break before it. Work for other requests can delay a
break, and sec 11.5 gives how the USB binding times the train around
them. A client that needs the announced spacing sends nothing after the
CAL request until its DONE.

### 7.2 OSC_STREAM

OSC_STREAM sends one osc instruction that arms a telemetry burst
(protocol sec 4.4), and it collects the burst in one window. `id`, `inst`
and `payload` are as in OSC_EXCHANGE.

- `window_us` is at least 1, and it spans less than 2^31 ticks (sec 3.7).
  Any other value answers MALFORMED.
- The instruction owes one reply or none. An instruction that owes a
  chain, a collect or a CAL train answers BAD_INST.

After the frame has left the wire, the adapter collects every status
frame, the instruction's own reply included. It stops at the burst frame
marked LAST, with the outcome COMPLETE, or at the end of `window_us`, with
the outcome TIMEOUT. No byte received extends the window. The client sizes
`window_us` for the burst that it armed.

A burst can arrive faster than the adapter delivers its FRAMEs. This
happens when the client does not read (sec 3.6), or when the carrier is
slower than the bus. The burst then laps the adapter's receive buffer:

- The frames in the bytes that were overwritten draw no FRAME.
- `laps` in the result counts each whole receive buffer lost (sec 7.3).
- `slot` counts only the frames delivered, so it shows no gap. The
  `stream_seq` of the burst frames shows the hole (protocol sec 4.4).
- When the frame marked LAST is lost, the request ends at the end of the
  window with TIMEOUT.

### 7.3 The exchange result

OSC_EXCHANGE, OSC_STREAM, OSC_RESCUE and TB_EXCHANGE answer with the
exchange result, 13 bytes:

`outcome(1) slot(1) tick(4) frames(2) garble(2) flags(1) laps(2)`

- **`outcome`.** 0 is SENT. No reply is owed, and the wire is done. 1 is
  COMPLETE. Every owed reply arrived, a collect window ended, or a stream's
  LAST frame arrived. 2 is TIMEOUT. A window ended before an owed reply.
- **`slot`.** With TIMEOUT, the slot of the reply that never came. With
  every other outcome, 0.
- **`tick`.** When the exchange finished.
- **`frames`.** The clean frames delivered.
- **`garble`.** The received bytes that formed no clean frame. They are
  noise, CRC failures and replies that collided. A clean frame that is not
  a status counts as garble too.
- **`flags`.** Bit 0 is TRAILING. It is set when garble arrived after the
  last clean frame. An ENUM walk reads it as a collision (protocol
  sec 8.2). Bits 1 to 7 are reserved.
- **`laps`.** The whole receive buffers lost before the adapter read them.
  Garble counted after a lap can come from the lost bytes and not from the
  wire.

`frames`, `garble` and `laps` stop at 65535.

Any garble makes the adapter keep the wire quiet for 64 byte-times before
the next frame (protocol sec 3.4).

### 7.4 OSC_RESCUE

OSC_RESCUE holds the wire low for at least 1 ms. This is the rescue pulse
(protocol sec 8.1). In the same request it then moves the bus to 500000,
the rate of every servo that saw the pulse. The adapter ends the pulse
from its main loop, so the low lasts 1 ms plus up to one pass of that
loop. The change of rate carries the same quiet of 64 byte-times as
SET_BUS (sec 6). The result is an exchange result with the outcome SENT.

### 7.5 OSC_DEADLINE

OSC_DEADLINE sets the response deadline, in microseconds, from which the
adapter sizes its reply windows. Any value of `us` is valid, 0 included.
The result is empty. The deadline matches the RESPONSE_DEADLINE register
of the servos (protocol sec 6). Changing the servos is the client's work.
The deadline is 1000 µs when the adapter starts, and it persists across
sessions (sec 2).

## 8. tinyboot requests (`0x3_`)

| Kind | Request | Body | DONE result |
|---|---|---|---|
| `0x30` | TB_EXCHANGE | `expect(1) window_us(4) cmd(1) addr(3) flags(1) data` | exchange (sec 7.3) |

### 8.1 TB_EXCHANGE

TB_EXCHANGE needs the TINYBOOT feature, and the bus in tinyboot mode
(sec 6). The adapter frames tinyboot and does nothing else with it. It
adds the sync word, sets the status to request (`0x00`), adds the length
and the CRC, and sends the frame with no break. It never reads `cmd`, so a
tinyboot command that the adapter does not know passes through unchanged.
`addr` is 24 bits. Data longer than `max_tb_payload` answers TOO_LONG.

The adapter depends on the frame layout of this document. It does not
depend on the version of the tinyboot protocol. The layout is:

`AA 55 cmd(1) status(1) addr(3) flags(1) len(2) data crc(2)`

The CRC is CRC-16/CCITT (polynomial `0x1021`, initial value `0xFFFF`)
over every byte before it. A tinyboot release that keeps this layout
needs no change to the adapter, whatever it adds. A release that changes
the layout changes this document and the adapter with it. Whether a
device and a firmware image suit each other is the client's question. The
device's own Info reply answers it.

`expect` names the replies that the command draws:

- **0, none.** The DONE comes once the frame has left the wire, with the
  outcome SENT. `window_us` is 0.
- **1, one.** The DONE comes at the first clean reply, with the outcome
  COMPLETE. When `window_us` ends first, the outcome is TIMEOUT.
- **2, collect.** The adapter delivers every clean reply until `window_us`
  ends, and the outcome is then COMPLETE. This is for a Select that many
  devices can answer, each in its own slot.

With `expect` 1 or 2, `window_us` is at least 1 and spans less than 2^31
ticks (sec 3.7). Any other combination of `expect` and `window_us`, an
`expect` of 3 or more included, answers MALFORMED.

The window starts when the frame has left the wire, and no byte received
extends it. The client sizes `window_us`, because it knows how long the
command takes on the device and the adapter does not. An erase, for
example, runs for milliseconds.

### 8.2 tinyboot frames

The `frame` of a tinyboot FRAME is `cmd(1) status(1) addr(3) flags(1)
data`. It is the reply without its sync word, its length and its CRC.

A tinyboot reply has no break ahead of it, so the adapter finds replies
by their sync word. It searches the received bytes for `AA 55`, reads the
header, and limits `len` to `max_tb_payload`. It then reads the data and
checks the CRC. The limit on `len` keeps a false sync word inside garble
from taking the rest of the window. Every byte outside a clean frame is
garble. A clean frame whose status is request is garble too. No device
sends one, and the adapter does not hear its own frames, because its
receiver is off while it transmits. Such a frame comes from another
sender on the wire.

The exchange result is the osc one (sec 7.3). `frames` counts tinyboot
frames.

Note: a device waits for its Select slot in units of its own, which are
not byte-times. The unit of the V006 bootloader is about 96 bit-times.
Replies in slots far enough apart arrive as separate clean frames, and
replies in slots near each other overlap into garble. A Select walk reads
more than one frame, or any garble at all, as a collision.

## 9. Instrument requests (`0x6_`, optional)

The instrument requests make the adapter into test equipment for the
wire (INSTRUMENT feature). They are outside the bus protocols on purpose,
because a test often needs a malformed frame. An adapter without
INSTRUMENT answers UNSUPPORTED to every request of this section. The wire
ops are bus requests. EDGE_DRAIN, CAPTURE_RESET and ADAPTER_PANIC are
immediate.

| Kind | Request | Body | DONE result |
|---|---|---|---|
| `0x60` | WIRE_SEND | `bytes` | `tick(4)` |
| `0x61` | WIRE_BURST | `[len(1) bytes]+` | `tick(4)` |
| `0x62` | WIRE_PULSE | `us(2)` | `tick(4)` |
| `0x63` | WIRE_TRAIN | `gap_us(2) breaks(1) announce` | `tick(4)` |
| `0x64` | WIRE_BAUD | `bps(4)` | empty |
| `0x65` | EDGE_DRAIN | `max(1)` | edges (sec 9.2) |
| `0x66` | CAPTURE_RESET | empty | empty |
| `0x67` | ADAPTER_PANIC | empty | none, the adapter resets |

### 9.1 Wire ops

The `tick` in the result of a wire op is the moment the adapter released
the wire.

- **WIRE_SEND.** One break, then `bytes` as given, with no check of their
  shape. `bytes` has at least one byte.
- **WIRE_BURST.** One or more frames, each `len(1) bytes`, back to back.
  Each frame goes on the wire after its own break. The body is MALFORMED
  when it is empty, when a `len` is 0, or when a frame runs past the end
  of the body.
- **WIRE_PULSE.** The wire held low for at least `us`, any width from 1
  up. The adapter ends the low from its main loop, so the low lasts `us`
  plus up to one pass of that loop. The adapter's own rate does not
  change. No servo switches to the rescue rate on a pulse shorter than
  250 µs, and every servo that sees an unbroken low of 800 µs or more
  switches (protocol sec 8.1).
- **WIRE_TRAIN.** An announce frame, then `breaks` bare breaks every
  `gap_us`. `gap_us` and `breaks` are at least 1, and `announce` has at
  least one byte. The gap need not match the announce, and a train that
  disagrees with its announce is how a test injects a false train. The
  adapter times the breaks as it times a CAL train (sec 7.1, sec 11.5).
- **WIRE_BAUD.** Sets the adapter's UART to any rate from 9600 up, rates
  outside the mode's list included. A test uses it to detune the adapter
  against the servos. A rate below 9600, or one that the adapter cannot
  make, answers BAD_RATE, and the rate in force stays.

A field out of the range given here answers MALFORMED, except the rate of
WIRE_BAUD.

### 9.2 Edge capture

The adapter captures the time of every edge on the wire, with falls and
rises kept separately. It captures from boot, in both bus modes, and the
capture continues across sessions. Edge capture can therefore also time
the bits of a bootloader.

EDGE_DRAIN takes up to `max` edges of each polarity. Its result is:

`flags(1) now(4) fall_n(1) rise_n(1) falls(fall_n x 2) rises(rise_n x 2)`

- **`flags`.** Bit 0 is OVERFLOW. It is set when an edge buffer lapped
  since the last CAPTURE_RESET, and it stays set until the next
  CAPTURE_RESET. Bits 1 to 7 are reserved.
- **`now`.** The drain's own 32-bit tick. A client unwraps the edge ticks
  against it.
- **`fall_n`, `rise_n`.** The number of edges of each polarity in the
  result. The adapter can return fewer than `max`. Edges that a drain does
  not return wait for the next drain.
- **`falls`, `rises`.** The edges of each polarity in capture order. Each
  is the low 16 bits of the tick at the edge.

A client pairs the edges by these rules:

- Edges on the wire alternate between falls and rises.
- The adapter reads the rises of a drain before its falls. An edge pair
  that arrives between the two reads therefore gives its fall to this
  drain and its rise to the next. A drain can end with surplus falls whose
  rises come in the next drain. A drain never holds a rise whose fall
  comes later.
- A client resets the capture only while the wire idles high. The first
  edge after a reset is then a fall.

A client drains at least every few milliseconds of wire activity, or the
edge buffers lap.

CAPTURE_RESET drops the edges that no drain has taken and clears
OVERFLOW. Its result is empty.

### 9.3 ADAPTER_PANIC

ADAPTER_PANIC makes the adapter's firmware panic, as it would on a fault
of its own. A client can then test the crash fields without a debug probe.
The panic resets the adapter, which leaves the carrier and comes back
without an answer to the request (sec 10, property 6). The session ends
with the reset. The client opens a new session and reads the crash fields
of the panic in INFO (sec 5.1).

# Part II. The carrier contract

## 10. The carrier contract

The records of Part I need these properties from the carrier and nothing
else. Each binding states how its carrier provides them.

1. **Two ordered byte streams**, one from the client to the adapter and
   one from the adapter to the client. Each stream delivers every byte
   once, in order and unchanged, or the session ends. No byte is lost,
   repeated or changed without the session ending.
2. **No meaning in chunk boundaries.** A record may span transfers, and a
   transfer may carry several records. Each end splits its stream by
   `len` only.
3. **Prompt delivery.** Bytes handed to the carrier reach the other end
   without waiting for later bytes to fill a transfer.
4. **Backpressure without loss.** While one end takes no bytes, the writes
   of the other end wait. Nothing is dropped. The adapter takes a request
   only while it has room for the answer, so a client that stops reading
   also stops the adapter from reading (sec 3.6).
5. **A session open outside the streams.** The client starts the open.
   The adapter sees it after every byte of the old session. The adapter
   then drops every response not yet delivered and any request received
   only in part, and the client drops every byte that it received before
   the open. The first byte that the adapter reads after the open is the
   first byte that the client wrote after it. Stream bytes cannot hold up
   an open, so an open ends a framing breach (sec 3.5).
6. **The end of the adapter is visible.** When the adapter resets or
   leaves (ADAPTER_IAP, ADAPTER_PANIC, a loss of power), the client's
   carrier reports an end. It does not go silent.
7. **One client at a time.** The carrier refuses a second client, or the
   open of the second client replaces the first session.

# Part III. Carrier bindings

## 11. USB bulk binding

### 11.1 Identity

- The adapter is USB device `1209:0001`, the test PID of pid.codes. Other
  devices use the same PID.
- The protocol runs on interface 0, with class `0xFF` (vendor), subclass
  `0x4F` and protocol `0x00`. The interface string is
  "OSC adapter protocol".
- A client finds the adapter by the vendor ID, the product ID and the
  class, subclass and protocol of the interface. A WebUSB filter can match
  these values. It cannot match a string.
- The adapter's BOS descriptor carries MS OS 2.0 descriptors, so Windows
  binds WinUSB with no driver install.

### 11.2 Endpoints and packets

Interface 0 has one bulk pair. EP1 OUT (`0x01`) carries requests, and
EP1 IN (`0x81`) carries responses. The adapter runs at high speed when
the host supports it, with packets of 512 bytes, and at full speed
otherwise, with packets of 64 bytes. A record may span packets, and a
packet may carry several records (sec 10, property 2).

The adapter sends records in bursts of whatever it has queued. Every burst
ends in a short packet. When the last packet of a burst is full, a
zero-length packet follows it. Without it, a burst of exactly one
packet's worth of records waits in the host's read until the next
response arrives, and a client sees a reply that never came (sec 10,
property 3).

A burst can also end in a short packet where the adapter's queue wraps,
with more records in the next transfer. A client therefore splits the
stream that it reads by record length only, and never by packet or by
transfer.

USB bulk transfers carry a CRC, and the host controller retries a packet
that fails it. The bytes of each stream therefore arrive once, in order
and unchanged. A transfer that fails ends the session (sec 10,
property 1).

### 11.3 Opening a session

A vendor OUT control request on EP0 opens a session (sec 2):

| Field | Value |
|---|---|
| bmRequestType | `0x41` (vendor, interface, host to device) |
| bRequest | `0x01` (OPEN_SESSION) |
| wValue | 0 |
| wIndex | 0 |
| wLength | 0, no data |

The client sends it after it claims the interface and before any bulk
transfer of the session. Bytes that the client read from EP1 IN before the
open belong to the old session. The request travels on EP0, outside the
bulk streams, so nothing in the streams can hold it up (sec 10,
property 5). The adapter stalls the request while it is not configured,
and for a wIndex other than 0.

A bus reset and SET_CONFIGURATION also open a session. A client does not
rely on them. WebUSB sends no SET_CONFIGURATION when the configuration is
already active, so a page that opens the adapter again would get the
records of the page before it.

### 11.4 Backpressure

The adapter answers NAK on EP1 OUT while it has no room for the next
request and its answer. It answers NAK on EP1 IN while it has nothing to
send. A client that stops reading EP1 IN therefore stops its own writes to
EP1 OUT (sec 3.6, sec 10, property 4). A client keeps a bulk IN transfer
pending while it writes.

### 11.5 Packets and CAL train timing

The adapter serves all the requests of one OUT packet with its train
timing held off. It sends the first break of a CAL train `gap_us` after
the CAL frame has left the wire, or after it has served the rest of the
OUT packet that carried the request when that ends later. Requests in the
same packet as the CAL request therefore move the whole train and keep its
spacing as announced. A packet that arrives while the train runs delays
each break that falls due while the adapter serves the packet. The breaks
after it keep their times. A WIRE_TRAIN is timed in the same way.

### 11.6 The end of a session

When the adapter resets or leaves, for ADAPTER_IAP, ADAPTER_PANIC or a
loss of power, it leaves the USB bus. The host sees the device go, and the
client's transfers fail (sec 10, property 6). After ADAPTER_IAP, the device
that comes back is the adapter's loader. After ADAPTER_PANIC, the adapter
comes back, and the client opens a new session.

The host's USB stack lets one program claim interface 0 at a time, and it
refuses a second claim (sec 10, property 7).

## 12. Other carriers (informative)

This section is informative. Version 1 defines no binding beyond USB. A
binding for another carrier states how that carrier meets each property of
sec 10. Nothing in Part I changes for any of them.

**A reliable stream**, such as TCP, RFCOMM or a BLE L2CAP channel, gives
properties 1, 2 and 4 by itself. Its binding defines how a client finds
the adapter. It makes a new connection the open (property 5), and that
connection closes the old one (property 7). Each write is flushed, for
example with TCP_NODELAY (property 3). A closed connection is the end of
the adapter (property 6).

**An unreliable byte link**, such as a raw UART, needs a layer under the
records. That layer delimits frames, for example with COBS and a `0x00`
delimiter. It checks each frame with a CRC-16 and finds the next frame
again at the next delimiter. It opens a session in band, with a frame
type that the records never produce. It holds a writer back with RTS/CTS
or with credits, for property 4. After every reset the adapter sends a
boot frame, for property 6. Property 1 then holds by its clause "or the
session ends". A frame that fails its check ends the session, unless the
binding sends the frame again.

# Appendices

## Appendix A. Byte examples

Each example is one whole record of version 1, as it travels on its
stream. Every multi-byte field is little-endian. The tests of the Rust
crate osc-adapter-protocol read these blocks and check them in both
directions. The named value builds to the bytes, and the bytes parse to
the value.

**get_info**: GET_INFO on `seq` 1, with an empty body.

```hex name=get_info
03 00 00 01 00
```

**info**: the DONE that answers it. INFO is version 1, with the features
RAILS, ADAPTER_IAP and TINYBOOT, 18 ticks per microsecond, `max_request`
512, `max_response` 300 and `max_tb_payload` 252. The bus is in osc mode
at 1000000, and the deadline is 1000 µs. The diag fields are `reset`
power-on, `phase` 5, `crash_seq` 3, `cause` 5, `pc` `0x2A1C`, `addr`
`0x20004000`, `crystal_fail` 1, `resets` 4 and `uptime_ms` 3733000.

```hex name=info
36 00 81 01 00 00
01 0E 00 12 00 00 00 00 02 2C 01 FC 00 00 40 42 0F 00 E8 03
02 05 03 00 00 00 05 00 00 00 1C 2A 00 00 00 40 00 20 01 00 00 00 04 00 00 00 08 F6 38 00
```

**ping**: OSC_EXCHANGE on `seq` 7, with id 1, instruction `0x10` and no
payload.

```hex name=ping
05 00 20 07 00 01 10
```

**ping_frame**: the FRAME that it draws. It has slot 0, id 1, instruction
`0x80` and payload `34 12 02 01`.

```hex name=ping_frame
0A 00 80 07 00 00 01 80 34 12 02 01
```

**ping_done**: the DONE that ends it. The outcome is COMPLETE, with slot
0, tick `0x1000`, 1 frame, no garble, no flags and no laps.

```hex name=ping_done
11 00 81 07 00 20 01 00 00 10 00 00 01 00 00 00 00 00 00
```

**osc_stream**: OSC_STREAM on `seq` 8, with a window of 20000 µs, id 1,
instruction `0x30` and payload `40 00 01`.

```hex name=osc_stream
0C 00 23 08 00 20 4E 00 00 01 30 40 00 01
```

**set_bus**: SET_BUS on `seq` 9, to tinyboot mode at 115200.

```hex name=set_bus
08 00 10 09 00 01 00 C2 01 00
```

**set_bus_done**: the DONE that answers it, with the bus state after the
switch.

```hex name=set_bus_done
09 00 81 09 00 10 01 00 C2 01 00
```

**tb_exchange**: TB_EXCHANGE on `seq` 10. It expects one reply within
50000 µs, with command `0x02`, address `0x000800`, flags 0 and data
`DE AD`.

```hex name=tb_exchange
0F 00 30 0A 00 01 50 C3 00 00 02 00 08 00 00 DE AD
```

**tb_frame**: the tinyboot FRAME that it draws. It has slot 0, command
`0x02`, status `0x01`, address `0x000800`, flags 0 and no data.

```hex name=tb_frame
0A 00 80 0A 00 00 02 01 00 08 00 00
```

**error_busy**: ERROR BUSY for an OSC_EXCHANGE on `seq` 11. The client
sent it while another bus request was outstanding.

```hex name=error_busy
05 00 82 0B 00 20 04
```

**framing**: the framing breach, ERROR FRAMING on `seq` `0xFFFF` with kind
`0xFF`.

```hex name=framing
05 00 82 FF FF FF 0A
```

**edge_drain**: EDGE_DRAIN on `seq` 12, for at most 64 edges of each
polarity.

```hex name=edge_drain
04 00 65 0C 00 40
```

**edge_drain_done**: the DONE that answers it. It has no overflow, `now`
`0x00012345`, the falls `0x1000` and `0x1200` and the rise `0x1100`. The
rise of the second fall comes in a later drain.

```hex name=edge_drain_done
11 00 81 0C 00 65 00 45 23 01 00 02 01 00 10 00 12 00 11
```

## Appendix B. Tables

This appendix gives every value of version 1 in one place. The tests of
the Rust crate osc-adapter-protocol read these tables and check every row
against the constants of the crate.

### B.1 Request kinds

| Kind | Name | Class | Feature | Modes |
|---|---|---|---|---|
| `0x00` | `GET_INFO` | immediate | - | osc, tinyboot |
| `0x01` | `RAILS` | immediate | `RAILS` | osc, tinyboot |
| `0x02` | `ADAPTER_IAP` | bus | `ADAPTER_IAP` | osc, tinyboot |
| `0x10` | `SET_BUS` | bus | - | osc, tinyboot |
| `0x20` | `OSC_EXCHANGE` | bus | - | osc |
| `0x21` | `OSC_RESCUE` | bus | - | osc |
| `0x22` | `OSC_DEADLINE` | bus | - | osc |
| `0x23` | `OSC_STREAM` | bus | - | osc |
| `0x30` | `TB_EXCHANGE` | bus | `TINYBOOT` | tinyboot |
| `0x60` | `WIRE_SEND` | bus | `INSTRUMENT` | osc |
| `0x61` | `WIRE_BURST` | bus | `INSTRUMENT` | osc |
| `0x62` | `WIRE_PULSE` | bus | `INSTRUMENT` | osc |
| `0x63` | `WIRE_TRAIN` | bus | `INSTRUMENT` | osc |
| `0x64` | `WIRE_BAUD` | bus | `INSTRUMENT` | osc |
| `0x65` | `EDGE_DRAIN` | immediate | `INSTRUMENT` | osc, tinyboot |
| `0x66` | `CAPTURE_RESET` | immediate | `INSTRUMENT` | osc, tinyboot |
| `0x67` | `ADAPTER_PANIC` | immediate | `INSTRUMENT` | osc, tinyboot |

### B.2 Response kinds

| Kind | Name |
|---|---|
| `0x80` | `FRAME` |
| `0x81` | `DONE` |
| `0x82` | `ERROR` |

### B.3 Error codes

| Code | Name |
|---|---|
| `0x00` | `MALFORMED` |
| `0x01` | `UNKNOWN_KIND` |
| `0x02` | `UNSUPPORTED` |
| `0x03` | `WRONG_MODE` |
| `0x04` | `BUSY` |
| `0x05` | `BAD_RATE` |
| `0x06` | `BAD_ID` |
| `0x07` | `BAD_INST` |
| `0x08` | `BAD_PAYLOAD` |
| `0x09` | `TOO_LONG` |
| `0x0A` | `FRAMING` |

### B.4 Feature bits

INFO `features`.

| Bit | Name |
|---|---|
| 0 | `INSTRUMENT` |
| 1 | `RAILS` |
| 2 | `ADAPTER_IAP` |
| 3 | `TINYBOOT` |

### B.5 Flag bits

| Field | Bit | Name |
|---|---|---|
| exchange result `flags` | 0 | `TRAILING` |
| EDGE_DRAIN result `flags` | 0 | `OVERFLOW` |
| RAILS `state` and `mask` | 0 | `3V3` |
| RAILS `state` and `mask` | 1 | `5V` |

### B.6 Reset bits

INFO `reset`.

| Bit | Name |
|---|---|
| 0 | `PIN` |
| 1 | `POWER_ON` |
| 2 | `SOFTWARE` |
| 3 | `WATCHDOG` |
| 4 | `WINDOW_WATCHDOG` |
| 5 | `LOW_POWER` |

### B.7 Outcomes

Exchange result `outcome`.

| Value | Name |
|---|---|
| 0 | `SENT` |
| 1 | `COMPLETE` |
| 2 | `TIMEOUT` |

### B.8 Bus modes

| Value | Name |
|---|---|
| 0 | osc |
| 1 | tinyboot |

### B.9 TB_EXCHANGE expect

| Value | Name |
|---|---|
| 0 | none |
| 1 | one |
| 2 | collect |

### B.10 osc rates

| Bits per second |
|---|
| 500000 |
| 1000000 |
| 2000000 |
| 3000000 |

### B.11 tinyboot rates

An adapter leaves out any rate it cannot make within 2%.

| Bits per second |
|---|
| 9600 |
| 19200 |
| 38400 |
| 57600 |
| 115200 |
| 230400 |
| 460800 |
| 500000 |
| 921600 |
| 1000000 |
| 1500000 |
| 2000000 |
| 2500000 |
| 3000000 |

### B.12 Other values

| Name | Value |
|---|---|
| protocol version | 1 |
| record header | 5 bytes |
| breach `seq` | `0xFFFF` |
| breach kind | `0xFF` |
| INFO length | 50 bytes |
| diag length | 30 bytes |
| exchange result length | 13 bytes |
| OSC_RESCUE rate | 500000 |
| tinyboot request status | `0x00` |
| panic `cause` | `0xFFFFFFFF` |
| no `phase` | 0 |
| USB vendor ID | `0x1209` |
| USB product ID | `0x0001` |
| USB interface | 0 |
| USB interface class | `0xFF` |
| USB interface subclass | `0x4F` |
| USB interface protocol | `0x00` |
| USB interface string | OSC adapter protocol |
| USB bulk OUT endpoint | `0x01` |
| USB bulk IN endpoint | `0x81` |
| USB OPEN_SESSION bRequest | `0x01` |
