//! Military gear, as in DayZ: what a player wears on eight places of their own (a helmet, a vest, a belt, a back,
//! and clothes: a top, trousers, gloves, boots), beside the armour slots, with attachments (a helmet's night-vision goggles, a plate carrier's pouches and holster,
//! a belt's holster and pouches) and the room they give. Pure: the table of gear, the gear window's slot layout and
//! its rules, tested without the game. `gear_server` keeps it on the player, `gear_menu` draws the window,
//! `gear_render` draws it on the body.

/// The places gear is worn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Wear {
    Head = 0,
    Vest = 1,
    Belt = 2,
    Back = 3,
    /// A shirt or jacket (its pockets are room).
    Top = 4,
    /// Trousers (cargo pockets).
    Legs = 5,
    Hands = 6,
    Feet = 7,
}

/// How many places gear is worn on.
pub const WORN: usize = 8;

impl Wear {
    pub const ALL: [Wear; WORN] = [Wear::Head, Wear::Vest, Wear::Belt, Wear::Back, Wear::Top, Wear::Legs, Wear::Hands, Wear::Feet];
}

/// What an attachment is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Att {
    /// Night-vision goggles on a helmet's mount.
    Nvg,
    /// A plate carrier's pouches (its room).
    VestPouches,
    /// A plate carrier's holster (a pistol).
    VestHolster,
    /// A belt's holster.
    BeltHolster,
    /// A belt pouch (four places).
    BeltPouch,
}

/// One piece of gear.
#[derive(Clone, Copy, Debug)]
pub struct Gear {
    pub item: &'static str,
    pub wear: Wear,
    /// The share of a bullet's damage it stops where it covers (head or body), while it holds.
    pub protection: f32,
    /// How much it takes before it is shot through (damage points); 0 for gear that stops nothing.
    pub durability: u32,
    /// Room of its own (places).
    pub storage: usize,
    /// Its attachment places, in the gear window's order.
    pub atts: &'static [Att],
    /// Its model (`models/gear/<model>.json`), drawn on the body.
    pub model: &'static str,
}

/// One attachment.
#[derive(Clone, Copy, Debug)]
pub struct Attachment {
    pub item: &'static str,
    pub kind: Att,
    /// Room it adds to its gear.
    pub storage: usize,
    pub model: &'static str,
}

pub const GEAR: [Gear; 14] = [
    Gear {
        item: "gunworks:ballistic_helmet",
        wear: Wear::Head,
        protection: 0.6,
        durability: 60,
        storage: 0,
        atts: &[Att::Nvg],
        model: "ballistic_helmet",
    },
    Gear {
        item: "gunworks:plate_carrier",
        wear: Wear::Vest,
        protection: 0.7,
        durability: 120,
        storage: 0,
        atts: &[Att::VestPouches, Att::VestHolster],
        model: "plate_carrier",
    },
    Gear {
        item: "gunworks:plate_carrier_black",
        wear: Wear::Vest,
        protection: 0.7,
        durability: 120,
        storage: 0,
        atts: &[Att::VestPouches, Att::VestHolster],
        model: "plate_carrier_black",
    },
    Gear {
        item: "gunworks:chest_rig",
        wear: Wear::Vest,
        protection: 0.0,
        durability: 0,
        storage: 8,
        atts: &[],
        model: "chest_rig",
    },
    Gear {
        item: "gunworks:military_belt",
        wear: Wear::Belt,
        protection: 0.0,
        durability: 0,
        storage: 0,
        atts: &[Att::BeltHolster, Att::BeltPouch, Att::BeltPouch],
        model: "military_belt",
    },
    Gear {
        item: "gunworks:assault_pack",
        wear: Wear::Back,
        protection: 0.0,
        durability: 0,
        storage: 27,
        atts: &[],
        model: "assault_pack",
    },
    Gear {
        item: "gunworks:field_backpack",
        wear: Wear::Back,
        protection: 0.0,
        durability: 0,
        storage: 36,
        atts: &[],
        model: "field_backpack",
    },
    // Clothes: no bullet protection, pockets as room. (Appended: items are registered in this order.)
    Gear {
        item: "gunworks:combat_shirt",
        wear: Wear::Top,
        protection: 0.0,
        durability: 0,
        storage: 4,
        atts: &[],
        model: "combat_shirt",
    },
    Gear {
        item: "gunworks:field_jacket",
        wear: Wear::Top,
        protection: 0.0,
        durability: 0,
        storage: 8,
        atts: &[],
        model: "field_jacket",
    },
    Gear {
        item: "gunworks:combat_pants",
        wear: Wear::Legs,
        protection: 0.0,
        durability: 0,
        storage: 6,
        atts: &[],
        model: "combat_pants",
    },
    Gear {
        item: "gunworks:tactical_gloves",
        wear: Wear::Hands,
        protection: 0.0,
        durability: 0,
        storage: 0,
        atts: &[],
        model: "tactical_gloves",
    },
    Gear {
        item: "gunworks:combat_boots",
        wear: Wear::Feet,
        protection: 0.0,
        durability: 0,
        storage: 0,
        atts: &[],
        model: "combat_boots",
    },
    Gear {
        item: "gunworks:combat_shirt_black",
        wear: Wear::Top,
        protection: 0.0,
        durability: 0,
        storage: 4,
        atts: &[],
        model: "combat_shirt_black",
    },
    Gear {
        item: "gunworks:combat_pants_black",
        wear: Wear::Legs,
        protection: 0.0,
        durability: 0,
        storage: 6,
        atts: &[],
        model: "combat_pants_black",
    },
];

