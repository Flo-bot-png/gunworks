//! The weapon panel: beside the inventory while a gun is in hand, as DayZ's "in hands" panel. The gun drawn large,
//! and under it its places: the magazine, the optic, the muzzle, the rail and the chamber.
//!
//! Click a place with what fits it on the cursor and it goes on (what was there comes off onto the cursor); click a
//! filled place with an empty cursor and it comes off onto the cursor; click an empty place with an empty cursor and
//! the best the inventory has goes on (the fullest magazine). Dropping something on the gun's picture, or on the gun's
//! own slot in the hotbar, puts it where it goes. What is on the gun has its place lit green; an empty place shows a
//! faint outline of what goes there. Only the places the gun has are shown. The server does it all: the panel clicks
//! the gun's own slot for it, having told it which place is meant
//! (`server::PANEL_TARGET`). The creative screen keeps its cursor to itself, so there the panel asks the server
//! straight out (fit one new, or from the inventory; take off into the inventory).
use std::sync::Mutex;

use mod_api::*;

use crate::client::{What, client};
use crate::data;
use crate::hud::say;
use crate::server::{PANEL_AUTO, PANEL_CREATIVE, PANEL_DETACH, PANEL_TARGET};
use crate::{Keys, Place, keys};

const W: f32 = 112.0;
const H: f32 = 152.0;
const SLOT: f32 = 18.0;
const GAP: f32 = 3.0;
/// The narrow panel, where the full one has no room: the places in a column, no picture.
const CW: f32 = SLOT + 6.0;

/// The game's own window colours: the light grey face, its white and dark grey rims, a slot's grey.
const FACE: u32 = 0xFF_C6C6C6;
const RIM_LIGHT: u32 = 0xFF_FFFFFF;
const RIM_DARK: u32 = 0xFF_555555;
const SLOT_FILL: u32 = 0xFF_8B8B8B;
const SLOT_DARK: u32 = 0xFF_373737;
const TEXT: u32 = 0xFF_404040;

/// Where the panel is drawn, and whether as the narrow column.
#[derive(Clone, Copy)]
pub struct Area {
    pub rect: [f32; 4],
    compact: bool,
}

/// What a click on the panel asks of the next tick, which has the host to send and click with.
enum Act {
    Send(i32),
    /// Click the held gun's slot (in the player's own inventory menu, or a container's).
    ClickGun { own_inventory: bool },
}

static QUEUE: Mutex<Vec<Act>> = Mutex::new(Vec::new());

fn queue() -> std::sync::MutexGuard<'static, Vec<Act>> {
    QUEUE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The gun in hand: which gun, its stack.
fn held_gun() -> Option<(usize, ItemStack)> {
    client(|c| {
        c.held.as_ref().and_then(|h| match h.what {
            What::Gun(gi, _) => Some((gi, h.stack.clone())),
            What::Mag(..) => None,
        })
    })
}

/// The places gun `gun` has, in `Place::ALL` order: a gun loaded straight in shows its rounds (a revolver's
/// cylinder, the barrels, a fixed magazine) in the magazine's place.
fn places(gun: usize) -> Vec<Place> {
    Place::ALL.iter().copied().filter(|&p| crate::gun_takes(gun, p)).collect()
}

/// Where the panel is, on the screens it shows on, while a gun is in hand: left of the inventory's window, as close as
/// it fits (the creative window is wider, so at a small GUI the room beside it is just the panel's width). Where even
/// that is too little, the narrow column; and where that doesn't fit either, the column at the screen's edge.
pub fn area(screen: &ScreenView<'_>) -> Option<Area> {
    if !matches!(screen.id, "inventory" | "creative") {
        return None;
    }
    let (gi, _) = held_gun()?;
    let n = places(gi).len() as f32;
    let ch = n * SLOT + (n - 1.0).max(0.0) * GAP + 6.0;
    let [x, y, _, _] = screen.rect;
    let room = x - 1.0;
    let (rect, compact) = if room >= W + 1.0 {
        let gap = (room - W).min(4.0);
        ([(x - W - gap).floor(), y, W, H], false)
    } else if room >= CW + 1.0 {
        let gap = (room - CW).min(4.0);
        ([(x - CW - gap).floor(), y, CW, ch], true)
    } else {
        ([1.0, y, CW, ch], true)
    };
    Some(Area { rect, compact })
}

