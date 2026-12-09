//! The gear window on the client, laid out as DayZ's: the player in the middle, the helmet, vest, belt and back
//! down its left with their attachments beside them, the clothes (top, gloves, trousers, boots) down its right, the
//! room of each piece to the right under its name, the back's below, the player's inventory beside it. Slots of
//! places a piece doesn't have stay hidden (the server says which are in use in the window's data slots); empty
//! places show what goes there.

use crate::gear::{self, Wear, SLOTS};
use mod_api::*;
use std::sync::Arc;

pub const WIDTH: f32 = 356.0;
pub const HEIGHT: f32 = 222.0;
const INV: [f32; 2] = [188.0, 140.0];
/// The player's box (x0, y0, x1, y1).
const DOLL: [f32; 4] = [104.0, 14.0, 164.0, 118.0];
/// Where each room starts, its columns, and its name's place.
const ROOMS: [(usize, usize, [f32; 2], usize); 5] = [
    (gear::ROOM_VEST, gear::ROOM_VEST_MAX, [196.0, 18.0], 4),
    (gear::ROOM_BELT, gear::ROOM_BELT_MAX, [276.0, 18.0], 4),
    (gear::ROOM_TOP, gear::ROOM_TOP_MAX, [196.0, 88.0], 4),
    (gear::ROOM_LEGS, gear::ROOM_LEGS_MAX, [276.0, 88.0], 3),
    (gear::ROOM_BACK, gear::ROOM_BACK_MAX, [8.0, 140.0], 9),
];
const ROOM_NAMES: [(&str, &str); 5] = [
    ("gear.gunworks.vest", "Vest"),
    ("gear.gunworks.belt", "Belt"),
    ("gear.gunworks.top", "Top"),
    ("gear.gunworks.legs", "Pants"),
    ("gear.gunworks.back", "Backpack"),
];

/// Where each of the window's slots is (top left, GUI pixels from the window's corner).
pub fn position(slot: usize) -> [f32; 2] {
    const LEFT: f32 = 8.0;
    const RIGHT: f32 = 170.0;
    let row = |i: usize| 18.0 + i as f32 * 22.0;
    match slot {
        s if s == Wear::Head as usize => [LEFT, row(0)],
        s if s == Wear::Vest as usize => [LEFT, row(1)],
        s if s == Wear::Belt as usize => [LEFT, row(2)],
        s if s == Wear::Back as usize => [LEFT, row(3)],
        s if s == Wear::Top as usize => [RIGHT, row(0)],
        s if s == Wear::Hands as usize => [RIGHT, row(1)],
        s if s == Wear::Legs as usize => [RIGHT, row(2)],
        s if s == Wear::Feet as usize => [RIGHT, row(3)],
        gear::ATT_HEAD => [28.0, row(0)],
        s if (gear::ATT_VEST..gear::ATT_VEST + 2).contains(&s) => [28.0 + (s - gear::ATT_VEST) as f32 * 18.0, row(1)],
        s if (gear::ATT_BELT..gear::ATT_BELT + 3).contains(&s) => [28.0 + (s - gear::ATT_BELT) as f32 * 18.0, row(2)],
        gear::HOLSTER_VEST => [66.0, row(1)],
        gear::HOLSTER_BELT => [84.0, row(2)],
        s => {
            let (r0, _, at, cols) = ROOMS.iter().copied().find(|(r0, n, _, _)| (*r0..*r0 + *n).contains(&s)).unwrap_or(ROOMS[4]);
            let i = s.saturating_sub(r0);
            [at[0] + (i % cols) as f32 * 18.0, at[1] + (i / cols) as f32 * 18.0]
        }
    }
}

/// The picture an empty place shows (GUI sprites `gunworks:gear/<name>`).
fn hint(slot: usize) -> Option<&'static str> {
    Some(match slot {
        s if s == Wear::Head as usize => "gear/helmet",
        s if s == Wear::Vest as usize => "gear/vest",
        s if s == Wear::Belt as usize => "gear/belt",
        s if s == Wear::Back as usize => "gear/backpack",
        s if s == Wear::Top as usize => "gear/top",
        s if s == Wear::Legs as usize => "gear/pants",
        s if s == Wear::Hands as usize => "gear/gloves",
        s if s == Wear::Feet as usize => "gear/boots",
        gear::ATT_HEAD => "gear/nvg",
        s if s == gear::ATT_VEST => "gear/pouch",
        s if s == gear::ATT_VEST + 1 || s == gear::ATT_BELT => "gear/holster",
        s if s == gear::ATT_BELT + 1 || s == gear::ATT_BELT + 2 => "gear/pouch",
        gear::HOLSTER_VEST | gear::HOLSTER_BELT => "gear/pistol",
        _ => return None,
    })
}

