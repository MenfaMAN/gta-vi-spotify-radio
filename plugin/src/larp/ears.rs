//! The headphones and earbuds the player owns: whether a pair is there, whether it is worn, and putting it on.
//! They are clothes to the game: things in the wardrobe of whoever is played, each marked as worn or not. (The
//! game's native that tells whether something of a category is worn says no to earbuds that are; seen on
//! 1.0.2.1.) Everything here is for the game's script thread.

use std::time::{Duration, Instant};

use crate::vicehook::{self, native};

const PLAYER: u64 = 0x6471_F11F_F69D_8A77;
/// PLAYER::_GET_PLAYER_CHARACTER_HASH(0) -> hash.
const CHARACTER: u64 = 0x6BB6_83FC_651C_CE47;
const LUCIA: u32 = 0xD058_819F;
/// INVENTORY::_INVENTORY_GET_INVENTORY_ID_FROM_PED(ped), (inventory, parent, item, slot, *out) -> bool,
/// INVENTORY_GET_INVENTORY_ITEM(inventory, id, *out, false) -> bool, _INVENTORY_GET_INVENTORY_ITEM_CHILD(inventory, id,
/// number, *out) -> bool, _INVENTORY_EQUIP_ITEM_WITH_GUID(inventory, id, on, 0).
const INVENTORY: u64 = 0x5C09_919C_EC2D_CB5D;
const FIND: u64 = 0xE7A3_7576_7792_02C1;
const ITEM: u64 = 0x3B54_6F76_68FF_1710;
const CHILD: u64 = 0xD4C7_C4BB_3265_B7A0;
const EQUIP: u64 = 0x7AD8_9F2F_8CBC_EE1D;
/// ITEMDATABASE::ITEMDATABASE_FILLOUT_ITEM_INFO(item, *out) -> bool.
const INFO: u64 = 0x4023_EC4D_016F_5443;
/// MISC::_REQUEST_OUTFIT_COLLECTION() -> collection, _COPY_PED_OUTFIT_TO_COLLECTION(ped, collection) -> bool,
/// _INSERT_OUTFIT_COLLECTION_ITEM(collection, variant and item) -> bool, _GET_APPEARANCE_OF_OUTFIT_COLLECTION(collection)
/// -> request, _HAS_OUTFIT_REQUEST_LOADED(request) -> bool, _RELEASE_OUTFIT_COLLECTION(collection);
/// INVENTORY::_APPLY_INVENTORY_ITEM_TO_PED(ped, request, false) -> bool; VISE::_LOAD_OUTFIT_COLLECTION(collection) -> bool.
const OUTFIT: u64 = 0xF3C8_7E2F_9F2F_F6B1;
const COPY_WORN: u64 = 0xB50C_7619_AE6B_8700;
const INSERT: u64 = 0x7022_29C7_0178_11F7;
const APPEARANCE: u64 = 0xAFA0_9F8B_EEEE_7FB7;
const LOADED: u64 = 0xFCB8_DFE9_6657_55DB;
const RELEASE: u64 = 0x8D7F_C247_5110_7432;
const APPLY: u64 = 0x33E8_0177_B03D_A5B6;
const LOAD: u64 = 0x5649_5345_4F43_4C31;

/// The wardrobe among the things of an inventory, the one character it belongs to, and the body in it.
const WARDROBE: u32 = 0x350B_CC77;
const WARDROBE_SLOT: u32 = 0x3DAB_BFA7;
const PERSON: u32 = 0x4F31_C2D3;
const HIS_BODY: u32 = 0x28B9_713F;
const HER_BODY: u32 = 0xF318_83A7;
/// The look of a thing as it is sold, where its colour is the thing's own.
const VARIANT: u64 = 0x44E2_1C90;
/// Clef Earbuds and Clef Headphones, in six colours, his and hers (Kerosene's wardrobe catalogue, MIT).
const HEADPHONES: [u32; 24] = [
    0x2B6B_A4B2, 0x4389_A18C, 0x70E4_AFA7, 0xE2A4_5FC7, 0x3EC3_CB62, 0x946E_C35D, 0x1C91_06FD, 0x8F10_38A0, 0x5D49_550B, 0xF9FD_C1D7, 0x4FC7_6D69, 0x672D_68D3, 0xDE6D_E310, 0xFD51_52D1, 0x397E_1933,
    0xC645_E4BB, 0xAC1F_7E74, 0xB458_40E0, 0x58A3_096F, 0x6CE9_8009, 0xD0B5_479F, 0xEB35_2E99, 0x6AD3_ADD0, 0x9BDF_DDF5,
];
const MOST_THINGS: u32 = 8192;
/// The look of them is loaded within this, or it is given up.
const GIVEN_UP: Duration = Duration::from_secs(5);
/// Put on: the game marks them as worn a moment later.
const SETTLES: Duration = Duration::from_millis(400);