/// The boxes of `n` places (those of `places`, in order), and the picture's (none in the narrow column).
fn layout(a: Area, n: usize) -> (Vec<[f32; 4]>, Option<[f32; 4]>) {
    let [x, y, w, _] = a.rect;
    if a.compact {
        let slots = (0..n).map(|i| [x + 3.0, y + 3.0 + i as f32 * (SLOT + GAP), SLOT, SLOT]).collect();
        return (slots, None);
    }
    let row = n as f32 * SLOT + (n as f32 - 1.0).max(0.0) * GAP;
    let x0 = x + ((w - row) / 2.0).floor();
    let slots = (0..n).map(|i| [x0 + i as f32 * (SLOT + GAP), y + 116.0, SLOT, SLOT]).collect();
    (slots, Some([x + 8.0, y + 16.0, 96.0, 96.0]))
}

fn inside(b: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= b[0] && p[0] < b[0] + b[2] && p[1] >= b[1] && p[1] < b[1] + b[3]
}

/// Loaded straight in, round by round: no magazine to change.
fn internal(gun: usize) -> bool {
    crate::guns::GUNS[gun].cylinder > 0
}

/// Which place on the gun a stack goes to (only those it has; a revolver's rounds go in its cylinder, in the
/// magazine's place).
fn place_of(k: &Keys, gun: usize, stack: &ItemStack) -> Option<Place> {
    let item = stack.item();
    let g = &k.guns[gun];
    let place = if crate::magazine_index(stack).is_some_and(|m| crate::takes(gun, m)) {
        Place::Magazine
    } else if item == g.ammo {
        if internal(gun) { Place::Magazine } else { Place::Chamber }
    } else if let Some(o) = k.optics.iter().position(|o| *o == item) {
        if !crate::guns::takes_optic(gun, o) {
            return None;
        }
        Place::Optic
    } else if item == k.muzzle_item(gun) {
        Place::Muzzle
    } else if item == k.rail_item(gun) {
        Place::Rail
    } else {
        return None;
    };
    crate::gun_takes(gun, place).then_some(place)
}

/// What a place shows: the stack in it, or the outline of what would go there (dimmed), and whether it holds one.
fn shown(k: &Keys, gun: usize, stack: &ItemStack, place: Place) -> (ItemStack, bool) {
    let state = data::gun_state(stack);
    let kit = data::kit(stack);
    let g = &k.guns[gun];
    // The cylinder, the barrels, a fixed magazine: their rounds, in the magazine's place.
    if internal(gun) && place == Place::Magazine {
        let gn = crate::guns::GUNS[gun];
        let loose = state.mag.unwrap_or(0) > 0 || (!gn.action.chambers() && data::internal_rounds(gn, state) > 0);
        return (ItemStack::of(g.ammo), loose);
    }
    match place {
        Place::Magazine => match state.mag {
            // A coupled magazine with both its halves, the one that feeds in front.
            Some(_) => {
                let (total, front) = state.removed().unwrap_or_default();
                let mag = data::with_mag_rounds(&ItemStack::of(k.mags[state.kind].item), total);
                let coupled = crate::guns::MAGAZINES[state.kind].coupled;
                (if coupled { data::with_mag_front(&mag, front) } else { mag }, true)
            }
            None => (ItemStack::of(k.mags[crate::guns::GUNS[gun].magazines[0]].item), false),
        },
        // The optic fitted; or, faint, the first one the gun takes.
        Place::Optic => match kit.optic_index() {
            Some(i) => (ItemStack::of(k.optics[i]), true),
            None => {
                let first = (0..crate::guns::OPTICS.len()).find(|o| crate::guns::takes_optic(gun, *o)).unwrap_or(0);
                (ItemStack::of(k.optics[first]), false)
            }
        },
        Place::Muzzle => (ItemStack::of(k.muzzle_item(gun)), kit.muzzle),
        Place::Rail => (ItemStack::of(k.rail_item(gun)), kit.laser),
        Place::Chamber => (ItemStack::of(g.ammo), state.chamber),
    }
}

