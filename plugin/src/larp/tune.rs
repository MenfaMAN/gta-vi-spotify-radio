use super::Signature;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use super::block;
use super::memory::{game, read};
use super::radio::station_of;
use crate::vicehook;

type Body = extern "system" fn(*const [u64; 2]) -> u64;
type Emitter = extern "system" fn(u64, *mut [u64; 2]) -> u8;
type Priority = extern "system" fn(*mut u32, u32, u8) -> *mut u32;
type Request = extern "system" fn(*mut [u64; 8], u64, u32, u32) -> *mut [u64; 8];
type Change = extern "system" fn(*const [u64; 2], *const [u64; 8]);
type CarAudio = extern "system" fn(u64) -> u64;
type CarRequest = extern "system" fn(*mut [u64; 8], u64, u32, u32, u8, u8) -> *mut [u64; 8];
type CarChange = extern "system" fn(u64, *const [u64; 8], u8);

#[repr(C, align(16))]
struct Aligned<T>(T);

const PLAYER: u64 = 0x6471_F11F_F69D_8A77;
const VEHICLE_OF: u64 = 0xE5D1_5782_9F6B_52FE;
const RADIO_ON: u64 = 0x31B0_1D2D_A84E_FE7B;
/// `AUDIO::_GET_ENTITY_RADIO_STATION(entity) -> u32`: the hash of the station a car's radio is playing, 0
/// without one.
const RADIO_OF: u64 = 0x3834_62BD_52AD_0E50;
/// The radio the player carries, which headphones are for: AUDIO::_GET_LOCAL_PLAYER_RADIO_IS_ON() -> bool, and
/// AUDIO::_GET_PLAYER_RADIO_STATION_HASH() -> hash, which is of that radio while it is on (read in their
/// handlers at 0x04C083B0 and 0x04C07EE0).
const CARRIED_ON: u64 = 0x5B3F_2FC4_B516_FABC;
const CARRIED_STATION: u64 = 0x0329_D4DB_2FC4_C2D5;
const YES: u64 = 1;
const NO: u64 = 0;

const BODY: u64 = 0x0035_0170;
const EMITTER: u64 = 0x0197_7810;
const PRIORITY: u64 = 0x0197_70A0;
const REQUEST: u64 = 0x0017_7370;
const CHANGE: u64 = 0x0246_FB50;
const CAR_AUDIO: u64 = 0x0183_B4C0;
const CAR_REQUEST: u64 = 0x0243_2760;
const CAR_CHANGE: u64 = 0x0173_BD90;
const BY_SCRIPT: u32 = 8;

pub const KNOWN: [Signature; 8] = [
    (BODY, [0x56, 0x48, 0x83, 0xec, 0x20, 0xe8, 0x56, 0x71]),
    (EMITTER, [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57]),
    (PRIORITY, [0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xce]),
    (REQUEST, [0x48, 0x89, 0xc8, 0x48, 0x89, 0x11, 0xc7, 0x41]),
    (CHANGE, [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57]),
    (CAR_AUDIO, [0x48, 0x85, 0xc9, 0x74, 0x3f, 0x0f, 0xb6, 0x41]),
    (CAR_REQUEST, [0x48, 0x89, 0xc8, 0x8a, 0x4c, 0x24, 0x30, 0x44]),
    (CAR_CHANGE, [0x48, 0x83, 0xec, 0x38, 0x4c, 0x8b, 0x4a, 0x10]),
];

/// The station the radio of the car the player sits in is playing, in whichever seat: None on foot and
/// with that radio off. Script thread only.
pub fn in_car() -> Option<u32> {
    let ped = vicehook::native(PLAYER, &[]);
    if ped == [0; 2] {
        return None;
    }
    let vehicle = vicehook::native(VEHICLE_OF, &[ped[0], ped[1], NO]);
    if vehicle == [0; 2] {
        return None;
    }
    Some(vicehook::native(RADIO_OF, &[vehicle[0], vehicle[1]])[0] as u32).filter(|station| *station != 0)
}

/// Whether the radio the player carries, heard through headphones, is on. Script thread only.
pub fn carried_on() -> bool {
    vicehook::native(CARRIED_ON, &[])[0] & 0xFF != 0
}

/// Whose radio the player listens to, as the game's natives want to be asked about it, and its station: the
/// vehicle they sit in, in whichever seat, else they themselves with the radio they carry. Script thread only.
pub fn listened_to() -> Option<([u64; 2], u32)> {
    if let Some(station) = in_car() {
        let ped = vicehook::native(PLAYER, &[]);
        return Some((vicehook::native(VEHICLE_OF, &[ped[0], ped[1], NO]), station));
    }
    let station = carried()?;
    Some((vicehook::native(PLAYER, &[]), station))
}

/// The station we last tuned the carried radio to: what it is on while the game does not say.
static CARRIED_TO: AtomicU32 = AtomicU32::new(0);
/// What was last written to the log of the carried radio.
static SAID: AtomicU64 = AtomicU64::new(0);
/// Where a radio keeps the station it plays.
const RADIO_STATION: u64 = 0x1C0;

