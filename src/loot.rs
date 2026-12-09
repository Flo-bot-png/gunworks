//! Where guns are found: they are not crafted, they lie in the world's chests, the weak ones in plain places (a
//! village's houses), the strong in hard ones (an End City). Four tiers by the chest's loot table; each fill rolls
//! once for a gun (empty, now and then with a part-filled magazine or a few loose rounds beside it), once for a
//! magazine, once for an attachment, once for a handful of rounds. A trial chamber's vault, which only says it
//! ejects, gets a roll of its own (tier 3, an ominous one tier 4), its find dropped beside it.
use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::*;

use crate::guns::{GUNS, MAGAZINES, OPTICS};
use crate::{data, keys};

/// The tier of a chest's loot table: 1 plain, 2 middling, 3 hard, 4 the hardest. None: no guns there.
pub fn table_tier(table: &str) -> Option<usize> {
    let t = table.strip_prefix("minecraft:chests/")?;
    if t.starts_with("village/") || matches!(t, "shipwreck_supply" | "shipwreck_treasure" | "igloo_chest") {
        return Some(1);
    }
    Some(match t {
        "pillager_outpost" | "desert_pyramid" | "jungle_temple" | "abandoned_mineshaft" | "simple_dungeon"
        | "ruined_portal" | "underwater_ruin_small" | "underwater_ruin_big" => 2,
        "woodland_mansion" | "nether_bridge" | "stronghold_corridor" | "stronghold_crossing" | "stronghold_library"
        | "bastion_other" | "bastion_bridge" | "bastion_hoglin_stable" | "ancient_city" => 3,
        "end_city_treasure" | "bastion_treasure" => 4,
        _ => return None,
    })
}

/// The chances a fill finds a gun, a magazine, an attachment, a handful of rounds (in tier order).
const CHANCES: [[f64; 4]; 4] =
    [[0.08, 0.12, 0.08, 0.20], [0.15, 0.20, 0.15, 0.25], [0.25, 0.25, 0.20, 0.30], [0.40, 0.30, 0.30, 0.35]];

/// The guns of each tier (their items), and how often each comes against the others (AWM and M82 half as often).
const GUN_TIERS: [&[(&str, u32)]; 4] = [
    &[("m1911", 2), ("glock19", 2), ("glock19_desert", 2), ("glock17", 2), ("p320", 2), ("mp18", 2), ("mp43", 2)],
    &[
        ("fnx45", 2), ("python", 2), ("mosin", 2), ("sks", 2), ("cz527", 2), ("m70", 2), ("cz550", 2), ("mp133", 2),
        ("pm12", 2), ("mp5k", 2), ("ump45", 2),
    ],
    &[
        ("deagle", 2), ("akm", 2), ("ak74", 2), ("ak101", 2), ("m16a2", 2), ("scar_l", 2), ("fal", 2), ("aug_a1", 2),
        ("g36", 2), ("m14", 2), ("svd", 2), ("saiga12k", 2), ("bbf95", 2),
    ],
    &[("m4a1", 2), ("scar_h", 2), ("aug_a3", 2), ("awm", 1), ("m82", 1)],
];

/// The special magazines (drums, the long and the coupled ones): a tier above their guns'.
const SPECIAL_MAGS: [&str; 8] =
    ["glock19_drum", "ak_drum_75", "ak74_mag_45", "aug_mag_42", "quad_magazine", "stanag_coupled", "pmag_40", "pmag_40_green"];

/// The attachments of each tier: the optics by their item, and the suppressors and the laser.
const PART_TIERS: [&[&str]; 4] = [
    &["red_dot"],
    &["suppressor", "laser", "rvn_sight", "pu_scope", "ak_rail_adapter"],
    &["combat_sight", "baraka_sight", "atog_4x", "marksman_scope", "hunting_scope", "pso1", "starlight_optic"],
    &["atog_6x", "nv_pvs4", "rifle_suppressor", "east_suppressor"],
];

/// The chance a fill finds a piece of military gear (or a battery), by tier.
const GEAR_CHANCE: [f64; 4] = [0.12, 0.18, 0.25, 0.35];

