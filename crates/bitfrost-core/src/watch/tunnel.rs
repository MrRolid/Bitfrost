//! Data smuggled in plain DNS (the DnsTunnel detector).
//!
//! A tunnel moves data in the names it asks for and in the records it gets
//! back, so it needs many different names under one domain. Every signal
//! of that also occurs in normal traffic; the detector therefore asks for
//! at least [`SIGNALS_NEEDED`] of four, per client and registered domain,
//! within a sliding window of [`WINDOW_NS`]:
//!
//! 1. many unique names (`dns_tunnel_names`);
//! 2. most of them carry a long label that looks encoded (at least
//!    [`LONG_LABEL`] characters, high entropy, digits or binary);
//! 3. a high share of TXT, NULL or CNAME questions;
//! 4. many bytes carried: the characters in front of the domain in the
//!    questions, and the data of TXT / NULL / CNAME records (also MX, SRV
//!    and private types) in the answers (`dns_tunnel_bytes`).
//!
//! Not counted at all: reverse lookups (`in-addr.arpa`, `ip6.arpa`), DNS
//! service discovery (names with a `_tcp` / `_udp` label, RFC 6763), and
//! the domains in `dns_tunnel_ignore` – services that by design send data
//! in DNS questions, like the lookups of virus scanners. mDNS and LLMNR
//! are other ports and never get here.
//!
//! Limits: only plain DNS on port 53 (DoH and DoT are encrypted); a slow
//! tunnel below the thresholds stays unseen.
//!
//! Fixed memory: [`SLOTS`] pairs of client and domain, set-associative,
//! the one quiet the longest makes room.

use super::Name;

const S: u64 = 1_000_000_000;
pub const BUCKET_NS: u64 = 20 * S;
pub const BUCKETS: usize = 6;
/// The sliding window (two minutes).
pub const WINDOW_NS: u64 = BUCKET_NS * BUCKETS as u64;
pub const SIGNALS_NEEDED: u32 = 3;
/// Unique names in the window.
pub const NAMES: u32 = 40;
/// Bytes carried in the window.
pub const BYTES: u64 = 16_384;
/// A label this long can be encoded data.
pub const LONG_LABEL: usize = 24;
/// Shannon entropy of such a label, bits per character.
const ENTROPY_BITS: f32 = 3.2;
/// Shares are judged from this many names / questions on.
const SHARE_MIN: u32 = 20;
const LONG_SHARE_PCT: u32 = 50;
const DATA_SHARE_PCT: u32 = 30;

/// Default `dns_tunnel_ignore`: services whose clients put data into DNS
/// questions by design. Kept short on purpose; whoever controls one of
/// these domains could hide a tunnel in it.
pub const IGNORE: [&str; 7] = [
    // Virus scanners: file and web reputation.
    "sophosxl.net",
    "avqs.mcafee.com",
    "avts.mcafee.com",
    "e5.sk",
    "hash.cymru.com",
    // Mail reputation by hash (addresses, files).
    "dq.spamhaus.net",
    "ebl.msbl.org",
];

const SETS: usize = 64;
const WAYS: usize = 8;
pub const SLOTS: usize = SETS * WAYS;
const SEEN: usize = 256;
const PROBE: usize = 16;
const MAX_LABELS: usize = 128;

const TXT: u16 = 16;
const NULL: u16 = 10;
const CNAME: u16 = 5;

/// Record types whose data a tunnel can fill freely. Addresses, zone and
/// security records do not count.
fn carrier(t: u16) -> bool {
    matches!(t, TXT | NULL | CNAME | 15 | 33) || t >= 65_280
}

/// Second-level labels under which countries register names (`co.uk`).
/// Not the public suffix list: only the common ones.
const SECOND_LEVEL: [&[u8]; 14] = [
    b"co", b"com", b"net", b"org", b"gov", b"edu", b"ac", b"or", b"ne", b"go", b"gob", b"mil",
    b"sch", b"ltd",
];

/// A question's name, taken apart without allocation.
pub(super) struct Question {
    /// Registered domain, lower case.
    pub domain: Name,
    domain_hash: u32,
    name_hash: u32,
    /// Characters in front of the registered domain.
    pub carried: u32,
    /// Has a label that looks like encoded data.
    pub encoded: bool,
    pub qtype: u16,
    /// Offset after the question.
    end: usize,
}

