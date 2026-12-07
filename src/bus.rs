//! The rates each bus mode defines, and the fixed values of the bus requests.

/// The rates osc mode defines (adapter-protocol sec 6).
pub const OSC_RATES: &[u32] = &[500_000, 1_000_000, 2_000_000, 3_000_000];

/// The rates tinyboot mode may name (adapter-protocol sec 6). An adapter
/// leaves out any rate it cannot make within 2%.
pub const TB_RATES: &[u32] = &[
    9600, 19200, 38400, 57600, 115_200, 230_400, 460_800, 500_000, 921_600, 1_000_000, 1_500_000,
    2_000_000, 2_500_000, 3_000_000,
];

/// The rate OSC_RESCUE leaves the bus at (adapter-protocol sec 7).
pub const RESCUE_BPS: u32 = 500_000;

/// The tinyboot `status` of a request frame, which the adapter sets on every
/// frame it sends (adapter-protocol sec 8).
pub const TB_STATUS_REQUEST: u8 = 0x00;