/// The station of the radio the player carries: None while it is off. Script thread only.
pub fn carried() -> Option<u32> {
    if !carried_on() {
        CARRIED_TO.store(0, Ordering::Relaxed);
        SAID.store(0, Ordering::Relaxed);
        return None;
    }
    let named = vicehook::native(CARRIED_STATION, &[])[0] as u32;
    let (block, held) = if named == 0 { held() } else { (0, 0) };
    let tuned = CARRIED_TO.load(Ordering::Relaxed);
    let station = [named, held, if block == 0 { tuned } else { 0 }].into_iter().find(|station| *station != 0);
    let state = block ^ u64::from(named) << 32 ^ u64::from(held) ^ u64::from(tuned).rotate_left(16) | 1;
    if SAID.swap(state, Ordering::Relaxed) != state {
        vicehook::log(&format!("radio: the carried one is on: the game names {named:08x}, it holds {block:x} ({held:08x}), last tuned by us to {tuned:08x}"));
    }
    station
}

/// The station the carried radio itself holds, and its hash when it is one of the radio's list.
fn held() -> (u64, u32) {
    let ped = vicehook::native(PLAYER, &[]);
    if ped == [0; 2] {
        return (0, 0);
    }
    let (body, audio): (Body, CarAudio) = (game(BODY), game(CAR_AUDIO));
    let radio = match body(&ped) {
        0 => 0,
        body => audio(body),
    };
    let block = if radio == 0 { 0 } else { read::<u64>(radio + RADIO_STATION).unwrap_or(0) };
    let hash = if block == 0 { None } else { block::all().into_iter().find(|known| *known == block).and_then(block::hash_of) };
    (block, hash.unwrap_or(0))
}

/// What the game has as the body of the vehicle the player sits in, in whichever seat (0: nothing); None on foot.
pub(super) fn vehicle_body() -> Option<u64> {
    let ped = vicehook::native(PLAYER, &[]);
    let vehicle = if ped == [0; 2] { ped } else { vicehook::native(VEHICLE_OF, &[ped[0], ped[1], NO]) };
    let body: Body = game(BODY);
    (vehicle != [0; 2]).then(|| body(&vehicle))
}

/// The radio of the vehicle the player sits in on, and on the station. False on foot, and without a radio.
pub fn tune_vehicle(hash: u32) -> bool {
    let ped = vicehook::native(PLAYER, &[]);
    if ped == [0; 2] {
        return false;
    }
    let vehicle = vicehook::native(VEHICLE_OF, &[ped[0], ped[1], NO]);
    // A bicycle has a sound of its own and would take the station too, and play nothing.
    vehicle != [0; 2] && super::ride() != super::Ride::Silent && tune(vehicle, hash)
}

/// The radio the player carries on, and on the station: for a player with headphones on. The game finds it
/// from the player themselves, as it finds a car's from the car.
pub fn tune_headphones(hash: u32) -> bool {
    let ped = vicehook::native(PLAYER, &[]);
    let tuned = ped != [0; 2] && tune(ped, hash);
    if tuned {
        CARRIED_TO.store(hash, Ordering::Relaxed);
    }
    vicehook::log(&format!("radio: the headphones' radio tuned in: {tuned}"));
    tuned
}

/// What the player listens with now on the station: the vehicle's radio, or the carried one when it is on.
pub fn tune_in(hash: u32) -> bool {
    tune_vehicle(hash) || (carried_on() && tune_headphones(hash))
}

/// The radio of `vehicle` (or, given the player, the one they carry) on, and on the station.
fn tune(vehicle: [u64; 2], hash: u32) -> bool {
    let Some(station) = station_of(hash) else {
        return false;
    };
    vicehook::native(RADIO_ON, &[vehicle[0], vehicle[1], YES]);
    let body: Body = game(BODY);
    let find: Emitter = game(EMITTER);
    let priority: Priority = game(PRIORITY);
    let request: Request = game(REQUEST);
    let change: Change = game(CHANGE);
    let mut emitter = Aligned([0u64; 2]);
    let mut level = 0u32;
    let mut asked = Aligned([0u64; 8]);
    let body = body(&vehicle);
    if body == 0 {
        vicehook::log("no body found for the car or the player");
        return false;
    }
    priority(&mut level, BY_SCRIPT, 1);
    if find(body, &mut emitter.0) != 0 {
        request(&mut asked.0, station, level, BY_SCRIPT);
        change(&emitter.0, &asked.0);
        return true;
    }
    let car_audio: CarAudio = game(CAR_AUDIO);
    let car_request: CarRequest = game(CAR_REQUEST);
    let car_change: CarChange = game(CAR_CHANGE);
    let audio = car_audio(body);
    if audio == 0 {
        vicehook::log(&format!("no radio found: body {body:x}"));
        return false;
    }
    car_request(&mut asked.0, station, level, BY_SCRIPT, 0, 1);
    car_change(audio, &asked.0, 0);
    true
}
