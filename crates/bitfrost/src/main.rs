//! `bitfrost` – live matrix-style visualisation of data flow.
//!
//! On Windows this is a GUI application (no console window behind the
//! visualisation); `bitfrost-console` is the same program as a console
//! application.

#![cfg_attr(windows, windows_subsystem = "windows")]

/// Built as the console application (`bitfrost-console`).
const CONSOLE_BIN: bool = false;

include!("entry.rs");
