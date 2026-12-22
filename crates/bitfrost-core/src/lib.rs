//! Bitfrost core: event types, classes, palette, counters and helpers shared by
//! the probe and the viewer.

pub mod app;
pub mod asn;
pub mod classifier;
pub mod counters;
pub mod devnames;
pub mod entropy;
pub mod event;
pub mod flow;
pub mod identity;
pub mod l2;
pub mod markup;
pub mod netmodel;
pub mod orgs;
pub mod oui;
pub mod parse;
pub mod pktgen;
pub mod promo;
pub mod rng;
pub mod rtt;
pub mod sampling;
pub mod snap;
pub mod strings;
pub mod visual;
pub mod watch;
pub mod watchgen;

pub use classifier::Classifier;
pub use counters::{CounterSnapshot, Counters};
pub use event::{
    Collect, DnsAnswer, DnsSample, Event, FlowRecord, NameKind, Output, PAYLOAD_EVERY,
    PAYLOAD_SAMPLE_MAX, PayloadSample, StrKind, StringEvent, class, flags, kind, l7,
};
pub use rng::Rng;
pub use rtt::{DemoRegion, RttStats};
pub use strings::StringGate;
pub use visual::{Palette, Rgb, VisualClass, classify};

/// Description of one event source shown in the HUD.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceInfo {
    pub id: u8,
    pub name: String,
    pub kind: SourceKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Net,
    Disk,
    Wifi,
    Demo,
}
