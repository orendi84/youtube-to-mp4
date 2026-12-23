//! Message-only logging to stderr: INFO by default, DEBUG with `-v`.

use std::fmt::Arguments;
use std::sync::atomic::{AtomicBool, Ordering};

static VERBOSE: AtomicBool = AtomicBool::new(false);

pub fn set_verbose(verbose: bool) {
    VERBOSE.store(verbose, Ordering::Relaxed);
}

#[doc(hidden)]
pub fn emit(debug: bool, message: Arguments) {
    if !debug || VERBOSE.load(Ordering::Relaxed) {
        eprintln!("{message}");
    }
}

#[macro_export]
macro_rules! debug {
    ($($t:tt)*) => { $crate::logging::emit(true, format_args!($($t)*)) };
}

#[macro_export]
macro_rules! info {
    ($($t:tt)*) => { $crate::logging::emit(false, format_args!($($t)*)) };
}

#[macro_export]
macro_rules! warn {
    ($($t:tt)*) => { $crate::logging::emit(false, format_args!($($t)*)) };
}

#[macro_export]
macro_rules! error {
    ($($t:tt)*) => { $crate::logging::emit(false, format_args!($($t)*)) };
}