pub const ATTACHMENTS: [Attachment; 6] = [
    Attachment { item: "gunworks:nvg", kind: Att::Nvg, storage: 0, model: "nvg" },
    Attachment {
        item: "gunworks:plate_carrier_pouches",
        kind: Att::VestPouches,
        storage: 12,
        model: "plate_carrier_pouches",
    },
    Attachment {
        item: "gunworks:plate_carrier_holster",
        kind: Att::VestHolster,
        storage: 0,
        model: "plate_carrier_holster",
    },
    Attachment { item: "gunworks:belt_holster", kind: Att::BeltHolster, storage: 0, model: "belt_holster" },
    Attachment { item: "gunworks:belt_pouch", kind: Att::BeltPouch, storage: 4, model: "belt_pouch" },
    // Appended (items are registered in this order).
    Attachment {
        item: "gunworks:plate_carrier_pouches_black",
        kind: Att::VestPouches,
        storage: 12,
        model: "plate_carrier_pouches_black",
    },
];

// ------------------------------------------------------------------------------------------------ the gear window

/// The gear window's slots, by backing index: the four worn places, the attachment places, the holsters' slots and
/// the room of each place. Unused ones are hidden (the client) and refuse items (both sides).
// 0..WORN: the worn places, by `Wear`.
pub const ATT_HEAD: usize = WORN; // the helmet's one
pub const ATT_VEST: usize = ATT_HEAD + 1; // two
pub const ATT_BELT: usize = ATT_VEST + 2; // three
pub const HOLSTER_VEST: usize = ATT_BELT + 3;
pub const HOLSTER_BELT: usize = HOLSTER_VEST + 1;
pub const ROOM_VEST: usize = HOLSTER_BELT + 1; // 12 places
pub const ROOM_BELT: usize = ROOM_VEST + 12; // 8 places
pub const ROOM_BACK: usize = ROOM_BELT + 8; // 36 places
pub const ROOM_TOP: usize = ROOM_BACK + 36; // 8 places
pub const ROOM_LEGS: usize = ROOM_TOP + 8; // 6 places
pub const SLOTS: usize = ROOM_LEGS + 6;

pub const ROOM_VEST_MAX: usize = ROOM_BELT - ROOM_VEST;
pub const ROOM_BELT_MAX: usize = ROOM_BACK - ROOM_BELT;
pub const ROOM_BACK_MAX: usize = ROOM_TOP - ROOM_BACK;
pub const ROOM_TOP_MAX: usize = ROOM_LEGS - ROOM_TOP;
pub const ROOM_LEGS_MAX: usize = SLOTS - ROOM_LEGS;

/// Where the attachment places of a worn place start, and how many it has at most.
pub fn att_range(w: Wear) -> (usize, usize) {
    match w {
        Wear::Head => (ATT_HEAD, 1),
        Wear::Vest => (ATT_VEST, 2),
        Wear::Belt => (ATT_BELT, 3),
        _ => (HOLSTER_VEST, 0),
    }
}

/// Where a worn place's room starts, and how many places it has at most.
pub fn room_range(w: Wear) -> (usize, usize) {
    match w {
        Wear::Vest => (ROOM_VEST, ROOM_VEST_MAX),
        Wear::Belt => (ROOM_BELT, ROOM_BELT_MAX),
        Wear::Back => (ROOM_BACK, ROOM_BACK_MAX),
        Wear::Top => (ROOM_TOP, ROOM_TOP_MAX),
        Wear::Legs => (ROOM_LEGS, ROOM_LEGS_MAX),
        Wear::Head | Wear::Hands | Wear::Feet => (ROOM_VEST, 0),
    }
}