/// The gear of each tier (gear, attachments and batteries by their item), weighted: belts, pouches and packs in
/// plain places, helmets, plate carriers and goggles in hard ones.
const GEAR_TIERS: [&[(&str, u32)]; 4] = [
    &[
        ("belt_pouch", 3), ("military_belt", 2), ("assault_pack", 2), ("chest_rig", 1), ("battery_9v", 3),
        ("combat_shirt", 2), ("combat_pants", 2), ("tactical_gloves", 2), ("combat_boots", 2), ("field_jacket", 1),
    ],
    &[
        ("chest_rig", 2), ("military_belt", 2), ("belt_holster", 2), ("belt_pouch", 2), ("assault_pack", 2),
        ("ballistic_helmet", 1), ("plate_carrier_pouches", 1), ("field_backpack", 1), ("battery_9v", 3),
        ("field_jacket", 2), ("combat_pants", 2), ("combat_boots", 2), ("tactical_gloves", 1),
    ],
    &[
        ("plate_carrier", 2), ("plate_carrier_black", 1), ("ballistic_helmet", 2), ("plate_carrier_pouches", 2),
        ("plate_carrier_holster", 2), ("field_backpack", 2), ("nvg", 1), ("battery_9v", 3), ("field_jacket", 1),
        ("combat_shirt_black", 1), ("combat_pants_black", 1), ("plate_carrier_pouches_black", 1),
    ],
    &[
        ("plate_carrier", 2), ("plate_carrier_black", 2), ("ballistic_helmet", 2), ("nvg", 2), ("field_backpack", 2),
        ("battery_9v", 3), ("combat_shirt_black", 2), ("combat_pants_black", 2), ("plate_carrier_pouches_black", 2),
    ],
];

fn gear_key(k: &crate::Keys, item: &str) -> Option<ItemKey> {
    if item == "battery_9v" {
        return Some(k.battery);
    }
    if let Some(i) = crate::gear::GEAR.iter().position(|g| id(g.item) == item) {
        return k.gear_items.get(i).copied();
    }
    crate::gear::ATTACHMENTS.iter().position(|a| id(a.item) == item).and_then(|i| k.att_items.get(i).copied())
}

fn id(item: &str) -> &str {
    item.strip_prefix("gunworks:").unwrap_or(item)
}

/// A gun's tier (its place in `GUNS`), if it is found at all.
pub fn gun_tier(gun: usize) -> Option<usize> {
    let item = id(GUNS[gun].item);
    (0..4).find(|t| GUN_TIERS[*t].iter().any(|(g, _)| *g == item)).map(|t| t + 1)
}

/// A magazine's tier: its lowest gun's, a special one's a tier above (at most 4).
pub fn mag_tier(mag: usize) -> Option<usize> {
    let lowest = (0..GUNS.len()).filter(|g| GUNS[*g].magazines.contains(&mag)).filter_map(gun_tier).min()?;
    Some(if SPECIAL_MAGS.contains(&id(MAGAZINES[mag].item)) { (lowest + 1).min(4) } else { lowest })
}

/// An attachment's tier, by its item (the rolls read `PART_TIERS` directly).
#[cfg(test)]
pub fn part_tier(item: &str) -> Option<usize> {
    (0..4).find(|t| PART_TIERS[*t].contains(&id(item))).map(|t| t + 1)
}

/// What a tier holds, weighted: guns (places in `GUNS`), magazines (in `MAGAZINES`; a gun's own standard one twice
/// as often as the rest), the ammunition of its guns (as often as those guns come: places in `GUNS` of a gun firing
/// it, for its key).
fn pools(tier: usize) -> (Vec<(usize, u32)>, Vec<(usize, u32)>, Vec<(usize, u32)>) {
    let guns: Vec<(usize, u32)> = GUN_TIERS[tier - 1]
        .iter()
        .filter_map(|(g, w)| GUNS.iter().position(|x| id(x.item) == *g).map(|i| (i, *w)))
        .collect();
    let mags = (0..MAGAZINES.len())
        .filter(|m| mag_tier(*m) == Some(tier))
        .map(|m| (m, if GUNS.iter().any(|g| g.magazines.first() == Some(&m)) { 2 } else { 1 }))
        .collect();
    let mut ammo: Vec<(usize, u32)> = Vec::new();
    for (g, w) in &guns {
        match ammo.iter_mut().find(|(a, _)| GUNS[*a].ammo == GUNS[*g].ammo) {
            Some((_, aw)) => *aw += w,
            None => ammo.push((*g, *w)),
        }
    }
    (guns, mags, ammo)
}

/// A small random source of the loot's own (xorshift), stirred by where and when it is asked.
struct Dice(u64);

impl Dice {
    fn new(salt: u64) -> Dice {
        static TURN: Mutex<u64> = Mutex::new(0x9E37_79B9_7F4A_7C15);
        let mut t = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        *t = t.wrapping_mul(6364136223846793005).wrapping_add(salt ^ now) | 1;
        Dice(*t)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// 0..1.
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }

    fn between(&mut self, lo: i32, hi: i32) -> i32 {
        lo + (self.next() % (hi - lo + 1) as u64) as i32
    }

    fn pick<T: Copy>(&mut self, list: &[(T, u32)]) -> Option<T> {
        let total: u32 = list.iter().map(|(_, w)| w).sum();
        if total == 0 {
            return None;
        }
        let mut r = (self.next() % total as u64) as u32;
        for (x, w) in list {
            if r < *w {
                return Some(*x);
            }
            r -= w;
        }
        None
    }
}