/// A slot's name for its tooltip when it is empty.
fn slot_name(slot: usize) -> Option<(&'static str, &'static str)> {
    Some(match slot {
        s if s == Wear::Head as usize => ("gear.gunworks.slot.head", "Helmet"),
        s if s == Wear::Vest as usize => ("gear.gunworks.slot.vest", "Vest: plate carrier or chest rig"),
        s if s == Wear::Belt as usize => ("gear.gunworks.slot.belt", "Belt"),
        s if s == Wear::Back as usize => ("gear.gunworks.slot.back", "Backpack"),
        s if s == Wear::Top as usize => ("gear.gunworks.slot.top", "Top: shirt or jacket"),
        s if s == Wear::Legs as usize => ("gear.gunworks.slot.legs", "Pants"),
        s if s == Wear::Hands as usize => ("gear.gunworks.slot.hands", "Gloves"),
        s if s == Wear::Feet as usize => ("gear.gunworks.slot.feet", "Boots"),
        gear::ATT_HEAD => ("gear.gunworks.slot.nvg", "Night vision goggles"),
        s if s == gear::ATT_VEST => ("gear.gunworks.slot.pc_pouches", "Plate carrier pouches"),
        s if s == gear::ATT_VEST + 1 => ("gear.gunworks.slot.pc_holster", "Plate carrier holster"),
        s if s == gear::ATT_BELT => ("gear.gunworks.slot.belt_holster", "Belt holster"),
        s if s == gear::ATT_BELT + 1 || s == gear::ATT_BELT + 2 => ("gear.gunworks.slot.belt_pouch", "Belt pouch"),
        gear::HOLSTER_VEST | gear::HOLSTER_BELT => ("gear.gunworks.slot.pistol", "Pistol"),
        _ => return None,
    })
}

/// A recessed rim `w` wide round the box `inner` (x0, y0, x1, y1), leaving the box itself as it is: vanilla's inset
/// look, dark top and left edges, light bottom and right.
fn rim(draw: &mut dyn DrawContext, inner: [f32; 4], w: f32) {
    let [x0, y0, x1, y1] = inner;
    let (ox, oy, ow, oh) = (x0 - w, y0 - w, x1 - x0 + 2.0 * w, y1 - y0 + 2.0 * w);
    let fill = 0xFFB0_B0B0;
    draw.fill([ox, oy, ow, w], fill);
    draw.fill([ox, y1, ow, w], fill);
    draw.fill([ox, y0, w, y1 - y0], fill);
    draw.fill([x1, y0, w, y1 - y0], fill);
    draw.fill([ox, oy, ow, 1.0], 0xFF8B_8B8B);
    draw.fill([ox, oy, 1.0, oh], 0xFF8B_8B8B);
    draw.fill([ox, oy + oh - 1.0, ow, 1.0], 0xFFF0_F0F0);
    draw.fill([ox + ow - 1.0, oy, 1.0, oh], 0xFFF0_F0F0);
}

fn say(host: &dyn ClientHost, key: &str, english: &str) -> String {
    host.translate(key).filter(|s| s != key).unwrap_or_else(|| english.to_owned())
}

