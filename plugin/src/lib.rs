//! Spotify on GTA VI's car radio, with the listener's library in the radio menu.
//!
//! The game side (`larp`, `vicehook`, `logo`, `folder`) is ViceRadio's, AGPL-3.0-only, by EmberReD
//! (https://git.gtahub.st/EmberReD/viceradio), with a subtitle call, sprites and the game's radio actions
//! added. The station on top is new: `soloist` runs Spotify's own player beside the game and takes its
//! sound, `library` and `webapi` read the listener's library, `browse`, `screen` and `paint` are the panel
//! under the radio menu, and `car` is what the game sees of it all. Until the listener has set that player
//! up, `desktop` takes the sound of the Spotify app on the PC instead; `tap` is how either sound is taken
//! and `sound` chooses between the two. `ytmusic` is the other service: its page in a browser window of
//! its own, taken as the app is, when the listener chose it on the Settings page. `phone` puts a tile on the game's phone that opens the same library
//! and what is playing as an app, whose page `glass` paints and lays over the phone's glass.

pub mod audio;
pub mod browse;
pub mod clipboard;
pub mod connect;
pub mod covers;
pub mod cues;
pub mod demo;
pub mod desktop;
pub mod even;
pub mod glass;
pub mod inside;
pub mod library;
pub mod lyrics;
pub mod menu;
pub mod paint;
pub mod prefs;
pub mod screen;
pub mod search;
pub mod setup;
pub mod soloist;
pub mod sound;
pub mod subtitles;
pub mod tap;
pub mod webapi;
pub mod ytmusic;
// What the panel shows of the player itself: shuffle and repeat, the queue, the devices.
pub mod devices;
pub mod modes;
pub mod queue;
pub mod remote;
// The panel walked in four directions with the D-pad, and kept open for that.
pub mod grid;
pub mod stay;
pub mod app;
// A song of the game's own stations into the listener's Liked Songs; what was queued from elsewhere, told.
pub mod catch;
pub mod queued;
pub mod same_song;
// The page of the settings that says what works, and what the listener hears the station through.
pub mod check;
mod checker;
mod listen;

mod car;
mod chord;
mod config;
#[allow(dead_code)]
mod folder;
mod guard;
pub mod hold;
pub mod kept;
mod keys;
#[allow(dead_code)]
mod larp;
#[allow(dead_code)]
mod logo;
mod phone;
mod plugin;
#[allow(dead_code)]
mod vicehook;
pub mod viseplugin;
// How much memory the plugin holds, and letting go of what is not on the screen.
pub mod mem;
mod rest;

