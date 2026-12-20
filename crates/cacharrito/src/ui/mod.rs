//! Rune user interface for Cacharrito.
//!
//! `app` owns state and the Rune hooks, `terminal` draws the grid, `appearance` maps config
//! and theme tokens, `screen` renders the emulator's damage into the visible row buffer, `keys`
//! translates input and resolves chords, `scenes`
//! defines reproducible captures, `menu` draws the right-click menu and `wake` bridges PTY wakes
//! to Rune.

pub mod app;
pub mod appearance;
pub mod keys;
pub mod menu;
pub mod scenes;
pub mod screen;
pub mod settings;
pub mod tabs;
pub mod terminal;
pub mod wake;
