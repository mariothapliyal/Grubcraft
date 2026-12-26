//! Platform glue for Grubcraft: the clipboard, memory accounting, per-OS process stats, the log file and crash reports, atomic file writes, updating the game in place.

pub mod awake;
mod big_blocks;
pub mod clipboard;
pub mod diag;
pub mod fsutil;
pub mod localtime;
pub mod memory;
pub mod tagged_alloc;
pub mod thread;
pub mod update;
