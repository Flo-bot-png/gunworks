//! Night vision, on 9V batteries as in DayZ: the goggles on a helmet (Y puts them down over the eyes or up again)
//! and the night-vision scopes (the PVS-4 and the Starlight optic, at the eyepiece). Each draws on a battery the
//! player carries (in the inventory or in the gear's room), a second of charge for each second of use; an empty
//! battery stays, at 0%. While powered the player has night vision (the game's effect, short and kept topped up);
//! the client tints the view green and grainy behind the goggles' tubes.

use crate::data;
use crate::gear_server::{self, GearPos};
use crate::compat::InventoryCompat;
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

/// The action the client sends with Y.
pub const TOGGLE: i32 = 61;

/// A fresh battery's charge, in seconds of use (20 minutes).
pub const CHARGE: i32 = 1200;
const CHARGE_KEY: &str = "charge";

/// How long the night vision lasts once given (topped up every second while powered). Over 200 ticks, so the game
/// never starts its fading flicker.
pub const NIGHT_TICKS: i32 = 260;

#[derive(Default)]
struct Nv {
    /// Players whose goggles are down.
    down: HashSet<u128>,
    /// When each player last drew on a battery (server tick), so goggles and a scope together draw once.
    drawn: HashMap<u128, u64>,
    /// Players told their battery is flat (told once until they have power again).
    told: HashSet<u128>,
    tick: u64,
}

static NV: Mutex<Option<Nv>> = Mutex::new(None);

fn nv<R>(f: impl FnOnce(&mut Nv) -> R) -> R {
    let mut g = NV.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Nv::default))
}

/// Whether a player's goggles are down over their eyes.
pub fn goggles_down(uuid: u128) -> bool {
    nv(|s| s.down.contains(&uuid))
}

// ------------------------------------------------------------------------------------------------ batteries

/// A battery's charge left, in seconds (a battery never used is full).
pub fn charge(stack: &ItemStack) -> i32 {
    data::custom_data(stack).and_then(|c| data::int(&c, CHARGE_KEY)).unwrap_or(CHARGE).clamp(0, CHARGE)
}

pub fn with_charge(stack: &ItemStack, charge: i32) -> ItemStack {
    let mut c = data::custom_data(stack).unwrap_or_default();
    c.insert(data::key(CHARGE_KEY), Tag::Int(charge.max(0)));
    data::with_custom_data(stack, c)
}

fn is_battery(stack: &ItemStack) -> bool {
    crate::keys().is_some_and(|k| stack.item() == k.battery)
}

enum Place {
    Slot(u32),
    Gear(GearPos),
}

/// The battery to draw on: the emptiest that still has charge (so one runs down before the next is started), the
/// inventory's before the gear's.
fn battery(host: &mut dyn ServerHost, player: PlayerRef) -> Option<(Place, ItemStack)> {
    let mut found: Vec<(Place, ItemStack)> = player
        .inventory_slots(&*host)
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, s)| is_battery(s))
        .map(|(slot, s)| (Place::Slot(slot), s))
        .collect();
    found.extend(gear_server::carried(host, player).into_iter().filter(|(_, s)| is_battery(s)).map(|(p, s)| (Place::Gear(p), s)));
    found.into_iter().filter(|(_, s)| charge(s) > 0).min_by_key(|(_, s)| charge(s))
}

/// Draws a second of power for a player's night vision; whether there was any. Draws at most once a second
/// whatever asks (goggles and a scope together).
fn draw_power(host: &mut dyn ServerHost, player: PlayerRef) -> bool {
    let uuid = player.uuid();
    let (now, drawn) = nv(|s| (s.tick, s.drawn.get(&uuid).copied()));
    if drawn.is_some_and(|t| now < t + 20) {
        return true;
    }
    let Some((place, stack)) = battery(host, player) else {
        nv(|s| s.drawn.remove(&uuid));
        return false;
    };
    let after = with_charge(&stack, charge(&stack) - 1);
    let _ = match place {
        Place::Slot(slot) => player.set_inventory_slot(host, slot, Some(after)).is_ok(),
        Place::Gear(pos) => gear_server::put(host, player, pos, Some(after)),
    };
    nv(|s| {
        s.drawn.insert(uuid, now);
        s.told.remove(&uuid);
    });
    true
}

