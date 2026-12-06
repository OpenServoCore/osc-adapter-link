//! The bus request vocabulary. It names the commands an adapter runs on
//! the servo bus and the outcomes that end them (link sec 5 to 7).
//!
//! A client sends a [`Command`] as its request record and reads the
//! [`Outcome`] from the exchange result that answers it
//! ([`ExchangeResult`](crate::record::ExchangeResult)). The types are the
//! bus controller's own, so a command reaches the engine unchanged.

pub use osc_bus_controller::command::{Command, Outcome, TbExpect};