fn hash(mut h: u32, b: &[u8]) -> u32 {
    for c in b {
        h = (h ^ c.to_ascii_lowercase() as u32).wrapping_mul(0x0100_0193);
    }
    h
}

fn encoded_label(l: &[u8]) -> bool {
    // A space: a name for people (a printer), not an encoding.
    if l.len() < LONG_LABEL || l.contains(&b' ') {
        return false;
    }
    let mut count = [0u8; 256];
    let mut data = 0;
    for c in l {
        let c = c.to_ascii_lowercase();
        count[c as usize] += 1;
        data += u32::from(c.is_ascii_digit() || !c.is_ascii());
    }
    if data < 2 {
        return false;
    }
    let n = l.len() as f32;
    let h: f32 = count
        .iter()
        .filter(|&&c| c > 0)
        .map(|&c| {
            let p = c as f32 / n;
            -p * p.log2()
        })
        .sum();
    h >= ENTROPY_BITS
}

/// The question of a DNS message; None for names the detector does not
/// look at.
pub(super) fn question(d: &[u8], ignore: &[String]) -> Option<Question> {
    if d.len() < 12 || u16::from_be_bytes([d[4], d[5]]) != 1 || d[2] & 0x78 != 0 {
        return None;
    }
    let mut at = [0u16; MAX_LABELS];
    let mut n = 0;
    let mut o = 12;
    loop {
        let l = *d.get(o)? as usize;
        if l == 0 {
            break;
        }
        if l > 63 || n == MAX_LABELS || o + 1 + l > d.len() {
            return None;
        }
        at[n] = o as u16;
        n += 1;
        o += 1 + l;
    }
    let end = o + 5;
    let qtype = u16::from_be_bytes([*d.get(o + 1)?, *d.get(o + 2)?]);
    let label = |i: usize| -> &[u8] {
        let o = at[i] as usize;
        &d[o + 1..o + 1 + d[o] as usize]
    };
    if n < 3 || label(n - 1).eq_ignore_ascii_case(b"arpa") {
        return None;
    }
    let is_service = |l: &[u8]| l.eq_ignore_ascii_case(b"_tcp") || l.eq_ignore_ascii_case(b"_udp");
    if (0..n).any(|i| is_service(label(i))) {
        return None;
    }
    // The name on the wire, from label `i` on, against "a.b.c".
    let under = |suffix: &str| {
        let k = suffix.split('.').count();
        k <= n
            && suffix
                .split('.')
                .enumerate()
                .all(|(j, s)| label(n - k + j).eq_ignore_ascii_case(s.as_bytes()))
    };
    if ignore.iter().any(|s| under(s)) {
        return None;
    }
    let country = label(n - 1).len() == 2
        && SECOND_LEVEL
            .iter()
            .any(|s| label(n - 2).eq_ignore_ascii_case(s));
    let own = if country { 3 } else { 2 };
    if n <= own {
        return None;
    }
    let mut domain = Name::EMPTY;
    let mut domain_hash = 0x811c_9dc5;
    for i in n - own..n {
        if i > n - own {
            domain.push(b'.');
        }
        for &c in label(i) {
            domain.push(c.to_ascii_lowercase());
        }
        domain_hash = hash(hash(domain_hash, label(i)), b".");
    }
    let mut name_hash = 0x811c_9dc5;
    let mut encoded = false;
    let mut carried = 0;
    for i in 0..n - own {
        let l = label(i);
        name_hash = hash(hash(name_hash, l), b".");
        encoded |= encoded_label(l);
        carried += l.len() as u32;
    }
    Some(Question {
        domain,
        domain_hash,
        name_hash,
        carried,
        encoded,
        qtype,
        end,
    })
}

/// Bytes of data in the answer records of a response.
fn answer_bytes(d: &[u8], mut o: usize) -> u32 {
    let n = u16::from_be_bytes([d[6], d[7]]).min(64);
    let mut sum = 0;
    for _ in 0..n {
        // Owner name.
        loop {
            match d.get(o) {
                Some(0) => {
                    o += 1;
                    break;
                }
                Some(l) if l & 0xc0 == 0xc0 => {
                    o += 2;
                    break;
                }
                Some(l) => o += 1 + *l as usize,
                None => return sum,
            }
        }
        let Some(h) = d.get(o..o + 10) else {
            return sum;
        };
        let len = u16::from_be_bytes([h[8], h[9]]);
        if carrier(u16::from_be_bytes([h[0], h[1]])) {
            sum += len as u32;
        }
        o += 10 + len as usize;
    }
    sum
}