/// A worn place's holster slot, if it can have one.
pub fn holster_of(w: Wear) -> Option<usize> {
    match w {
        Wear::Vest => Some(HOLSTER_VEST),
        Wear::Belt => Some(HOLSTER_BELT),
        _ => None,
    }
}

/// What the window holds, as far as the rules are concerned: what is worn (places in `GEAR`) and attached (places
/// in `ATTACHMENTS`, by attachment slot).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fit {
    pub worn: [Option<usize>; WORN],
    /// Slots ATT_HEAD..HOLSTER_VEST.
    pub atts: [Option<usize>; 6],
}

/// What a slot of the window is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Worn(Wear),
    /// An attachment place of a worn place: what goes on it.
    Attach(Wear, Att),
    /// A holster's pistol.
    Holster(Wear),
    /// Room of a worn place.
    Room(Wear),
    /// A place this gear doesn't have.
    Unused,
}

impl Fit {
    /// The room a worn place has with what is attached to it.
    pub fn room(&self, w: Wear) -> usize {
        let Some(g) = self.worn[w as usize] else { return 0 };
        let (a0, n) = att_range(w);
        let added: usize = (0..n)
            .filter_map(|i| self.atts.get(a0 + i - ATT_HEAD).copied().flatten())
            .map(|a| ATTACHMENTS[a].storage)
            .sum();
        (GEAR[g].storage + added).min(room_range(w).1)
    }

    /// Whether a worn place has a holster attached.
    pub fn holster(&self, w: Wear) -> bool {
        let Some(g) = self.worn[w as usize] else { return false };
        let (a0, _) = att_range(w);
        GEAR[g].atts.iter().enumerate().any(|(i, k)| {
            matches!(k, Att::VestHolster | Att::BeltHolster) && self.atts[a0 + i - ATT_HEAD].is_some_and(|a| ATTACHMENTS[a].kind == *k)
        })
    }

    /// What slot `slot` is with this gear.
    pub fn kind(&self, slot: usize) -> Kind {
        if slot < WORN {
            return Kind::Worn(Wear::ALL[slot]);
        }
        for w in Wear::ALL {
            let (a0, n) = att_range(w);
            if (a0..a0 + n).contains(&slot) {
                let Some(g) = self.worn[w as usize] else { return Kind::Unused };
                return GEAR[g].atts.get(slot - a0).map_or(Kind::Unused, |k| Kind::Attach(w, *k));
            }
            if holster_of(w) == Some(slot) {
                return if self.holster(w) { Kind::Holster(w) } else { Kind::Unused };
            }
            let (r0, _) = room_range(w);
            let n = room_range(w).1;
            if n > 0 && (r0..r0 + n).contains(&slot) {
                return if slot - r0 < self.room(w) { Kind::Room(w) } else { Kind::Unused };
            }
        }
        Kind::Unused
    }

    /// Which slots are in use, as three bit masks (the window's data slots: slots 0-31, 32-63, 64-).
    pub fn masks(&self) -> [i32; 3] {
        let mut m = [0u32; 3];
        for s in 0..SLOTS {
            if self.kind(s) != Kind::Unused {
                m[s / 32] |= 1 << (s % 32);
            }
        }
        m.map(|x| x as i32)
    }
}

/// Whether slot `s` is in use by masks `m`.
pub fn in_use(m: &[i32], s: usize) -> bool {
    m.get(s / 32).is_some_and(|x| (*x as u32) & (1 << (s % 32)) != 0)
}

/// What an item is, as far as gear goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    Gear(usize),
    Attachment(usize),
    Pistol,
    Other,
}

/// Whether `thing` may go into slot `slot` with this gear.
pub fn may_place(fit: &Fit, slot: usize, thing: Thing) -> bool {
    match (fit.kind(slot), thing) {
        (Kind::Worn(w), Thing::Gear(g)) => GEAR[g].wear == w,
        (Kind::Attach(_, k), Thing::Attachment(a)) => ATTACHMENTS[a].kind == k,
        (Kind::Holster(_), Thing::Pistol) => true,
        // Room takes anything but gear (no backpack in a pouch).
        (Kind::Room(_), Thing::Gear(_)) => false,
        (Kind::Room(_), _) => true,
        _ => false,
    }
}