/// One thing of an inventory as the game writes it out.
#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct Thing([u32; 32]);

impl Thing {
    const NONE: Thing = Thing([0; 32]);

    fn item(&self) -> u32 {
        self.0[4]
    }

    /// The thing it lies in, None at the top.
    fn parent(&self) -> Option<Thing> {
        let mut parent = Thing::NONE;
        parent.0[..4].copy_from_slice(&self.0[5..9]);
        (parent.0[..4] != [0; 4]).then_some(parent)
    }

    fn worn(&self) -> bool {
        self.0[10] & 0xFF != 0
    }

    fn count(&self) -> u32 {
        self.0[14].min(MOST_THINGS)
    }

    /// Where it stands: its first sixteen bytes are its id.
    fn at(&self) -> u64 {
        std::ptr::from_ref(self) as u64
    }
}

fn yes(answer: [u64; 2]) -> bool {
    answer[0] & 0xFF != 0
}

fn whole(inventory: u64, thing: &Thing) -> Option<Thing> {
    let mut out = Thing::NONE;
    yes(native(ITEM, &[inventory, thing.at(), (&raw mut out) as u64, 0])).then_some(out)
}

fn inside(inventory: u64, thing: &Thing) -> impl Iterator<Item = Thing> {
    let thing = *thing;
    (0..thing.count()).filter_map(move |number| {
        let mut out = Thing::NONE;
        yes(native(CHILD, &[inventory, thing.at(), u64::from(number), (&raw mut out) as u64])).then_some(out)
    })
}

fn player() -> Option<[u64; 2]> {
    Some(native(PLAYER, &[])).filter(|ped| *ped != [0; 2])
}

/// What lies in the wardrobe of whoever is played, and the inventory it is in.
fn wardrobe() -> Option<(u64, Vec<Thing>)> {
    let ped = player()?;
    let inventory = native(INVENTORY, &ped)[0] & 0xFFFF_FFFF;
    if inventory == 0 || inventory == 0xFFFF_FFFF {
        return None;
    }
    let (nothing, mut found) = (Thing::NONE, Thing::NONE);
    if !yes(native(FIND, &[inventory, nothing.at(), u64::from(WARDROBE), u64::from(WARDROBE_SLOT), (&raw mut found) as u64])) {
        return None;
    }
    let first = whole(inventory, &found)?;
    let body = if native(CHARACTER, &[0])[0] as u32 == LUCIA { HER_BODY } else { HIS_BODY };
    let theirs = |wardrobe: &Thing| Some(inside(inventory, wardrobe).collect::<Vec<_>>()).filter(|things| things.iter().any(|thing| thing.item() == body));
    if let Some(things) = theirs(&first) {
        return Some((inventory, things));
    }
    // It was the other one's: both hang under one top, each in a person.
    let mut top = first;
    for _ in 0..8 {
        match top.parent().and_then(|parent| whole(inventory, &parent)) {
            Some(parent) => top = parent,
            None => break,
        }
    }
    let persons: Vec<Thing> = inside(inventory, &top).filter(|thing| thing.item() == PERSON).collect();
    persons.iter().flat_map(|person| inside(inventory, person).filter(|thing| thing.item() == WARDROBE).collect::<Vec<_>>()).find_map(|wardrobe| theirs(&wardrobe)).map(|things| (inventory, things))
}

/// Of the pairs in a wardrobe the one worn, else the first.
fn pick(things: &[Thing]) -> Option<Thing> {
    let pairs = || things.iter().filter(|thing| HEADPHONES.contains(&thing.item()));
    pairs().find(|pair| pair.worn()).or_else(|| pairs().next()).copied()
}

/// How the player stands with headphones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ears {
    /// None are owned.
    Without,
    /// Owned, and not on.
    Off,
    On,
}

pub fn look() -> Ears {
    known().unwrap_or(Ears::Without)
}

