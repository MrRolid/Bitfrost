//! Bitfrost probe: event sources. Synthetic demo, pcap/pcapng replay, live
//! AF_PACKET capture (Linux) and the generated test captures.

#[cfg(target_os = "linux")]
pub mod afpacket;
pub mod bench;
pub mod feed;
pub mod fixtures;
pub mod home;
pub mod known;
pub mod mirror;
pub mod pcap;
pub mod replay;
pub mod routed;
pub mod synth;
#[cfg(target_os = "linux")]
pub mod sysinfo;

pub use feed::{Feed, FeedSink};
