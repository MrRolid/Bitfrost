//! eBPF programs for block / VFS tracing (SPEC 2.6). Placeholder: the real
//! `no_std` programs built with aya-build arrive in milestone M4.
#![no_std]

/// Version of the (future) eBPF ABI shared with the probe.
pub const ABI_VERSION: u32 = 0;