fn stack_of(key: ItemKey, count: u32) -> ItemStack {
    let mut s = ItemStack::of(key);
    let _ = s.set_count(count.max(1));
    s
}

/// A magazine holding 10 to 60 % of what it takes.
fn part_filled(k: &crate::Keys, mag: usize, dice: &mut Dice) -> ItemStack {
    let cap = MAGAZINES[mag].capacity;
    let rounds = (cap as f64 * (0.1 + 0.5 * dice.unit())).round().max(1.0) as i32;
    data::with_mag_rounds(&ItemStack::of(k.mags[mag].item), rounds.min(cap))
}

/// What one fill of a tier finds.
fn roll(tier: usize, dice: &mut Dice) -> Vec<ItemStack> {
    let Some(k) = keys() else { return Vec::new() };
    let (guns, mags, ammo) = pools(tier);
    let [p_gun, p_mag, p_part, p_ammo] = CHANCES[tier - 1];
    let mut out = Vec::new();
    if dice.chance(p_gun)
        && let Some(g) = dice.pick(&guns)
    {
        out.push(ItemStack::of(k.guns[g].item));
        // Now and then what it takes beside it: a part-filled magazine, or a few loose rounds.
        if dice.chance(0.5) {
            match GUNS[g].magazines.first() {
                Some(&m) => out.push(part_filled(k, m, dice)),
                None => out.push(stack_of(k.guns[g].ammo, dice.between(2, 8) as u32)),
            }
        }
    }
    if dice.chance(p_mag)
        && let Some(m) = dice.pick(&mags)
    {
        out.push(part_filled(k, m, dice));
    }
    if dice.chance(p_part) {
        let parts: Vec<(ItemKey, u32)> = PART_TIERS[tier - 1].iter().filter_map(|p| part_key(k, p)).map(|x| (x, 1)).collect();
        if let Some(p) = dice.pick(&parts) {
            out.push(ItemStack::of(p));
        }
    }
    if dice.chance(p_ammo)
        && let Some(g) = dice.pick(&ammo)
    {
        out.push(stack_of(k.guns[g].ammo, dice.between(4, 16) as u32));
    }
    if dice.chance(GEAR_CHANCE[tier - 1]) {
        let gear: Vec<(ItemKey, u32)> = GEAR_TIERS[tier - 1].iter().filter_map(|(g, w)| gear_key(k, g).map(|x| (x, *w))).collect();
        if let Some(g) = dice.pick(&gear) {
            let stack = ItemStack::of(g);
            // A battery found is part used, as in DayZ.
            out.push(if g == k.battery { crate::nv::with_charge(&stack, dice.between(crate::nv::CHARGE / 3, crate::nv::CHARGE)) } else { stack });
        }
    }
    out
}

fn part_key(k: &crate::Keys, part: &str) -> Option<ItemKey> {
    match part {
        "suppressor" => Some(k.suppressor),
        "rifle_suppressor" => Some(k.rifle_suppressor),
        "east_suppressor" => Some(k.east_suppressor),
        "ak_rail_adapter" => Some(k.rail_adapter),
        "laser" => Some(k.laser),
        _ => OPTICS.iter().position(|o| id(o.item) == part).map(|i| k.optics[i]),
    }
}

/// A chest (or a chest minecart) being filled from its loot table: what the tier finds goes in with the rest.
pub fn filled(event: &mut ContainerLootFilledEvent<'_, '_>) {
    let Some(tier) = table_tier(event.context.table) else { return };
    let salt = event.context.block.map_or(0, |b| (b[0] as u64) << 40 ^ (b[1] as u64) << 20 ^ b[2] as u64);
    let mut dice = Dice::new(salt);
    // An ancient city's chests now and then hold its best.
    let tier = if event.context.table == "minecraft:chests/ancient_city" && dice.chance(0.25) { 4 } else { tier };
    let found = roll(tier, &mut dice);
    if !found.is_empty() {
        crate::debug::note(format!("loot: {} (tier {tier}) gets {} stacks", event.context.table, found.len()));
    }
    for s in found {
        let _ = event.drops.push(s);
    }
}

/// When each vault last rolled (a vault ejects its reward an item at a time: one roll for them all).
static VAULTS: Mutex<Option<HashMap<[i32; 3], std::time::Instant>>> = Mutex::new(None);