/// The room an attachment in slot `slot` gives, as the slots that would go if it came off: they must be empty first
/// (a pouch full of magazines stays on), as must a holster with its pistol.
pub fn freed_by(fit: &Fit, slot: usize) -> Vec<usize> {
    let Kind::Attach(w, k) = fit.kind(slot) else { return Vec::new() };
    let mut without = *fit;
    without.atts[slot - ATT_HEAD] = None;
    let mut out = Vec::new();
    if matches!(k, Att::VestHolster | Att::BeltHolster) {
        out.extend(holster_of(w));
    }
    let (r0, _) = room_range(w);
    out.extend((r0 + without.room(w))..(r0 + fit.room(w)));
    out
}

/// The slots of a worn place's attachments and room, as packed into the gear item when it comes off.
pub fn contents_of(w: Wear) -> (Vec<usize>, Vec<usize>) {
    let (a0, n) = att_range(w);
    let (r0, rn) = room_range(w);
    let mut room: Vec<usize> = holster_of(w).into_iter().collect();
    room.extend(r0..r0 + rn);
    ((a0..a0 + n).collect(), room)
}

/// How much of a bullet's `damage` gets through gear `g` with `dur` left (0..=durability), and what is left of it
/// after. A plate shot through stops nothing more.
pub fn stop(g: &Gear, dur: u32, damage: f32) -> (f32, u32) {
    if g.durability == 0 || dur == 0 {
        return (damage, dur);
    }
    let through = damage * (1.0 - g.protection);
    let worn = (damage * g.protection).ceil() as u32;
    (through, dur.saturating_sub(worn.max(1)))
}

#[cfg(test)]
pub fn gear_by_item(item: &str) -> Option<usize> {
    GEAR.iter().position(|g| g.item == item)
}