fn give_night_vision(host: &mut dyn ServerHost, player: PlayerRef) {
    if let (Some(k), Some(living)) = (crate::keys(), host.living(player.entity())) {
        let _ = living.add_effect(host, &ActiveEffect::new(k.night_vision, NIGHT_TICKS, 0, true, false, false));
    }
}

/// Takes away the night vision this gives (not a potion's, which lasts longer).
pub fn take_night_vision(host: &mut dyn ServerHost, player: PlayerRef) {
    if let (Some(k), Some(living)) = (crate::keys(), host.living(player.entity())) {
        if living.effect(&*host, k.night_vision).is_some_and(|e| e.duration <= NIGHT_TICKS) {
            let _ = living.remove_effect(host, k.night_vision);
        }
    }
}

fn tell_flat(host: &mut dyn ServerHost, player: PlayerRef) {
    let uuid = player.uuid();
    if nv(|s| s.told.insert(uuid)) {
        let _ = player.action_bar(host, Text::translate("hud.gunworks.no_battery", Vec::new()));
    }
}

/// A night-vision scope at the eye, each second (and as it comes up): power and night vision, or none.
pub fn scope(host: &mut dyn ServerHost, player: PlayerRef) {
    if draw_power(host, player) {
        give_night_vision(host, player);
    } else {
        take_night_vision(host, player);
        tell_flat(host, player);
    }
}

// ------------------------------------------------------------------------------------------------ the goggles

/// Y: the goggles down or up (if the helmet worn has them).
pub fn toggle(host: &mut dyn ServerHost, player: PlayerRef) {
    let uuid = player.uuid();
    if !gear_server::goggles_fitted(host, player) {
        nv(|s| s.down.remove(&uuid));
        let _ = player.action_bar(host, Text::translate("hud.gunworks.no_goggles", Vec::new()));
        return;
    }
    let down = nv(|s| {
        if s.down.remove(&uuid) {
            false
        } else {
            s.down.insert(uuid);
            true
        }
    });
    if down {
        if draw_power(host, player) {
            give_night_vision(host, player);
        } else {
            tell_flat(host, player);
        }
    } else {
        take_night_vision(host, player);
    }
    gear_server::refresh_look(host, player);
    let eye = player.entity().eye_position(&*host);
    if let (Some(level), Some(eye)) = (player.level(&*host), eye) {
        let _ = level.play_sound(host, "gunworks:slide_lock", eye, SoundSource::Players, 0.4, if down { 1.3 } else { 1.6 }, None);
    }
}

pub fn tick(host: &mut dyn ServerHost) {
    let now = nv(|s| {
        s.tick += 1;
        s.tick
    });
    if now % 20 != 0 {
        return;
    }
    for uuid in nv(|s| s.down.iter().copied().collect::<Vec<_>>()) {
        let Some(player) = host.player(uuid) else {
            nv(|s| s.down.remove(&uuid));
            continue;
        };
        // Goggles taken off (the helmet, or the goggles from it): they are up.
        if !gear_server::goggles_fitted(host, player) {
            if !gear_server::window_open(uuid) {
                nv(|s| s.down.remove(&uuid));
                take_night_vision(host, player);
                gear_server::refresh_look(host, player);
            }
            continue;
        }
        if draw_power(host, player) {
            give_night_vision(host, player);
        } else {
            take_night_vision(host, player);
            tell_flat(host, player);
        }
    }
}

/// A player left: their goggles are up when they come back.
pub fn left(uuid: u128) {
    nv(|s| {
        s.down.remove(&uuid);
        s.drawn.remove(&uuid);
        s.told.remove(&uuid);
    });
}

// ------------------------------------------------------------------------------------------------ the tooltip

/// A battery's charge; on the goggles, what they run on.
pub fn tooltip(stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
    if is_battery(stack) {
        let pct = charge(stack) * 100 / CHARGE;
        let col = if pct > 50 { 0xFF9C_D88C } else if pct > 0 { 0xFFE8_C060 } else { 0xFFE0_6050 };
        lines.push((Text::translate("tooltip.gunworks.charge", vec![Text::literal(format!("{pct}"))]), col));
    } else if crate::keys().is_some_and(|k| k.att_items.first() == Some(&stack.item())) {
        lines.push((Text::translate("tooltip.gunworks.needs_battery", Vec::new()), 0xFFB0_B0B0));
        lines.push((Text::translate("tooltip.gunworks.goggles_key", Vec::new()), 0xFF80_8080));
    }
}
