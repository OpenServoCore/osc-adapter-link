#![doc = include_str!("../README.md")]
#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod bus;
pub mod code;
pub mod envelope;
pub mod error;
pub mod kind;
pub mod request;
pub mod response;
pub mod result;
pub mod usb;

mod parts;

pub use error::{DecodeError, EncodeError, FramingError};
pub use parts::{Parts, Tail};