#[cfg(test)]
pub fn attachment_by_item(item: &str) -> Option<usize> {
    ATTACHMENTS.iter().position(|a| a.item == item)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(item: &str) -> usize {
        gear_by_item(item).unwrap()
    }

    fn a(item: &str) -> usize {
        attachment_by_item(item).unwrap()
    }

    #[test]
    fn the_layout_has_room_for_the_biggest_gear() {
        for gear in GEAR {
            let (a0, n) = att_range(gear.wear);
            assert!(gear.atts.len() <= n, "{}", gear.item);
            assert!(gear.storage <= room_range(gear.wear).1, "{}", gear.item);
            assert!(a0 + gear.atts.len() <= HOLSTER_VEST);
        }
        assert_eq!(ROOM_BACK_MAX, 36);
        // Every slot is one thing.
        let fit = Fit::default();
        assert_eq!(fit.kind(0), Kind::Worn(Wear::Head));
        assert_eq!(fit.kind(SLOTS - 1), Kind::Unused);
    }

    #[test]
    fn a_bare_plate_carrier_has_no_room_until_its_pouches_go_on() {
        let mut fit = Fit::default();
        fit.worn[1] = Some(g("gunworks:plate_carrier"));
        assert_eq!(fit.room(Wear::Vest), 0);
        assert_eq!(fit.kind(ATT_VEST), Kind::Attach(Wear::Vest, Att::VestPouches));
        assert_eq!(fit.kind(ROOM_VEST), Kind::Unused);
        assert!(may_place(&fit, ATT_VEST, Thing::Attachment(a("gunworks:plate_carrier_pouches"))));
        assert!(!may_place(&fit, ATT_VEST, Thing::Attachment(a("gunworks:belt_pouch"))));
        fit.atts[ATT_VEST - ATT_HEAD] = Some(a("gunworks:plate_carrier_pouches"));
        assert_eq!(fit.room(Wear::Vest), 12);
        assert_eq!(fit.kind(ROOM_VEST + 11), Kind::Room(Wear::Vest));
        assert_eq!(fit.kind(ROOM_VEST + 12), Kind::Unused);
        // Its holster: only a pistol, only with the holster on.
        assert_eq!(fit.kind(HOLSTER_VEST), Kind::Unused);
        fit.atts[ATT_VEST + 1 - ATT_HEAD] = Some(a("gunworks:plate_carrier_holster"));
        assert_eq!(fit.kind(HOLSTER_VEST), Kind::Holster(Wear::Vest));
        assert!(may_place(&fit, HOLSTER_VEST, Thing::Pistol));
        assert!(!may_place(&fit, HOLSTER_VEST, Thing::Other));
    }

    #[test]
    fn a_chest_rig_has_room_of_its_own_and_no_attachments() {
        let mut fit = Fit::default();
        fit.worn[1] = Some(g("gunworks:chest_rig"));
        assert_eq!(fit.room(Wear::Vest), 8);
        assert_eq!(fit.kind(ATT_VEST), Kind::Unused);
    }

    #[test]
    fn belt_pouches_add_up_and_a_full_one_stays_on() {
        let mut fit = Fit::default();
        fit.worn[2] = Some(g("gunworks:military_belt"));
        let p = a("gunworks:belt_pouch");
        fit.atts[ATT_BELT + 1 - ATT_HEAD] = Some(p);
        fit.atts[ATT_BELT + 2 - ATT_HEAD] = Some(p);
        assert_eq!(fit.room(Wear::Belt), 8);
        // Taking the second pouch off frees the last four places.
        assert_eq!(freed_by(&fit, ATT_BELT + 2), (ROOM_BELT + 4..ROOM_BELT + 8).collect::<Vec<_>>());
        // The holster place takes only a holster.
        assert!(may_place(&fit, ATT_BELT, Thing::Attachment(a("gunworks:belt_holster"))));
        assert!(!may_place(&fit, ATT_BELT, Thing::Attachment(p)));
    }

    #[test]
    fn gear_goes_only_where_it_is_worn_and_never_into_room() {
        let mut fit = Fit::default();
        let pack = g("gunworks:assault_pack");
        assert!(may_place(&fit, 3, Thing::Gear(pack)));
        assert!(!may_place(&fit, 1, Thing::Gear(pack)));
        fit.worn[3] = Some(pack);
        assert_eq!(fit.room(Wear::Back), 27);
        assert!(!may_place(&fit, ROOM_BACK, Thing::Gear(g("gunworks:chest_rig"))));
        assert!(may_place(&fit, ROOM_BACK, Thing::Other));
        assert!(may_place(&fit, ROOM_BACK, Thing::Attachment(0)));
    }

    #[test]
    fn the_masks_name_the_slots_in_use() {
        let mut fit = Fit::default();
        fit.worn[3] = Some(g("gunworks:field_backpack"));
        let m = fit.masks();
        assert!(in_use(&m, 0) && in_use(&m, 3) && in_use(&m, ROOM_BACK) && in_use(&m, ROOM_TOP - 1));
        assert!(!in_use(&m, ROOM_VEST) && !in_use(&m, ATT_HEAD) && !in_use(&m, ROOM_TOP));
        // Every worn place is always shown; the masks fit the window's three data slots.
        assert!((0..WORN).all(|s| in_use(&m, s)));
        assert!(SLOTS <= 96);
    }

    #[test]
    fn clothes_go_on_their_own_places_and_bring_pockets() {
        let mut fit = Fit::default();
        let jacket = g("gunworks:field_jacket");
        let pants = g("gunworks:combat_pants");
        assert!(may_place(&fit, Wear::Top as usize, Thing::Gear(jacket)));
        assert!(!may_place(&fit, Wear::Vest as usize, Thing::Gear(jacket)));
        assert!(may_place(&fit, Wear::Legs as usize, Thing::Gear(pants)));
        assert!(may_place(&fit, Wear::Hands as usize, Thing::Gear(g("gunworks:tactical_gloves"))));
        assert!(may_place(&fit, Wear::Feet as usize, Thing::Gear(g("gunworks:combat_boots"))));
        fit.worn[Wear::Top as usize] = Some(jacket);
        fit.worn[Wear::Legs as usize] = Some(pants);
        assert_eq!(fit.room(Wear::Top), 8);
        assert_eq!(fit.kind(ROOM_TOP + 7), Kind::Room(Wear::Top));
        assert_eq!(fit.kind(ROOM_LEGS + 5), Kind::Room(Wear::Legs));
        assert_eq!(fit.kind(ROOM_LEGS), Kind::Room(Wear::Legs));
        fit.worn[Wear::Top as usize] = Some(g("gunworks:combat_shirt"));
        assert_eq!(fit.kind(ROOM_TOP + 4), Kind::Unused);
        // Gloves and boots have no room and nothing to attach.
        fit.worn[Wear::Hands as usize] = Some(g("gunworks:tactical_gloves"));
        assert_eq!(fit.room(Wear::Hands), 0);
        let (c_att, c_room) = contents_of(Wear::Feet);
        assert!(c_att.is_empty() && c_room.is_empty());
    }

    #[test]
    fn a_plate_stops_most_of_a_bullet_until_it_is_shot_through() {
        let pc = &GEAR[g("gunworks:plate_carrier")];
        let (through, left) = stop(pc, pc.durability, 17.0);
        assert!((through - 17.0 * 0.3).abs() < 1e-4);
        assert!(left < pc.durability);
        let (through, _) = stop(pc, 0, 17.0);
        assert_eq!(through, 17.0);
        let rig = &GEAR[g("gunworks:chest_rig")];
        assert_eq!(stop(rig, 0, 10.0).0, 10.0);
    }
}
