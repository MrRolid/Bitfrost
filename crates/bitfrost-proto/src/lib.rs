//! Probe -> viewer wire format (postcard + lz4, SPEC 5.2). Placeholder until
//! milestone M7; the payload will be `bitfrost_core::Event` batches.

/// Protocol version announced in the handshake.
pub const PROTO_VERSION: u32 = 0;

/// Size of one serialized event in the raw (uncompressed) batch format.
pub const EVENT_SIZE: usize = core::mem::size_of::<bitfrost_core::Event>();
