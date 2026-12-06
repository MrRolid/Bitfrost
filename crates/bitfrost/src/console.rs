//! `bitfrost-console` – the same program as `bitfrost`, built as a console
//! application: on Windows, run it from cmd or PowerShell to see the output
//! of `bitfrost-console diag`, `--help` and errors in the terminal.

/// Built as the console application.
const CONSOLE_BIN: bool = true;

include!("entry.rs");