/// A trial chamber's vault ejecting its reward: once per opening, a roll of tier 3 (an ominous vault's tier 4),
/// what it finds dropped on top of the vault.
pub fn vault(host: &mut dyn ServerHost, pos: [i32; 3]) {
    {
        let mut v = VAULTS.lock().unwrap_or_else(|e| e.into_inner());
        let map = v.get_or_insert_with(HashMap::new);
        let now = std::time::Instant::now();
        if map.get(&pos).is_some_and(|t| now.duration_since(*t).as_secs() < 10) {
            return;
        }
        map.retain(|_, t| now.duration_since(*t).as_secs() < 60);
        map.insert(pos, now);
    }
    let Some(level) = host.level("minecraft:overworld") else { return };
    let ominous = level.block_property(&*host, pos, "ominous") == Some("true");
    let tier = if ominous { 4 } else { 3 };
    let mut dice = Dice::new((pos[0] as u64) << 32 ^ pos[2] as u64);
    let found = roll(tier, &mut dice);
    crate::debug::note(format!("loot: vault at {pos:?} (tier {tier}) drops {} stacks", found.len()));
    for s in found {
        let _ = level.spawn_item(host, pos[0] as f64 + 0.5, pos[1] as f64 + 1.2, pos[2] as f64 + 0.5, s, 10);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_gun_is_found_in_exactly_one_tier() {
        for (i, g) in GUNS.iter().enumerate() {
            let n = GUN_TIERS.iter().filter(|t| t.iter().any(|(x, _)| *x == id(g.item))).count();
            assert_eq!(n, 1, "{}", g.item);
            assert!(gun_tier(i).is_some());
        }
        // And nothing named that is not a gun.
        for t in GUN_TIERS {
            for (g, _) in t {
                assert!(GUNS.iter().any(|x| id(x.item) == *g), "{g}");
            }
        }
    }

    #[test]
    fn every_piece_of_gear_is_found_and_nothing_else_is_named() {
        let named = |item: &str| GEAR_TIERS.iter().any(|t| t.iter().any(|(x, _)| *x == id(item)));
        for g in crate::gear::GEAR.iter() {
            assert!(named(g.item), "{}", g.item);
        }
        for a in crate::gear::ATTACHMENTS.iter() {
            assert!(named(a.item), "{}", a.item);
        }
        for t in GEAR_TIERS {
            for (x, _) in t {
                let known = *x == "battery_9v"
                    || crate::gear::GEAR.iter().any(|g| id(g.item) == *x)
                    || crate::gear::ATTACHMENTS.iter().any(|a| id(a.item) == *x);
                assert!(known, "{x}");
            }
        }
        assert!(OPTICS.iter().all(|o| o.item.is_empty() || o.mount == crate::guns::Mount::None || part_tier(o.item).is_some() || o.item == "gunworks:red_dot"));
    }

    #[test]
    fn the_examples_are_where_they_were_asked_for() {
        let tier = |g: &str| gun_tier(GUNS.iter().position(|x| id(x.item) == g).unwrap());
        assert_eq!(tier("m1911"), Some(1));
        assert_eq!(table_tier("minecraft:chests/village/village_weaponsmith"), Some(1));
        assert_eq!(tier("m4a1"), Some(4));
        assert_eq!(table_tier("minecraft:chests/end_city_treasure"), Some(4));
        assert_eq!(table_tier("minecraft:chests/spawn_bonus_chest"), None);
        assert_eq!(table_tier("minecraft:entities/zombie"), None);
    }

    #[test]
    fn every_magazine_and_attachment_has_a_tier() {
        for m in 0..MAGAZINES.len() {
            let t = mag_tier(m).unwrap_or_else(|| panic!("{}", MAGAZINES[m].item));
            // Never below the weakest gun that takes it.
            let lowest = (0..GUNS.len()).filter(|g| GUNS[*g].magazines.contains(&m)).filter_map(gun_tier).min();
            assert!(Some(t) >= lowest, "{}", MAGAZINES[m].item);
        }
        let drum = MAGAZINES.iter().position(|x| id(x.item) == "glock19_drum").unwrap();
        assert_eq!(mag_tier(drum), Some(2));
        for o in OPTICS.iter().filter(|o| o.mount != crate::guns::Mount::None) {
            assert!(part_tier(o.item).is_some(), "{}", o.item);
        }
        for p in ["suppressor", "rifle_suppressor", "laser"] {
            assert!(part_tier(p).is_some(), "{p}");
        }
    }

    #[test]
    fn each_tier_has_guns_magazines_and_ammunition() {
        for t in 1..=4 {
            let (guns, mags, ammo) = pools(t);
            assert!(!guns.is_empty() && !mags.is_empty() && !ammo.is_empty(), "tier {t}");
        }
    }

    #[test]
    fn the_dice_keep_to_their_odds() {
        let mut d = Dice::new(7);
        let hits = (0..20000).filter(|_| d.chance(0.25)).count();
        assert!((4500..5500).contains(&hits), "{hits}");
        let picks: Vec<usize> = (0..3000).filter_map(|_| d.pick(&[(0usize, 2), (1, 1)])).collect();
        let zeros = picks.iter().filter(|x| **x == 0).count();
        assert!((1800..2200).contains(&zeros), "{zeros}");
    }
}