fn place_key(gun: usize, place: Place) -> &'static str {
    match place {
        Place::Magazine if crate::guns::GUNS[gun].action == crate::guns::Action::Revolver => "panel.gunworks.cylinder",
        Place::Magazine if crate::guns::GUNS[gun].action == crate::guns::Action::Break => "panel.gunworks.barrels",
        Place::Magazine if internal(gun) => "panel.gunworks.fixed_magazine",
        Place::Magazine => "panel.gunworks.magazine",
        Place::Optic => "panel.gunworks.optic",
        Place::Muzzle => "panel.gunworks.muzzle",
        Place::Rail => "panel.gunworks.rail",
        Place::Chamber => "panel.gunworks.chamber",
    }
}

fn frame(d: &mut dyn DrawContext, b: [f32; 4], fill: u32, light: u32, dark: u32) {
    let [x, y, w, h] = b;
    d.fill(b, fill);
    d.fill([x, y, w, 1.0], dark);
    d.fill([x, y, 1.0, h], dark);
    d.fill([x, y + h - 1.0, w, 1.0], light);
    d.fill([x + w - 1.0, y, 1.0, h], light);
}

pub fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, screen: &ScreenView<'_>) {
    let Some(a) = area(screen) else { return };
    let (Some(k), Some((gi, gun))) = (keys(), held_gun()) else { return };
    let r = a.rect;
    let [x, y, w, h] = r;
    // The panel: light grey as the game's windows, white at the top left and dark grey at the bottom right.
    frame(d, r, FACE, RIM_DARK, RIM_LIGHT);
    let here = places(gi);
    let (slots, pic) = layout(a, here.len());
    if let Some(pic) = pic {
        d.text(&say(host, crate::guns::GUNS[gi].name), [x + 5.0, y + 5.0], TEXT, false);
        // The picture's ground: near white, sunk in as a slot is, so the dark guns stand out.
        frame(d, pic, 0xFF_E9E9E6, RIM_LIGHT, SLOT_DARK);
        d.item_stack(&data::drawn_big(&gun), [pic[0], pic[1]], pic[2]);
        if inside(pic, screen.mouse) {
            d.fill([pic[0] + 1.0, pic[1] + 1.0, pic[2] - 2.0, pic[3] - 2.0], 0x20_FFFFFF);
        }
    }
    for (b, place) in slots.iter().zip(&here) {
        let b = *b;
        let (stack, filled) = shown(k, gi, &gun, *place);
        if filled {
            // On the gun: the place lit green, the part as it is.
            frame(d, b, 0xFF_9FCF9F, 0xFF_E6FFE6, 0xFF_2E6B3A);
            d.item_stack(&stack, [b[0] + 1.0, b[1] + 1.0], 16.0);
        } else {
            // Not on it: a slot with a faint outline of what goes there.
            frame(d, b, SLOT_FILL, RIM_LIGHT, SLOT_DARK);
            d.item_stack(&stack, [b[0] + 1.0, b[1] + 1.0], 16.0);
            d.fill([b[0] + 1.0, b[1] + 1.0, 16.0, 16.0], 0xC0_8B8B8B);
        }
        if inside(b, screen.mouse) {
            d.fill([b[0] + 1.0, b[1] + 1.0, 16.0, 16.0], 0x80_FFFFFF);
        }
    }
    if a.compact {
        return;
    }
    // What is in it, in a line.
    let state = data::gun_state(&gun);
    let line = if internal(gi) {
        let gn = crate::guns::GUNS[gi];
        let in_mag = if gn.action.chambers() { state.mag.unwrap_or(0) } else { data::internal_rounds(gn, state) };
        let mut line = format!("{in_mag}/{}", gn.cylinder);
        if gn.action.chambers() && state.chamber {
            line.push_str(" +1");
        }
        line
    } else {
        let cap = data::feed_capacity(state.kind);
        let mut line = match state.mag {
            Some(n) if crate::guns::MAGAZINES[state.kind].coupled => format!("{n}/{cap} | {}", state.other),
            Some(n) => format!("{n}/{cap}"),
            None => "–".to_owned(),
        };
        if state.chamber {
            line.push_str(" +1");
        }
        line
    };
    let lw = d.text_width(&line);
    d.text(&line, [x + (w - lw) / 2.0, y + h - 13.0], TEXT, false);
}

