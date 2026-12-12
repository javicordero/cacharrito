//! Rune user interface for Mandao.
//!
//! `app` owns state and the Rune hooks, `terminal` draws the grid, `appearance` maps config
//! and theme tokens, `screen` renders the emulator's damage into a shared row buffer, `keys`
//! translates input and resolves chords, `reload` bridges configuration hot reload, `scenes`
//! defines reproducible captures and `wake` bridges PTY wakes to Rune.

pub mod app;
pub mod appearance;
pub mod keys;
pub mod reload;
pub mod scenes;
pub mod screen;
pub mod terminal;
pub mod wake;
