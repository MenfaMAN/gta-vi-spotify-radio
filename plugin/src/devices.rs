//! Where Spotify plays: the account's devices as the Web API lists them, shown as a page of tiles in the
//! library's place (opened from the Devices chip), the one that plays marked. Taking a tile moves what
//! is playing there; taking the car's own brings it back. Asked of Spotify by `remote`.

use serde_json::Value;

use crate::cues;
use crate::paint::{Canvas, Color, Face, Fonts, WHITE};
use crate::remote::{Needs, View};
use crate::screen::{LEFT, RIGHT};

/// The tiles in a row, and how many the page shows.
pub const COLUMNS: usize = 5;
pub const TILES: usize = 10;
const TILE: [i32; 2] = [220, 240];
const TILE_GAP: [i32; 2] = [14, 10];
const TILES_TOP: i32 = 140;
/// The box of a tile its picture is drawn in.
const BOX: [i32; 2] = [200, 140];
const PAD: i32 = 10;
const GREY: Color = [179, 179, 179, 255];
const BOX_GROUND: Color = [255, 255, 255, 18];
const DRAWN: Color = [214, 214, 214, 255];
const DIM: Color = [110, 110, 110, 255];
/// What is cut out of a picture: a screen's glass, a speaker's cone.
const CUT: Color = [24, 24, 24, 255];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Device {
    /// Spotify's name for it in commands. Never logged or shown.
    pub id: String,
    pub name: String,
    /// "Computer", "Smartphone", "Speaker" and the like, as Spotify says.
    pub kind: String,
    /// What is playing plays here.
    pub active: bool,
    /// Spotify lets no app move playback here.
    pub restricted: bool,
    /// The station's own player: the car.
    pub ours: bool,
}

/// The devices from the answer of `GET /me/player/devices`: the car's own first, the rest by name, so
/// that a tile stays where it is when playback moves.
pub fn of_answer(answer: &Value, ours: &str) -> Vec<Device> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    let mut devices: Vec<Device> = answer["devices"]
        .as_array()
        .map(|devices| {
            devices
                .iter()
                .filter(|device| device["id"].is_string() && device["name"].is_string())
                .map(|device| Device { id: text(&device["id"]), name: text(&device["name"]), kind: text(&device["type"]), active: device["is_active"].as_bool() == Some(true), restricted: device["is_restricted"].as_bool() == Some(true), ours: !ours.is_empty() && device["name"].as_str() == Some(ours) })
                .collect()
        })
        .unwrap_or_default();
    devices.sort_by_key(|device| (!device.ours, device.name.to_lowercase()));
    devices
}

/// What a device is drawn as.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Car,
    Computer,
    Phone,
    Speaker,
    Screen,
    Other,
}

pub fn shape_of(device: &Device) -> Shape {
    let kind = device.kind.to_lowercase();
    let is = |words: &[&str]| words.iter().any(|word| kind.contains(word));
    if device.ours || is(&["automobile", "car"]) {
        Shape::Car
    } else if is(&["computer"]) {
        Shape::Computer
    } else if is(&["phone", "tablet"]) {
        Shape::Phone
    } else if is(&["speaker", "avr", "audio", "stb"]) {
        Shape::Speaker
    } else if is(&["tv", "cast", "console"]) {
        Shape::Screen
    } else {
        Shape::Other
    }
}

/// The line under a device's name.
pub fn under(device: &Device) -> String {
    let what = match shape_of(device) {
        Shape::Car => "The car's radio",
        Shape::Computer => "Computer",
        Shape::Phone => "Phone",
        Shape::Speaker => "Speaker",
        Shape::Screen => "Screen",
        Shape::Other => "Device",
    };
    if device.active {
        format!("Playing here  \u{2022}  {what}")
    } else if device.restricted {
        format!("{what}  \u{2022}  cannot be moved to")
    } else {
        what.to_string()
    }
}

/// Where the tile numbered `slot` is in the panel.
pub fn tile_rect(slot: usize) -> [f32; 4] {
    let (column, row) = ((slot % COLUMNS) as i32, (slot / COLUMNS) as i32);
    [(LEFT + column * (TILE[0] + TILE_GAP[0])) as f32, (TILES_TOP + row * (TILE[1] + TILE_GAP[1])) as f32, TILE[0] as f32, TILE[1] as f32]
}

/// The page: its head, then a tile per device with its picture, its name and whether it plays.
pub fn paint(canvas: &mut Canvas, fonts: &Fonts, view: &View, accent: Color) {
    let (left, middle) = (LEFT as f32, (LEFT + RIGHT) as f32 / 2.0);
    canvas.text(fonts, Face::Bold, 14.0, left, 46.0, GREY, "SPOTIFY CONNECT");
    canvas.text(fonts, Face::Bold, 38.0, left, 90.0, WHITE, "Devices");
    canvas.text(fonts, Face::Regular, 18.0, left, 122.0, GREY, "Where Spotify plays. Pick one to move what is playing there; pick the car to bring it back.");
    let nothing = match view.needs {
        Needs::Login => Some("Your devices show here once the library is connected in Settings"),
        Needs::Again => Some("Log in once more in Settings to see and switch your devices"),
        Needs::Window => Some(crate::ytmusic::IN_ITS_WINDOW),
        Needs::Nothing if !view.devices_known => Some("Loading..."),
        Needs::Nothing if view.devices.is_empty() => Some("Spotify lists no device right now: open Spotify on one"),
        Needs::Nothing => None,
    };
    if let Some(words) = nothing {
        canvas.text_mid(fonts, Face::Regular, 24.0, middle, 360.0, GREY, words);
        return;
    }
    for (slot, device) in view.devices.iter().take(TILES).enumerate() {
        let [x, y, ..] = tile_rect(slot).map(|value| value as i32);
        let frame = [x + PAD, y + PAD, BOX[0], BOX[1]];
        canvas.round(frame, 10.0, BOX_GROUND);
        if device.active {
            canvas.ring(frame, 10.0, 3.0, accent);
        }
        let colour = if device.active { accent } else if device.restricted { DIM } else { DRAWN };
        draw(canvas, shape_of(device), (x + PAD + BOX[0] / 2) as f32, (y + PAD + BOX[1] / 2) as f32, colour);
        let (text_left, room) = ((x + PAD) as f32, BOX[0] as f32);
        canvas.text_in(fonts, Face::Bold, 18.0, text_left, (y + PAD + BOX[1] + 30) as f32, room, WHITE, &cues::clean(&device.name));
        canvas.text_in(fonts, Face::Regular, 15.0, text_left, (y + PAD + BOX[1] + 54) as f32, room, if device.active { accent } else { GREY }, &under(device));
    }
}