/// The tooltip of the place under the pointer, over everything the screen drew.
pub fn tooltip(host: &dyn ClientHost, d: &mut dyn DrawContext, screen: &ScreenView<'_>) {
    let Some(a) = area(screen) else { return };
    let (Some(k), Some((gi, gun))) = (keys(), held_gun()) else { return };
    let carrying = carried(host).is_some();
    if carrying || !inside(a.rect, screen.mouse) {
        return;
    }
    let here = places(gi);
    let (slots, _) = layout(a, here.len());
    let Some(i) = slots.iter().position(|b| inside(*b, screen.mouse)) else { return };
    let place = here[i];
    let (_, filled) = shown(k, gi, &gun, place);
    let state = data::gun_state(&gun);
    let mut head = say(host, place_key(gi, place));
    match place {
        Place::Magazine if internal(gi) => {
            let gn = crate::guns::GUNS[gi];
            let n = if gn.action.chambers() { state.mag.unwrap_or(0) } else { data::internal_rounds(gn, state) };
            head = format!("{head}: {}", say(host, "panel.gunworks.rounds").replace("%s", &n.to_string()));
        }
        Place::Magazine => {
            if let Some(n) = state.mag {
                head = format!("{head}: {}", say(host, "panel.gunworks.rounds").replace("%s", &n.to_string()));
            }
        }
        Place::Chamber if filled => head = format!("{head}: {}", say(host, "panel.gunworks.chambered")),
        _ => {}
    }
    if !filled {
        head = format!("{head} ({})", say(host, "panel.gunworks.empty"));
    }
    let _ = d.gui_tooltip(&[Text::literal(head)], screen.mouse);
}

/// The stack on the cursor, as the client sees it.
fn carried(host: &dyn ClientHost) -> Option<ItemStack> {
    let h: &dyn Host = host;
    host.local_player()?.container_menu(h)?.carried(h)?
}

/// A press on the panel: true when it was on it (the screen then does nothing with it).
pub fn click(host: &dyn ClientHost, screen: &ScreenView<'_>, button: i32) -> bool {
    if creative_drop(host, screen, button) {
        return true;
    }
    let Some(a) = area(screen) else { return false };
    if !inside(a.rect, screen.mouse) {
        return false;
    }
    let (Some(k), Some((gi, gun))) = (keys(), held_gun()) else { return true };
    if button != 0 && button != 1 {
        return true;
    }
    let here = places(gi);
    let (slots, pic) = layout(a, here.len());
    let on_cursor = carried(host);
    let fitting = on_cursor.as_ref().and_then(|c| place_of(k, gi, c));
    let place = match slots.iter().position(|b| inside(*b, screen.mouse)) {
        Some(i) => here[i],
        None if pic.is_some_and(|p| inside(p, screen.mouse)) => match fitting {
            Some(p) => p,
            None => return true,
        },
        None => return true,
    };
    let (_, filled) = shown(k, gi, &gun, place);
    let fits = fitting == Some(place);
    let p = place as i32;
    let mut q = queue();
    if screen.id == "creative" {
        if fits {
            q.push(Act::Send(creative_code(place, on_cursor.as_ref())));
        } else if on_cursor.is_none() {
            q.push(Act::Send(if filled { PANEL_DETACH + p } else { PANEL_AUTO + p }));
        }
    } else if fits || (filled && on_cursor.is_none()) {
        q.push(Act::Send(PANEL_TARGET + p));
        q.push(Act::ClickGun { own_inventory: screen.menu.is_none() });
    } else if on_cursor.is_none() {
        q.push(Act::Send(PANEL_AUTO + p));
    }
    true
}

