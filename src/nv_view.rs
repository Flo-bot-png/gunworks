//! The night-vision view on the client: behind the goggles (down and powered) the world green and grainy, seen
//! through the two tubes; through a night scope, the grain in its glass. The server gives the night vision itself
//! (the game's effect); this only paints over it.

use mod_api::*;
use std::sync::Mutex;

#[derive(Default, Clone, Copy)]
struct View {
    /// The goggles are down over the local player's eyes, with power (the night vision is on).
    goggles: bool,
    /// The night vision is on (from goggles or a scope).
    powered: bool,
    frame: u32,
}

static VIEW: Mutex<View> = Mutex::new(View { goggles: false, powered: false, frame: 0 });

fn view() -> View {
    *VIEW.lock().unwrap_or_else(|e| e.into_inner())
}

/// Each client tick: whether the goggles are down (the local player's look says so) and powered.
pub fn tick(host: &mut dyn ClientHost) {
    let Some(k) = crate::keys() else { return };
    let Some(me) = host.local_player() else { return };
    let down = k
        .gear_look
        .get_existing(host, Holder::Player(me.uuid()), |c| c.and_then(|c| crate::data::int(c, "nvg")))
        .ok()
        .flatten()
        .unwrap_or(0)
        != 0;
    let powered = host
        .living(me.entity())
        .and_then(|l| l.effect(&*host, k.night_vision))
        .is_some_and(|e| e.duration <= crate::nv::NIGHT_TICKS);
    // Seen from outside (F5), the goggles' view would only hide the player.
    let first_person = host.camera_type().is_first_person();
    let mut v = VIEW.lock().unwrap_or_else(|e| e.into_inner());
    v.goggles = down && powered && first_person;
    v.powered = powered;
}

/// A cheap hash for the grain's jumps.
fn hash(n: u32) -> u32 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^ (x >> 12)
}

/// The grain over a rectangle: the noise sprite in tiles, jumping each frame.
fn grain(draw: &mut dyn DrawContext, rect: [f32; 4], frame: u32, alpha: u32) {
    let tile = 96.0;
    let h = hash(frame);
    let (ox, oy) = ((h & 0xFF) as f32 / 255.0 * tile, ((h >> 8) & 0xFF) as f32 / 255.0 * tile);
    let mut y = rect[1] - oy;
    while y < rect[1] + rect[3] {
        let mut x = rect[0] - ox;
        while x < rect[0] + rect[2] {
            let _ = draw.sprite("gunworks:nv_grain", [0.0, 0.0, 128.0, 128.0], [x, y, tile, tile], Some((alpha << 24) | 0x00FF_FFFF));
            x += tile;
        }
        y += tile;
    }
}

/// Over the whole screen, before anything else of the HUD: the goggles' view. Returns whether it drew.
pub fn draw_goggles(draw: &mut dyn DrawContext) -> bool {
    let mut v = VIEW.lock().unwrap_or_else(|e| e.into_inner());
    v.frame = v.frame.wrapping_add(1);
    let v = *v;
    if !v.goggles {
        return false;
    }
    let [w, h] = draw.size();
    // The phosphor's green, a flicker of brightness, the grain, then the tubes' round edge.
    let flicker = (hash(v.frame / 3) & 0x0F) as u32;
    draw.fill([0.0, 0.0, w, h], ((0x48 + flicker) << 24) | 0x0024_E040);
    grain(draw, [0.0, 0.0, w, h], v.frame, 0x70);
    let _ = draw.sprite("gunworks:nv_tubes", [0.0, 0.0, 512.0, 256.0], [0.0, 0.0, w, h], None);
    true
}

/// Inside a night scope's glass (a square of side `side` at `x0`): the grain.
pub fn draw_scope_grain(draw: &mut dyn DrawContext, x0: f32, side: f32) {
    let v = view();
    if v.powered {
        grain(draw, [x0, 0.0, side, side], v.frame, 0x55);
    }
}
