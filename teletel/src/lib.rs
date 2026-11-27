#[macro_use]
extern crate teletel_derive;

#[macro_use]
mod macros;

mod error;
mod wrapper;

pub mod terminal;

/// Byte values of the Télétel standard, as documented in the specifications.
pub use teletel_protocol::codes;
/// Decoder of the stream sent to a terminal, which also models its state.
pub use teletel_protocol::parser;

pub use error::Error;

pub use macros::*;
pub use wrapper::*;
