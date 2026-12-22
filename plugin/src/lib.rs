//! Spotify on GTA VI's car radio, with the listener's library in the radio menu.
//!
//! The game side (`larp`, `vicehook`, `logo`, `folder`) is ViceRadio's, AGPL-3.0-only, by EmberReD
//! (https://git.gtahub.st/EmberReD/viceradio), with a subtitle call, sprites and the game's radio actions
//! added. The station on top is new: `soloist` runs Spotify's own player beside the game and takes its
//! sound, `library` and `webapi` read the listener's library, `browse`, `screen` and `paint` are the panel
//! under the radio menu, and `car` is what the game sees of it all.

pub mod audio;
pub mod browse;
pub mod clipboard;
pub mod connect;
pub mod covers;
pub mod cues;
pub mod demo;
pub mod library;
pub mod lyrics;
pub mod menu;
pub mod paint;
pub mod prefs;
pub mod screen;
pub mod setup;
pub mod soloist;
pub mod subtitles;
pub mod webapi;

mod car;
mod chord;
mod config;
#[allow(dead_code)]
mod folder;
mod keys;
#[allow(dead_code)]
mod larp;
#[allow(dead_code)]
mod logo;
mod plugin;
#[allow(dead_code)]
mod vicehook;

