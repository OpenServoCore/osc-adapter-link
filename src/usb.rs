//! The USB bulk binding: the adapter's identity, its endpoints and the
//! control request that opens a session (adapter-protocol sec 11).

/// The adapter's USB vendor ID, pid.codes (adapter-protocol sec 11).
pub const VID: u16 = 0x1209;
/// The adapter's USB product ID, the pid.codes test PID (adapter-protocol
/// sec 11). Other devices share it, so a client also matches the interface.
pub const PID: u16 = 0x0001;

/// The interface number of the protocol's interface.
pub const INTERFACE: u8 = 0;
/// The interface class, vendor-specific (adapter-protocol sec 11).
pub const INTERFACE_CLASS: u8 = 0xFF;
/// The interface subclass that marks the OSC adapter protocol
/// (adapter-protocol sec 11).
pub const INTERFACE_SUBCLASS: u8 = 0x4F;
/// The interface protocol (adapter-protocol sec 11).
pub const INTERFACE_PROTOCOL: u8 = 0x00;
/// The interface string (adapter-protocol sec 11).
pub const INTERFACE_STRING: &str = "OSC adapter protocol";

/// The bulk OUT endpoint, EP1 OUT, that carries requests.
pub const EP_OUT: u8 = 0x01;
/// The bulk IN endpoint, EP1 IN, that carries responses.
pub const EP_IN: u8 = 0x81;

/// The bRequest of the vendor OUT control request on EP0 that opens a
/// session: bmRequestType `0x41` (vendor, interface), wValue 0, wIndex 0, no
/// data (adapter-protocol sec 11).
///
/// It travels outside the bulk streams, so no stream byte of the old session
/// can hold it up.
pub const OPEN_SESSION: u8 = 0x01;