#[derive(Clone, Copy, Default)]
struct Bucket {
    /// Number of the bucket (time / [`BUCKET_NS`]).
    no: u64,
    first_ns: u64,
    questions: u32,
    data_questions: u32,
    names: u32,
    encoded: u32,
    bytes: u64,
}

#[derive(Clone)]
struct Slot {
    used: bool,
    client: [u8; 16],
    v6: bool,
    domain: u32,
    server: [u8; 16],
    last_ns: u64,
    buckets: [Bucket; BUCKETS],
    /// Names seen in the window: hash and bucket number (low bits, + 1).
    seen: [(u32, u32); SEEN],
    alarm_until: u64,
    /// Found to be a forwarding resolver; not looked at again before.
    forwards_until: u64,
}

const EMPTY: Slot = Slot {
    used: false,
    client: [0; 16],
    v6: false,
    domain: 0,
    server: [0; 16],
    last_ns: 0,
    buckets: [Bucket {
        no: 0,
        first_ns: 0,
        questions: 0,
        data_questions: 0,
        names: 0,
        encoded: 0,
        bytes: 0,
    }; BUCKETS],
    seen: [(0, 0); SEEN],
    alarm_until: 0,
    forwards_until: 0,
};

/// What was measured for one client and domain in the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Measured {
    pub names: u32,
    pub bytes: u64,
    /// Share of names that look encoded, percent.
    pub encoded_pct: u32,
    /// Share of TXT / NULL / CNAME questions, percent.
    pub data_pct: u32,
    /// From the first question counted to now, seconds.
    pub seconds: u64,
    pub signals: u32,
}

pub(super) struct Tunnels {
    slots: Box<[Slot]>,
}

impl Default for Tunnels {
    fn default() -> Self {
        Tunnels {
            slots: vec![EMPTY; SLOTS].into_boxed_slice(),
        }
    }
}

impl Slot {
    fn bucket(&mut self, ts: u64) -> &mut Bucket {
        let no = ts / BUCKET_NS;
        let b = &mut self.buckets[no as usize % BUCKETS];
        if b.no != no || b.first_ns == 0 {
            *b = Bucket {
                no,
                first_ns: ts.max(1),
                ..Bucket::default()
            };
        }
        b
    }

    /// First time this name is asked in the window?
    fn new_name(&mut self, h: u32, ts: u64) -> bool {
        let no = (ts / BUCKET_NS) as u32 + 1;
        let mut victim = 0;
        let mut oldest = u32::MAX;
        for k in 0..PROBE {
            let i = (h as usize + k) % SEEN;
            let (sh, sb) = self.seen[i];
            let live = sb != 0 && no.wrapping_sub(sb) < BUCKETS as u32;
            if live && sh == h {
                self.seen[i].1 = no;
                return false;
            }
            let age = if live { sb } else { 0 };
            if age < oldest {
                oldest = age;
                victim = i;
            }
        }
        self.seen[victim] = (h, no);
        true
    }

    fn measure(&self, ts: u64, names_min: u32, bytes_min: u64) -> Measured {
        let no = ts / BUCKET_NS;
        let mut t = Bucket::default();
        let mut first = ts;
        for b in self
            .buckets
            .iter()
            .filter(|b| b.first_ns != 0 && no.saturating_sub(b.no) < BUCKETS as u64)
        {
            t.questions += b.questions;
            t.data_questions += b.data_questions;
            t.names += b.names;
            t.encoded += b.encoded;
            t.bytes += b.bytes;
            first = first.min(b.first_ns);
        }
        let pct = |a: u32, b: u32| (a * 100).checked_div(b).unwrap_or(0);
        let encoded_pct = pct(t.encoded, t.names);
        let data_pct = pct(t.data_questions, t.questions);
        let signals = [
            t.names >= names_min,
            t.names >= SHARE_MIN && encoded_pct >= LONG_SHARE_PCT,
            t.questions >= SHARE_MIN && data_pct >= DATA_SHARE_PCT,
            t.bytes >= bytes_min,
        ];
        Measured {
            names: t.names,
            bytes: t.bytes,
            encoded_pct,
            data_pct,
            seconds: ts.saturating_sub(first).div_ceil(S).max(1),
            signals: signals.iter().map(|&s| u32::from(s)).sum(),
        }
    }
}