/// The same; None when the wardrobe cannot be read, which says nothing of what is owned.
pub fn known() -> Option<Ears> {
    wardrobe().map(|(_, things)| match pick(&things) {
        None => Ears::Without,
        Some(pair) if pair.worn() => Ears::On,
        Some(_) => Ears::Off,
    })
}

/// A pair on its way to the player's ears.
pub struct PuttingOn {
    collection: u64,
    since: Instant,
    applied: Option<Instant>,
}

/// Puts on the pair they own: marked as worn in the wardrobe, and asked for on the person as they are dressed
/// now. None when that cannot be asked.
pub fn put_on() -> Option<PuttingOn> {
    let (inventory, things) = wardrobe()?;
    let (ped, pair) = (player()?, pick(&things)?);
    native(EQUIP, &[inventory, pair.at(), 1, 0]);
    let mut info = Thing::NONE;
    let kit = if yes(native(INFO, &[u64::from(pair.item()), (&raw mut info) as u64])) && info.0[6] != 0 { info.0[6] } else { pair.item() };
    let collection = native(OUTFIT, &[])[0] & 0xFFFF_FFFF;
    if collection & 0xFFFF == 0xFFFF {
        return None;
    }
    let asked = yes(native(COPY_WORN, &[ped[0], ped[1], collection])) && yes(native(INSERT, &[collection, VARIANT << 32 | u64::from(kit)])) && yes(native(LOAD, &[collection]));
    vicehook::log(&format!("headphones: {:08x} is owned and not worn: putting it on, asked for: {asked}", pair.item()));
    if !asked {
        native(RELEASE, &[collection]);
        return None;
    }
    Some(PuttingOn { collection, since: Instant::now(), applied: None })
}

impl PuttingOn {
    /// Asked in every frame: None while it goes on, then whether they are worn. Not to be asked again after.
    pub fn done(&mut self) -> Option<bool> {
        if let Some(applied) = self.applied {
            let on = look() == Ears::On;
            return (on || applied.elapsed() >= SETTLES).then(|| {
                vicehook::log(&format!("headphones: put on after {} ms, worn: {on}", self.since.elapsed().as_millis()));
                on
            });
        }
        let request = native(APPEARANCE, &[self.collection]);
        if request != [0; 2]
            && yes(native(LOADED, &request))
            && let Some(ped) = player()
        {
            native(APPLY, &[ped[0], ped[1], request[0], request[1], 0]);
            native(RELEASE, &[self.collection]);
            self.applied = Some(Instant::now());
            return None;
        }
        (self.since.elapsed() >= GIVEN_UP).then(|| {
            native(RELEASE, &[self.collection]);
            vicehook::log("headphones: their look was not loaded in time: given up");
            false
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thing(item: u32, worn: bool) -> Thing {
        let mut thing = Thing::NONE;
        (thing.0[4], thing.0[10]) = (item, u32::from(worn));
        thing
    }

    #[test]
    fn the_pair_worn_is_taken_before_another_and_other_clothes_are_none() {
        assert!(pick(&[thing(HER_BODY, true), thing(0x1234, true)]).is_none());
        let things = [thing(HER_BODY, true), thing(HEADPHONES[9], false), thing(HEADPHONES[13], true)];
        assert_eq!(pick(&things).map(|pair| (pair.item(), pair.worn())), Some((HEADPHONES[13], true)));
        assert_eq!(pick(&things[..2]).map(|pair| (pair.item(), pair.worn())), Some((HEADPHONES[9], false)));
    }

    #[test]
    fn a_thing_is_read_where_the_game_writes_it() {
        // Its id at 0, the item at 0x10, the parent's id at 0x14, worn at 0x28, how many lie in it at 0x38.
        let mut thing = Thing::NONE;
        for (at, value) in [(0x10 / 4, 7), (0x14 / 4, 21), (0x20 / 4, 24), (0x28 / 4, 0x0100), (0x38 / 4, 9000)] {
            thing.0[at] = value;
        }
        assert_eq!((thing.item(), thing.worn(), thing.count(), thing.parent().map(|parent| parent.0[..4].to_vec())), (7, false, MOST_THINGS, Some(vec![21, 0, 0, 24])));
        assert!(Thing::NONE.parent().is_none() && size_of::<Thing>() == 128 && align_of::<Thing>() == 16);
    }
}