/// A device's picture, about 120 by 90 around its middle.
fn draw(canvas: &mut Canvas, shape: Shape, cx: f32, cy: f32, colour: Color) {
    let (x, y) = (cx as i32, cy as i32);
    match shape {
        // A steering wheel.
        Shape::Car => {
            canvas.circle(cx, cy, 44.0, colour);
            canvas.circle(cx, cy, 34.0, CUT);
            canvas.fill([x - 36, y - 4, 72, 8], colour);
            canvas.fill([x - 4, y, 8, 36], colour);
            canvas.circle(cx, cy, 12.0, colour);
        }
        // A laptop: its screen and its base.
        Shape::Computer => {
            canvas.round([x - 48, y - 40, 96, 64], 6.0, colour);
            canvas.round([x - 41, y - 33, 82, 50], 3.0, CUT);
            canvas.round([x - 62, y + 28, 124, 9], 4.0, colour);
        }
        Shape::Phone => {
            canvas.round([x - 25, y - 46, 50, 92], 9.0, colour);
            canvas.round([x - 19, y - 38, 38, 66], 3.0, CUT);
            canvas.circle(cx, cy + 37.0, 3.5, CUT);
        }
        // A box with its two cones.
        Shape::Speaker => {
            canvas.round([x - 31, y - 46, 62, 92], 9.0, colour);
            canvas.circle(cx, cy + 15.0, 19.0, CUT);
            canvas.circle(cx, cy + 15.0, 9.0, colour);
            canvas.circle(cx, cy - 25.0, 8.0, CUT);
        }
        // A television on its foot.
        Shape::Screen => {
            canvas.round([x - 58, y - 42, 116, 70], 6.0, colour);
            canvas.round([x - 52, y - 36, 104, 58], 3.0, CUT);
            canvas.fill([x - 4, y + 28, 8, 9], colour);
            canvas.round([x - 28, y + 36, 56, 7], 3.0, colour);
        }
        // Rings of sound.
        Shape::Other => {
            canvas.circle(cx, cy, 40.0, colour);
            canvas.circle(cx, cy, 31.0, CUT);
            canvas.circle(cx, cy, 22.0, colour);
            canvas.circle(cx, cy, 13.0, CUT);
            canvas.circle(cx, cy, 5.0, colour);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::HINTS_TOP;
    use serde_json::json;

    #[test]
    fn the_devices_are_read_the_cars_own_first_and_the_playing_one_marked() {
        let answer = json!({"devices": [
            {"id": "a", "name": "Kitchen", "type": "Speaker", "is_active": true, "is_restricted": false},
            {"id": "b", "name": "GTA VI car radio", "type": "Speaker", "is_active": false},
            {"id": "c", "name": "a phone", "type": "Smartphone", "is_active": false, "is_restricted": true},
            {"id": null, "name": "No id"},
        ]});
        let devices = of_answer(&answer, "GTA VI car radio");
        let names: Vec<(&str, bool, bool)> = devices.iter().map(|device| (device.name.as_str(), device.active, device.ours)).collect();
        assert_eq!(names, [("GTA VI car radio", false, true), ("a phone", false, false), ("Kitchen", true, false)]);
        assert_eq!((shape_of(&devices[0]), shape_of(&devices[1]), shape_of(&devices[2])), (Shape::Car, Shape::Phone, Shape::Speaker));
        assert_eq!((under(&devices[0]), under(&devices[1]), under(&devices[2])), ("The car's radio".to_string(), "Phone  \u{2022}  cannot be moved to".to_string(), "Playing here  \u{2022}  Speaker".to_string()));
        let kind = |kind: &str| shape_of(&Device { kind: kind.into(), ..Device::default() });
        assert_eq!((kind("Computer"), kind("TV"), kind("CastVideo"), kind("AVR"), kind("Tablet"), kind("Automobile"), kind("Unknown")), (Shape::Computer, Shape::Screen, Shape::Screen, Shape::Speaker, Shape::Phone, Shape::Car, Shape::Other));
        // With no name for the car's own, none is taken for it; an answer that says nothing lists none.
        assert!(of_answer(&answer, "").iter().all(|device| !device.ours) && of_answer(&Value::Null, "x").is_empty());
    }

    #[test]
    fn the_tiles_fit_the_page() {
        let (first, last) = (tile_rect(0), tile_rect(TILES - 1));
        assert_eq!((first[0], first[1], tile_rect(COLUMNS)[0]), (LEFT as f32, TILES_TOP as f32, LEFT as f32));
        assert!(last[0] + last[2] <= RIGHT as f32 && last[1] + last[3] <= HINTS_TOP as f32);
        assert!(PAD + BOX[1] + 54 + 8 <= TILE[1] && PAD * 2 + BOX[0] == TILE[0]);
    }
}