impl Tunnels {
    fn set_of(client: &[u8; 16], domain: u32) -> usize {
        let h = hash(domain ^ 0x5bd1_e995, client);
        ((h ^ (h >> 15)) as usize % SETS) * WAYS
    }

    fn find(&self, client: &[u8; 16], v6: bool, domain: u32) -> Option<usize> {
        let o = Self::set_of(client, domain);
        (o..o + WAYS).find(|&i| {
            let s = &self.slots[i];
            s.used && s.domain == domain && s.v6 == v6 && &s.client == client
        })
    }

    /// A client's question. Returns its slot.
    pub fn asked(
        &mut self,
        client: &[u8; 16],
        server: &[u8; 16],
        v6: bool,
        q: &Question,
        ts: u64,
    ) -> usize {
        let i = self.find(client, v6, q.domain_hash).unwrap_or_else(|| {
            let o = Self::set_of(client, q.domain_hash);
            let i = (o..o + WAYS)
                .min_by_key(|&i| {
                    let s = &self.slots[i];
                    if s.used { s.last_ns.max(1) } else { 0 }
                })
                .unwrap_or(o);
            let s = &mut self.slots[i];
            *s = EMPTY;
            s.used = true;
            s.client = *client;
            s.v6 = v6;
            s.domain = q.domain_hash;
            i
        });
        let s = &mut self.slots[i];
        s.last_ns = ts;
        s.server = *server;
        let new = s.new_name(q.name_hash, ts);
        let b = s.bucket(ts);
        b.questions += 1;
        b.data_questions += u32::from(matches!(q.qtype, TXT | NULL | CNAME));
        if new {
            b.names += 1;
            b.encoded += u32::from(q.encoded);
            b.bytes += q.carried as u64;
        }
        i
    }

    /// An answer to a client (counted only for a domain it asked about).
    pub fn answered(&mut self, client: &[u8; 16], v6: bool, q: &Question, d: &[u8], ts: u64) {
        if let Some(i) = self.find(client, v6, q.domain_hash) {
            let n = answer_bytes(d, q.end);
            self.slots[i].bucket(ts).bytes += n as u64;
        }
    }

    pub fn measure(&self, i: usize, ts: u64, names: u32, bytes: u64) -> Measured {
        self.slots[i].measure(ts, names, bytes)
    }

    /// A resolver that only passes on what another client asks it: some
    /// other client asks this one about the same domain.
    pub fn forwards(&mut self, i: usize, ts: u64) -> bool {
        let me = &self.slots[i];
        if me.forwards_until > ts {
            return true;
        }
        let yes = self.slots.iter().any(|s| {
            s.used
                && s.domain == me.domain
                && s.v6 == me.v6
                && s.server == me.client
                && s.client != me.client
                && ts.saturating_sub(s.last_ns) < WINDOW_NS
        });
        if yes {
            self.slots[i].forwards_until = ts.saturating_add(5 * S);
        }
        yes
    }

    pub fn alarm(&self, i: usize, ts: u64) -> bool {
        self.slots[i].alarm_until > ts
    }

    pub fn set_alarm(&mut self, i: usize, until: u64) {
        self.slots[i].alarm_until = until;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pktgen;

    /// The registered domain, estimated without the public suffix list.
    #[test]
    fn registered_domains() {
        let of = |name: &str| {
            question(&pktgen::dns_query(1, name, TXT), &[]).map(|q| q.domain.as_str().to_string())
        };
        assert_eq!(of("a.b.Example.COM").as_deref(), Some("example.com"));
        // A country's second level (a made-up country: only the form counts).
        assert_eq!(of("a.example.co.zz").as_deref(), Some("example.co.zz"));
        assert_eq!(of("a.b.example.test").as_deref(), Some("example.test"));
        // The domain itself, services, reverse lookups, ignored domains.
        for name in [
            "example.com",
            "example.co.zz",
            "_ipp._tcp.example.com",
            "1.2.0.192.in-addr.arpa",
        ] {
            assert_eq!(of(name), None, "{name}");
        }
        let ignore = ["av.example.com".to_string()];
        let q = |name: &str| question(&pktgen::dns_query(1, name, TXT), &ignore);
        assert!(q("x.y.AV.example.com").is_none());
        assert!(q("x.y.other.example.com").is_some());
    }
}