/// In the creative screen, something that fits dropped on the gun in hand, in its hotbar slot: it goes on (the server
/// fits one, as creative gives; what stays on the cursor is not dropped in the world when the screen closes). The
/// creative screen sees no clicks of the server's, so the slot is found here, where vanilla's creative window has
/// the hotbar: 9 + 18 a slot across, 112 down. True when it took the click.
fn creative_drop(host: &dyn ClientHost, screen: &ScreenView<'_>, button: i32) -> bool {
    if screen.id != "creative" || (button != 0 && button != 1) {
        return false;
    }
    let Some(k) = keys() else { return false };
    let Some((gi, selected)) = client(|c| {
        c.held.as_ref().and_then(|h| match h.what {
            What::Gun(gi, _) => Some((gi, h.slot)),
            What::Mag(..) => None,
        })
    }) else {
        return false;
    };
    let [x, y, _, _] = screen.rect;
    let slot = [x + 9.0 + selected as f32 * 18.0, y + 112.0, 16.0, 16.0];
    if !inside(slot, screen.mouse) {
        return false;
    }
    let Some(on_cursor) = carried(host) else { return false };
    let Some(place) = place_of(k, gi, &on_cursor) else { return false };
    queue().push(Act::Send(creative_code(place, Some(&on_cursor))));
    crate::debug::note(format!("panel: creative drop of {place:?} on the gun in hotbar slot {selected}"));
    true
}

/// The creative fit of what is on the cursor: `PANEL_CREATIVE + kind * 1000 + place * 100 + rounds`, the kind and
/// rounds those of a magazine.
fn creative_code(place: Place, on_cursor: Option<&ItemStack>) -> i32 {
    let (kind, rounds) = match on_cursor {
        Some(mag) if place == Place::Magazine => (crate::magazine_index(mag).unwrap_or(0), data::mag_rounds(mag)),
        // An optic: which one, by its place in `OPTICS`.
        Some(optic) if place == Place::Optic => (
            keys().and_then(|k| k.optics.iter().position(|o| *o == optic.item())).unwrap_or(0),
            0,
        ),
        _ => (0, 0),
    };
    PANEL_CREATIVE + kind as i32 * 1000 + place as i32 * 100 + rounds.clamp(0, 99)
}

/// Sends what the panel's clicks asked, and clicks the gun's slot for them.
pub fn tick(host: &mut dyn ClientHost) {
    let acts: Vec<Act> = std::mem::take(&mut *queue());
    for act in acts {
        match act {
            Act::Send(code) => {
                if let Some(token) = crate::ACTION.get() {
                    let _ = token.send(host, &code);
                }
            }
            Act::ClickGun { own_inventory } => {
                let Some(slot) = gun_slot(host, own_inventory) else { continue };
                let h: &dyn Host = host;
                if let Some(menu) = host.local_player().and_then(|p| p.container_menu(h)) {
                    let _ = menu.click(host, &[MenuClick::Pickup { slot: Some(slot), button: MouseButton::Left }]);
                }
            }
        }
    }
}

/// The menu slot of the gun in hand: the hotbar's place in the player's own inventory menu (36 on), or at the end of
/// a container's menu; checked to hold the gun.
fn gun_slot(host: &dyn ClientHost, own_inventory: bool) -> Option<usize> {
    let h: &dyn Host = host;
    let player = host.local_player()?;
    let selected = player.selected_slot(h)?;
    let menu = player.container_menu(h)?;
    let slot = if own_inventory { 36 + selected } else { menu.slot_count(h)?.checked_sub(9)? + selected };
    let stack = menu.slot(h, slot)??;
    crate::gun_index(&stack).map(|_| slot)
}