pub fn register(r: &mut dyn Registrar) {
    let factory = |_host: &dyn ClientHost, open: MenuScreenOpen<'_>| -> Option<MenuScreen> {
        if open.backing_slots < SLOTS {
            return None;
        }
        let mut slots: Vec<Option<ScreenSlot>> = (0..open.backing_slots)
            .map(|s| (s < gear::WORN).then(|| ScreenSlot { position: position(s), no_item_icon: hint(s).map(|h| format!("gunworks:{h}")) }))
            .collect();
        slots.truncate(open.backing_slots);
        let layout = MenuScreenLayout {
            width: WIDTH,
            height: HEIGHT,
            slots,
            inventory_y: INV[1],
            inventory_x: INV[0],
            title_label: Some([8.0, 6.0]),
            inventory_label: Some([INV[0], INV[1] - 10.0]),
            ..Default::default()
        };
        let shown = std::sync::Mutex::new(vec![false; SLOTS]);
        Some(
            MenuScreen::new(layout)
                .with_draw(move |host, frame, draw| {
                    // Show the slots in use, hide the others (the server's word, in the data slots).
                    let masks: Vec<i32> = (0..3).map(|i| frame.data.get(i).copied().unwrap_or(0)).collect();
                    let mut shown = shown.lock().unwrap_or_else(|e| e.into_inner());
                    for s in gear::WORN..SLOTS {
                        let on = gear::in_use(&masks, s);
                        if shown[s] != on {
                            let at = on.then(|| position(s));
                            if host.set_screen_slot(crate::gear_server::MENU, s, at).is_ok() {
                                shown[s] = on;
                            }
                        }
                    }
                    let o = frame.origin;
                    // The player, in a dark box, turning towards the pointer as the inventory's does.
                    let d = DOLL;
                    draw.fill([o[0] + d[0] - 1.0, o[1] + d[1] - 1.0, d[2] - d[0] + 2.0, d[3] - d[1] + 2.0], 0xFF37_3737);
                    draw.fill([o[0] + d[0], o[1] + d[1], d[2] - d[0] + 1.0, d[3] - d[1] + 1.0], 0xFFFF_FFFF);
                    draw.fill_gradient([o[0] + d[0], o[1] + d[1], d[2] - d[0], d[3] - d[1]], 0xFF3A_4034, 0xFF1C_2018);
                    if let Some(me) = host.camera_entity() {
                        let rect = [o[0] + d[0], o[1] + d[1], o[0] + d[2], o[1] + d[3]];
                        let view = GuiEntityView::new(rect, 46.0, 0.0625, GuiEntityLook::At([frame.pointer[0] as f32, frame.pointer[1] as f32]));
                        let _ = draw.entity(&GuiEntity::existing(me), view);
                    }
                    // The empty places' pictures (the hidden ones have none).
                    for s in gear::WORN..gear::ROOM_VEST {
                        if shown[s] {
                            if let Some(h) = hint(s) {
                                let p = position(s);
                                let _ = draw.sprite(&format!("gunworks:{h}"), [0.0, 0.0, 16.0, 16.0], [o[0] + p[0], o[1] + p[1], 16.0, 16.0], Some(0xFFFF_FFFF));
                            }
                        }
                    }
                    // Each room on a recessed panel, its name over it, while it has any places.
                    let label = 0xFF40_4040;
                    for ((r0, n, at, _), (key, en)) in ROOMS.iter().zip(ROOM_NAMES) {
                        let used: Vec<[f32; 2]> = (*r0..*r0 + *n).filter(|s| shown[*s]).map(position).collect();
                        if used.is_empty() {
                            continue;
                        }
                        // The slots' own frames cover [at - 1, last + 17]; the panel is the rim round them (the
                        // screen draws them before this, so the panel must leave them be).
                        let x1 = used.iter().map(|p| p[0]).fold(f32::MIN, f32::max) + 17.0;
                        let y1 = used.iter().map(|p| p[1]).fold(f32::MIN, f32::max) + 17.0;
                        rim(draw, [o[0] + at[0] - 1.0, o[1] + at[1] - 1.0, o[0] + x1, o[1] + y1], 3.0);
                        draw.text(&say(host, key, en), [o[0] + at[0], o[1] + at[1] - 12.0], label, false);
                    }
                })
                .with_tooltip(|host, _frame, slot, lines| {
                    let Some(s) = slot.map(|s| s as usize) else { return };
                    if !lines.is_empty() || s >= gear::ROOM_VEST {
                        return;
                    }
                    let Some((key, en)) = slot_name(s) else { return };
                    lines.push((Text::literal(say(host, key, en)), 0xFFB0_B0B0));
                }),
        )
    };
    if let Err(e) = r.register_menu_screen(crate::gear_server::MENU, Arc::new(factory)) {
        crate::debug::note(format!("gear: no screen for the gear window: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_slots_overlap_and_all_fit_the_window() {
        let mut boxes: Vec<[f32; 2]> = (0..SLOTS).map(position).collect();
        // The player's inventory too.
        for r in 0..3 {
            for c in 0..9 {
                boxes.push([INV[0] + c as f32 * 18.0, INV[1] + r as f32 * 18.0]);
            }
        }
        for c in 0..9 {
            boxes.push([INV[0] + c as f32 * 18.0, INV[1] + 58.0]);
        }
        // Nothing over the player's box.
        for (i, a) in boxes.iter().enumerate() {
            let clear = a[0] + 16.0 <= DOLL[0] || a[0] >= DOLL[2] || a[1] + 16.0 <= DOLL[1] || a[1] >= DOLL[3];
            assert!(clear, "slot {i} at {a:?} covers the player");
        }
        for (i, a) in boxes.iter().enumerate() {
            assert!(a[0] >= 0.0 && a[1] >= 0.0 && a[0] + 16.0 <= WIDTH && a[1] + 16.0 <= HEIGHT, "slot {i} at {a:?}");
            for (j, b) in boxes.iter().enumerate().skip(i + 1) {
                let apart = (a[0] - b[0]).abs() >= 18.0 || (a[1] - b[1]).abs() >= 18.0;
                assert!(apart, "slots {i} and {j} overlap: {a:?} {b:?}");
            }
        }
    }
}
