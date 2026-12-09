//! The client's half: the trigger, the sights and the keys, what the hand shows and the HUD reads.
//!
//! The client fires at once (the shot's kick, slide, flash and casing are drawn before the server answers) from the
//! state it last saw on the stack less the shots it has sent since, and tells the server. Reloads are started by the
//! server's word, which knows whether a loaded magazine is there.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::*;
use crate::compat::ClipCompat;

use crate::compat::{InputCompat, InventoryCompat};
use crate::data::{self, GunState};
use crate::guns::{Action, CYLINDER_LOAD_TICKS, CYLINDER_UNLOAD_TICKS, FireMode, GUNS, MAGAZINES};
use crate::server::{
    CHAMBER, FIRE_AIMED, FIRE_HIP, LASER_OFF, LASER_ON, LOAD, LOAD_STOP, RELOAD, ReloadKind, SELECT_AUTO,
    SELECT_BURST, SELECT_SEMI, UNLOAD, ZERO_DOWN, ZERO_UP,
};
use crate::{
    Event, KEY_FIRE_MODE, KEY_INSPECT, KEY_LASER, KEY_RELOAD, KEY_ZERO_DOWN, KEY_ZERO_UP, MOD_ID, Place, keys,
};

/// How far the laser's dot is seen (blocks).
const LASER_RANGE: f64 = 64.0;

/// What the hand holds: a gun (which, its state), or a magazine (which, in `guns::MAGAZINES`, and its rounds).
#[derive(Clone)]
#[allow(dead_code)]
pub enum What {
    Gun(usize, GunState),
    Mag(usize, i32),
}

#[derive(Clone)]
#[allow(dead_code)]
pub struct Held {
    pub slot: u32,
    pub stack: ItemStack,
    pub what: What,
}

#[derive(Clone, Copy)]
pub struct Shot {
    pub at: f32,
    pub yaw: f32,
    pub roll: f32,
    pub locks: bool,
}

/// How long R is held before it means a magazine change rather than racking the slide (ticks).
const HOLD: u64 = 6;
/// How long the fire selector's setting shows (ticks).
pub const MODE_NOTE: f32 = 30.0;
/// Iron sights and red dots: no magnification (an eye doesn't zoom); the wheel zeroes them, as at a fixed scope.
pub const SIGHT_ZOOM: [f32; 1] = [1.0];

/// How many shots took a gun from one state to the next: the rounds it had less those it has, both with the same
/// magazine in (a reload, a rack or a new magazine is not a shot: `None`).
fn shots_between(before: GunState, after: GunState) -> Option<i32> {
    if before.kind != after.kind || before.mag.is_some() != after.mag.is_some() {
        return None;
    }
    let rounds = |s: GunState| s.mag.unwrap_or(0) + s.chamber as i32;
    let n = rounds(before) - rounds(after);
    (n >= 0).then_some(n)
}

/// A revolver's cylinder spun by hand (a tap of R): each flick adds speed (degrees a tick), up to a most; it runs
/// down by itself and, slow enough, eases to a stop a whole turn on, where it was (the rounds where they were).
const SPIN_KICK: f32 = 30.0;
const SPIN_MAX: f32 = 45.0;
const SPIN_DRAG: f32 = 0.92;
const SPIN_SETTLE: f32 = 22.0;
/// Ticks the cylinder takes to turn to the next chamber.
const CYLINDER_TURN: f32 = 3.0;

#[derive(Clone, Copy)]
pub struct Casing {
    /// When it leaves the port (may be a little ahead, for a round racked out).
    pub at: f32,
    /// A live round rather than a spent case.
    pub live: bool,
    /// Where it left the port and how it flies (view space, blocks a tick), once a frame has placed it.
    pub from: Option<([f32; 3], [f32; 3])>,
    pub spin: [f32; 3],
}

/// The right hand loading (or unloading) the magazine held in the left, round by round, in step with the server:
/// each cycle ends with a round pressed in (or pushed out), and starts again when the server's count changes.
#[derive(Clone, Copy)]
pub struct LoadAnim {
    /// When this cycle started (client ticks).
    pub origin: f32,
    /// The first cycle starts with the hand at rest; later ones from the round just pressed in.
    pub first: bool,
    pub unload: bool,
}

/// Loading stopped: the hand going back to rest from where the cycle had it.
#[derive(Clone, Copy)]
pub struct LoadEnd {
    pub at: f32,
    pub phase: f32,
    pub first: bool,
    pub unload: bool,
}

/// Rounds dropped on a magazine in the inventory going in, one by one, in the hands (whatever was in them is put
/// away meanwhile): which magazine (its inventory slot and kind), its rounds as last seen, the hands' cycle (in step
/// with the server's rounds), since when, and when a round last went in.
#[derive(Clone, Copy)]
pub struct InvLoad {
    pub slot: u32,
    pub mag: usize,
    pub rounds: i32,
    pub anim: LoadAnim,
    pub since: f32,
    pub bump: f32,
}

/// A press of the middle mouse button since the last tick, told by the input hooks (the button itself, or whatever
/// the pick-block mapping is bound to).
static MIDDLE: AtomicBool = AtomicBool::new(false);
/// The keys of the last tick, for the diagnostics.
static INPUT_BITS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn middle_pressed() {
    MIDDLE.store(true, Ordering::Relaxed);
}

/// The trigger is locked from the moment play stops (the game paused, a screen opened) until the button has been let
/// go in the game: the click on "Back to Game" closes the menu with the button still down, and that is not a shot.
/// Locked at the start too, for the click that opened the world.
static TRIGGER_LOCKED: AtomicBool = AtomicBool::new(true);
/// The right button went down on something it uses (a door, a chest, a villager...): it does that, and doesn't aim
/// until it is let go.
pub static USE_ON_THING: AtomicBool = AtomicBool::new(false);

/// The game is paused, so no client tick runs: the trigger waits to be let go before it fires again.
pub fn paused() {
    TRIGGER_LOCKED.store(true, Ordering::Relaxed);
}

/// What a magazine check found: shown from `from` to `to` (client ticks).
#[derive(Clone, Copy)]
pub struct Readout {
    pub from: f32,
    pub to: f32,
    pub mag: Option<i32>,
    pub chamber: bool,
    /// A magazine looked at in the hand (no chamber to speak of).
    pub loose: bool,
    /// A revolver's cylinder looked at.
    pub cylinder: bool,
    /// A coupled magazine's two halves: the one that feeds, and the other.
    pub halves: Option<(i32, i32)>,
}

#[derive(Default)]
pub struct Client {
    pub tick: u64,
    pub held: Option<Held>,
    held_id: Option<(u32, bool)>,
    pub equip_at: f32,
    /// The player's spare magazines for the held gun (count, rounds in them) and loose rounds.
    pub spare_mags: u32,
    pub spare_rounds: i32,
    pub ammo: u32,
    pub creative: bool,
    /// The magazine a reload would put in (the fullest the gun takes, as the server picks it), and the one the reload
    /// under way is putting in.
    pub next_mag: Option<usize>,
    pub reload_mag: Option<usize>,
    /// Something put on the gun or taken off it in the inventory, the hands doing it in the background: where, on
    /// or off, since when, and the magazine that was in (for one taken out).
    pub attach: Option<(Place, bool, f32, usize)>,
    /// The gun last seen in the hand, and when.
    pub last_gun: Option<(Held, f32)>,
    /// The reload under way flips a coupled magazine over (the same one goes back in, shifted across).
    pub reload_flip: bool,
    /// A revolver's cylinder: when it swung out (it is out while R is held, being loaded), or when it swung shut.
    cyl_open_at: Option<f32>,
    cyl_close_at: Option<f32>,
    /// The left hand loading (or unloading) the cylinder round by round, as a magazine's are, and its stopping.
    pub cyl_load: Option<LoadAnim>,
    pub cyl_end: Option<LoadEnd>,
    prev_cyl: Option<i32>,
    /// The cylinder's turn as shown (degrees): from, to, and since when (it turns to the next chamber in a few ticks).
    cyl_turn: (f32, f32, f32),
    /// The cylinder spinning freely (its angle and speed), or easing to a stop (from, since, how far, how long).
    spin_angle: f32,
    spin_vel: f32,
    spin_settle: Option<(f32, f32, f32, f32)>,

    trigger_was: bool,
    r_was: bool,
    r_start: Option<u64>,
    r_held: bool,
    middle_was: bool,
    loading_sent: bool,
    /// Loading by hand into a gun that opens (a revolver, a break action) goes on until the round now on its way is
    /// in, then stops: R tapped (one round), or let go mid-round (the hand finishes it rather than snatching it back).
    load_once: bool,
    /// The tick the next shot may go (a fraction keeps automatic fire's rhythm).
    next_shot: f32,
    /// The fire selector as last set here, until the stack shows it; and when it was set, to what (for the HUD).
    mode_pending: Option<FireMode>,
    pub mode_note: Option<(f32, FireMode)>,
    /// Rounds still to go in the burst the trigger started.
    burst_left: u32,
    /// When a bolt or pump gun last fired: the rack that follows throws out its spent case (a rack of an empty
    /// chamber throws none).
    manual_shot_at: Option<f32>,
    /// The zero as last set here (metres), until the stack shows it; the zero the gun in hand shoots at; and when it
    /// was last changed (for the HUD).
    zero_pending: Option<i32>,
    pub zero_now: Option<i32>,
    pub zero_note: Option<f32>,
    /// Shots sent that the stack doesn't show yet, and the state it showed.
    pending: i32,
    seen: Option<GunState>,
    /// The striker has fallen on an empty chamber: the trigger is dead until the slide is worked.
    dead_trigger: bool,

    pub aim: f32,
    pub aim_prev: f32,
    pub sprint: f32,
    pub sprint_prev: f32,
    pub trigger: f32,
    pub trigger_prev: f32,
    pub shots: Vec<Shot>,
    pub reload: Option<(ReloadKind, f32)>,
    pub inspect: Option<f32>,
    /// A magazine check under way (middle mouse), and what it shows.
    pub check: Option<f32>,
    pub readout: Option<Readout>,
    pub casings: Vec<Casing>,
    /// When a held magazine's rounds last changed (loading), and what it held.
    pub load_bump: f32,
    pub load_anim: Option<LoadAnim>,
    pub load_end: Option<LoadEnd>,
    prev_rounds: Option<i32>,
    pub inv_load: Option<InvLoad>,
    pub bloom: f32,
    last_shot: f32,
    seed: u64,
    /// The world's field of view this frame (degrees), for the laser's dot drawn in the hand pass.
    pub fov: f32,
    /// The laser switched off (it starts on), and how far its dot is (blocks), when it falls on something.
    pub laser_off: bool,
    /// A variable scope's magnification (a place in its optic's `zoom`), and whether the server was told the eye is
    /// at a night-vision scope.
    pub scope_level: usize,
    pub scope_turned: u64,
    /// Wheel notches turned into zeroing steps (Shift + wheel while aiming, or the wheel at a fixed scope), and
    /// when the magnification was last turned (for its note on the HUD).
    pub wheel_zero: i32,
    pub zoom_note: Option<f32>,
    pub night_sent: bool,
    pub laser_dist: Option<f32>,
    /// The body's effect on the gun, this tick and the last (drawn between them).
    pub motion: crate::anim::Motion,
    pub motion_prev: crate::anim::Motion,
    last_rot: Option<[f32; 2]>,
    /// The view kicked by shots since the last tick: not a turn of the look, the gun doesn't lag behind it.
    kicked: [f32; 2],
    last_eye: Option<[f64; 3]>,
}

static CLIENT: Mutex<Option<Client>> = Mutex::new(None);

pub fn client<T>(f: impl FnOnce(&mut Client) -> T) -> T {
    let mut guard = CLIENT.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Client::default))
}

pub fn reset() {
    *CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn random(seed: &mut u64) -> f32 {
    if *seed == 0 {
        *seed = 0x2545_F491_4F6C_DD1D;
    }
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    ((*seed >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
}

fn approach(v: f32, target: f32, rate: f32) -> f32 {
    v + (target - v) * rate
}

/// What one tick asks of the host.
enum Act {
    Send(i32),
    Kick(f32, f32),
    /// A sound for this player alone: its event, volume, pitch, and ticks to wait.
    Sound(&'static str, f32, f32, u32),
}

/// The keys and buttons, as one tick reads them.
#[derive(Clone, Copy)]
struct Input {
    trigger: bool,
    aim: bool,
    middle: bool,
    r: bool,
    sneak: bool,
    inspect: bool,
    laser: bool,
    /// The fire selector key was pressed.
    mode: bool,
    /// The zeroing turned a step farther (+1) or nearer (-1).
    zero: i32,
    /// A screen is open (the inventory): what changes on the gun now was put on or taken off by hand.
    screen: bool,
}

/// What the tick reads of the world.
struct Seen {
    held: Option<Held>,
    spare_mags: u32,
    spare_rounds: i32,
    ammo: u32,
    next_mag: Option<usize>,
    /// The first magazine in the inventory with rounds still to go in: its slot, kind and rounds.
    inv_mag: Option<(u32, usize, i32)>,
    creative: bool,
    speed: f64,
    on_ground: bool,
    vel: [f64; 3],
    rot: Option<[f32; 2]>,
    eye: Option<[f64; 3]>,
}

fn look(host: &dyn ClientHost) -> Seen {
    let h: &dyn Host = host;
    let mut seen = Seen {
        held: None,
        spare_mags: 0,
        spare_rounds: 0,
        ammo: 0,
        next_mag: None,
        inv_mag: None,
        creative: false,
        speed: 0.0,
        on_ground: true,
        vel: [0.0; 3],
        rot: None,
        eye: None,
    };
    let (Some(player), Some(k)) = (host.local_player(), keys()) else { return seen };
    seen.creative = player.is_creative(h).unwrap_or(false);
    let entity = player.entity();
    seen.speed = entity.delta_movement(h).map(|v| v[0].hypot(v[2])).unwrap_or(0.0);
    seen.on_ground = entity.on_ground(h).unwrap_or(true);
    seen.vel = entity.delta_movement(h).unwrap_or([0.0; 3]);
    seen.rot = entity.rotation(h);
    seen.eye = entity.eye_position(h);
    let Some(selected) = player.selected_slot(h) else { return seen };
    let slots = player.inventory_slots(h).unwrap_or_default();
    seen.inv_mag = slots
        .iter()
        .filter_map(|(slot, stack)| {
            let mi = crate::magazine_index(stack)?;
            (data::mag_pending(stack) > 0).then_some((*slot, mi, data::mag_rounds(stack)))
        })
        .min_by_key(|(slot, _, _)| *slot);
    // What the item in hand is fed from: a gun its magazines and rounds, a magazine its rounds.
    let mut feeds: Option<(&'static [usize], ItemKey)> = None;
    for (slot, stack) in &slots {
        if *slot != selected as u32 {
            continue;
        }
        if let Some(gi) = crate::gun_index(stack) {
            seen.held = Some(Held { slot: *slot, stack: stack.clone(), what: What::Gun(gi, data::gun_state(stack)) });
            feeds = Some((GUNS[gi].magazines, k.guns[gi].ammo));
        } else if let Some(mi) = crate::magazine_index(stack) {
            seen.held = Some(Held { slot: *slot, stack: stack.clone(), what: What::Mag(mi, data::mag_rounds(stack)) });
            let none: &'static [usize] = &[];
            feeds = Some((none, k.mags[mi].ammo));
        }
    }
    if let Some((mags, ammo)) = feeds {
        let mut best: Option<(i32, i64, usize)> = None;
        for (slot, stack) in &slots {
            if *slot >= 36 || *slot == selected as u32 {
                continue;
            }
            if let Some(mi) = crate::magazine_index(stack).filter(|mi| mags.contains(mi)) {
                let rounds = data::mag_total(stack, MAGAZINES[mi].capacity);
                seen.spare_mags += 1;
                seen.spare_rounds += rounds;
                if rounds > 0 && best.is_none_or(|(n, s, _)| (rounds, -(*slot as i64)) > (n, s)) {
                    best = Some((rounds, -(*slot as i64), mi));
                }
            } else if stack.item() == ammo {
                seen.ammo += stack.count();
            }
        }
        seen.next_mag = best.map(|(_, _, mi)| mi);
    }
    seen
}

/// The camera that was on when aiming through a scope took the view into it (F5 is no way to look through one).
static SCOPE_CAMERA: Mutex<Option<CameraType>> = Mutex::new(None);

/// Aiming a gun with a magnified scope in third person: the view goes to the scope (first person), and back to the
/// third person it was when the aim is let go.
fn scope_camera(host: &dyn ClientHost, aiming: bool) {
    let scoped = client(|c| {
        c.held.as_ref().is_some_and(|h| {
            matches!(h.what, What::Gun(..)) && data::kit(&h.stack).optic().is_some_and(|o| !o.zoom.is_empty())
        })
    });
    let mut was = SCOPE_CAMERA.lock().unwrap_or_else(|e| e.into_inner());
    let now = host.camera_type();
    if aiming && scoped {
        if was.is_none() && !now.is_first_person() {
            *was = Some(now);
            host.set_camera_type(CameraType::FirstPerson);
        }
    } else if let Some(back) = was.take() {
        if now.is_first_person() {
            host.set_camera_type(back);
        }
    }
}

pub fn tick(host: &mut dyn ClientHost) {
    // R is read as held, tap or hold; its clicks are only drained.
    while host.consume_click(MOD_ID, KEY_RELOAD) {}
    let mut inspect = false;
    while host.consume_click(MOD_ID, KEY_INSPECT) {
        inspect = true;
    }
    let mut laser = false;
    while host.consume_click(MOD_ID, KEY_LASER) {
        laser = !laser;
    }
    let mut mode = false;
    while host.consume_click(MOD_ID, KEY_FIRE_MODE) {
        mode = !mode;
    }
    let mut zero: i32 = 0;
    while host.consume_click(MOD_ID, KEY_ZERO_UP) {
        zero += 1;
    }
    while host.consume_click(MOD_ID, KEY_ZERO_DOWN) {
        zero -= 1;
    }
    let playing = host.playing();
    let down = |host: &dyn ClientHost, k: &str| matches!(host.mapping_physical_down(k), Ok(Some(true)));
    let middle = MIDDLE.swap(false, Ordering::Relaxed);
    if !(playing && down(host, "key.use")) {
        USE_ON_THING.store(false, Ordering::Relaxed);
    }
    let pulled = playing && down(host, "key.attack");
    if !playing {
        TRIGGER_LOCKED.store(true, Ordering::Relaxed);
    } else if !pulled {
        TRIGGER_LOCKED.store(false, Ordering::Relaxed);
    }
    let input = Input {
        trigger: pulled && !TRIGGER_LOCKED.load(Ordering::Relaxed),
        aim: playing && down(host, "key.use") && !USE_ON_THING.load(Ordering::Relaxed),
        middle: playing && (middle || down(host, "key.pickItem")),
        r: playing && host.is_down(MOD_ID, KEY_RELOAD),
        sneak: down(host, "key.sneak"),
        inspect: inspect && playing,
        laser: laser && playing,
        mode: mode && playing,
        zero: if playing { (zero + client(|c| std::mem::take(&mut c.wheel_zero))).signum() } else { 0 },
        screen: !playing,
    };
    let bits = input.trigger as u8 | (input.aim as u8) << 1 | (input.r as u8) << 2 | (input.middle as u8) << 3 | (input.sneak as u8) << 4;
    if INPUT_BITS.swap(bits, Ordering::Relaxed) != bits {
        crate::debug::note(format!(
            "client: keys trigger {} aim {} r {} middle {} sneak {} (playing {playing})",
            input.trigger, input.aim, input.r, input.middle, input.sneak
        ));
    }
    let seen = look(host);
    scope_camera(host, input.aim);
    let acts = client(|c| c.update(seen, input));
    // Where the laser's dot falls: along the line the shot would take.
    let lasing = client(|c| {
        !c.laser_off
            && c.held.as_ref().is_some_and(|h| matches!(h.what, What::Gun(gi, _) if !crate::guns::GUNS[gi].adapter) && data::kit(&h.stack).laser)
    });
    let dist = if lasing { laser_range(host) } else { None };
    client(|c| c.laser_dist = dist);
    for act in acts {
        match act {
            Act::Send(code) => {
                // A shot goes with where the view is now, before its kick below.
                let code = match code {
                    FIRE_HIP | FIRE_AIMED => {
                        let h: &dyn Host = host;
                        match host.local_player().and_then(|p| p.entity().rotation(h)) {
                            Some([yaw, pitch]) => crate::server::fire_code(code == FIRE_AIMED, yaw, pitch),
                            None => code,
                        }
                    }
                    _ => code,
                };
                match crate::ACTION.get() {
                    Some(token) => {
                        let sent = token.send(host, &code);
                        crate::debug::note(format!("client: sends {code}: {}", if sent.is_ok() { "ok" } else { "FAILED" }));
                    }
                    None => crate::debug::note(format!("client: no action channel for {code}")),
                }
            }
            Act::Kick(up, side) => {
                let h: &dyn Host = host;
                if let Some([yaw, pitch]) = host.local_player().and_then(|p| p.entity().rotation(h)) {
                    let _ = host.set_local_rotation(yaw + side, pitch - up);
                }
            }
            Act::Sound(id, volume, pitch, after) => {
                let _ = host.play_local_sound(&SoundPlay::ui(id).with_volume(volume).with_pitch(pitch), after);
            }
        }
    }
}

/// How far along the view the first block or body is, within the laser's range.
fn laser_range(host: &dyn ClientHost) -> Option<f32> {
    let h: &dyn Host = host;
    let player = host.local_player()?;
    let e = player.entity();
    let (eye, [yaw, pitch]) = (e.eye_position(h)?, e.rotation(h)?);
    let d = crate::guns::direction(yaw, pitch);
    let to = [eye[0] + d[0] * LASER_RANGE, eye[1] + d[1] * LASER_RANGE, eye[2] + d[2] * LASER_RANGE];
    let level = player.level(h)?;
    let block = level.clip_old(h, eye, to, ClipBlock::Collider, ClipFluid::None).filter(|c| !c.miss);
    let stop = block.map(|c| c.location).unwrap_or(to);
    let body = level
        .ray_trace_entities(h, eye, stop, 0.0, Some(e))
        .unwrap_or_default()
        .into_iter()
        .map(|r| r.distance)
        .fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.min(v))));
    let dist = body.or_else(|| {
        block.map(|c| ((c.location[0] - eye[0]).powi(2) + (c.location[1] - eye[1]).powi(2) + (c.location[2] - eye[2]).powi(2)).sqrt())
    })?;
    Some(dist as f32)
}

impl Client {
    /// The magnified scope the eye is at, if it is (fully aimed through one).
    pub fn scoped(&self) -> Option<&'static crate::guns::Optic> {
        let h = self.held.as_ref().filter(|h| matches!(h.what, What::Gun(..)))?;
        let o = data::kit(&h.stack).optic()?;
        let gi = match h.what {
            What::Gun(gi, _) => gi,
            What::Mag(..) => return None,
        };
        // (A bolt or pump worked after a shot doesn't take the eye off the scope.)
        let working = GUNS[gi].action.manual() && matches!(self.reload, Some((ReloadKind::Rack, _)));
        (o.scope != crate::guns::Scope::None && self.aim > 0.9 && (self.reload.is_none() || working)).then_some(o)
    }

    /// The magnifications the wheel steps through while aiming: a variable scope's own; iron sights and red dots
    /// a little help (1x, 1.5x, 2x); a fixed scope only its one.
    pub fn zoom_steps(&self) -> Option<&'static [f32]> {
        let h = self.held.as_ref().filter(|h| matches!(h.what, What::Gun(..)))?;
        Some(match data::kit(&h.stack).optic() {
            Some(o) if !o.zoom.is_empty() => o.zoom,
            _ => &SIGHT_ZOOM,
        })
    }

    /// The magnification aimed now (1 for none), at the wheel's step.
    pub fn zoom_now(&self) -> f32 {
        self.zoom_steps().map_or(1.0, |z| z[self.scope_level.min(z.len() - 1)])
    }

    /// The mouse wheel while aiming a gun: it zooms (one step a notch), or with Shift held (or at a fixed scope,
    /// which has nothing to zoom) it zeroes the sights a step. Aimed, the wheel never changes the hotbar slot.
    /// False when not aiming (the wheel does what it always does).
    pub fn turn_scope(&mut self, steps: i32, shift: bool) -> bool {
        if self.aim < 0.5 {
            return false;
        }
        let Some(zoom) = self.zoom_steps() else { return false };
        // One step a notch (a notch can come as more than one event).
        if self.tick.saturating_sub(self.scope_turned) >= 3 {
            self.scope_turned = self.tick;
            if shift || zoom.len() < 2 {
                self.wheel_zero += steps.signum();
            } else {
                let top = zoom.len() as i32 - 1;
                let to = (self.scope_level as i32 + steps.signum()).clamp(0, top) as usize;
                self.scope_level = to;
                self.zoom_note = Some(self.tick as f32);
            }
        }
        true
    }

    /// The body's movement this tick, into the gun's sway and bob.
    fn step_motion(&mut self, seen: &Seen) {
        // How far the body really went this tick (the velocity the game keeps is after friction); a jump to far
        // away (a teleport) is no step.
        let [mut vx, vy, mut vz] = seen.vel.map(|v| v as f32);
        if let (Some(e), Some(e0)) = (seen.eye, self.last_eye) {
            let (dx, dz) = ((e[0] - e0[0]) as f32, (e[2] - e0[2]) as f32);
            (vx, vz) = if dx.hypot(dz) < 1.0 { (dx, dz) } else { (0.0, 0.0) };
        }
        self.last_eye = seen.eye;
        let (mut moved, rot) = (crate::anim::Moved { up: vy, ground: seen.on_ground, ..Default::default() }, seen.rot);
        if let Some([yaw, pitch]) = rot {
            let (s, c) = yaw.to_radians().sin_cos();
            moved.forward = -s * vx + c * vz;
            moved.right = -c * vx - s * vz;
            if let Some([y0, p0]) = self.last_rot {
                moved.look = [(yaw - y0 + 540.0).rem_euclid(360.0) - 180.0 - self.kicked[0], pitch - p0 - self.kicked[1]];
            }
        }
        self.last_rot = rot;
        self.kicked = [0.0; 2];
        self.motion_prev = self.motion;
        self.motion.step(moved);
        if self.tick % 5 == 0 && std::env::var_os("GW_MOTION").is_some() {
            crate::debug::note(format!("motion: {moved:?} speed {:.3} sprint {:.2} -> {:?}", seen.speed, self.sprint, self.motion));
        }
    }

    fn update(&mut self, seen: Seen, input: Input) -> Vec<Act> {
        self.tick += 1;
        let now = self.tick as f32;
        let mut acts: Vec<Act> = Vec::new();
        self.step_motion(&seen);
        let id = seen.held.as_ref().map(|h| (h.slot, matches!(h.what, What::Gun(..))));
        if id != self.held_id {
            crate::debug::note(format!("client: holds {:?}", seen.held.as_ref().map(|h| match h.what {
                What::Gun(gi, state) => format!("gun {gi} {state:?} in slot {}", h.slot),
                What::Mag(gi, rounds) => format!("magazine {gi} with {rounds} in slot {}", h.slot),
            })));
            self.held_id = id;
            self.equip_at = now;
            self.reload = None;
            self.inspect = None;
            self.check = None;
            self.readout = None;
            self.shots.clear();
            self.pending = 0;
            self.seen = None;
            self.prev_rounds = None;
            self.load_anim = None;
            self.load_end = None;
            self.dead_trigger = false;
            self.cyl_open_at = None;
            self.cyl_close_at = None;
            self.cyl_load = None;
            self.cyl_end = None;
            self.prev_cyl = None;
            self.cyl_turn = (f32::NAN, f32::NAN, 0.0);
            self.spin_angle = 0.0;
            self.spin_vel = 0.0;
            self.spin_settle = None;
            self.mode_pending = None;
            self.mode_note = None;
            self.burst_left = 0;
            self.zero_pending = None;
            self.zero_note = None;
            self.scope_level = 0;
            self.zoom_note = None;
            self.wheel_zero = 0;
            self.aim = 0.0;
            // A key held through the switch means nothing to the new item.
            self.r_start = None;
            self.r_held = input.r;
            if self.loading_sent {
                acts.push(Act::Send(LOAD_STOP));
                self.loading_sent = false;
            }
        }
        // Something put on the gun or taken off it in the inventory (the weapon panel, or dropped on the gun): the
        // hands do it behind the screen.
        // (The panel works by clicking the gun's own slot, so for a tick the hand may show nothing: the gun as last
        // seen is what it is compared with.)
        if input.screen
            && let (Some((old, seen_at)), Some(new)) = (&self.last_gun, &seen.held)
            && now - *seen_at < 10.0
            && old.slot == new.slot
            && let (What::Gun(ga, sa), What::Gun(gb, sb)) = (&old.what, &new.what)
            && ga == gb
            && crate::guns::GUNS[*gb].action.chambers()
            && crate::guns::GUNS[*gb].cylinder == 0
        {
            let (ka, kb) = (data::kit(&old.stack), data::kit(&new.stack));
            let change = if ka.muzzle != kb.muzzle {
                Some((Place::Muzzle, kb.muzzle))
            } else if ka.optic != kb.optic {
                Some((Place::Optic, kb.has_optic()))
            } else if ka.laser != kb.laser {
                Some((Place::Rail, kb.laser))
            } else if sa.mag.is_some() != sb.mag.is_some() || (sb.mag.is_some() && sa.kind != sb.kind) {
                Some((Place::Magazine, sb.mag.is_some()))
            } else if sa.chamber != sb.chamber {
                Some((Place::Chamber, sb.chamber))
            } else {
                None
            };
            if let Some((place, on)) = change {
                // (An optic coming off is drawn leaving: which one it was.)
                let which = if place == Place::Optic { (if on { kb.optic } else { ka.optic }) as usize } else { sa.kind };
                self.attach = Some((place, on, now, which));
            }
        }
        // (A round pressed in by hand takes longer than a part put on.)
        if self.attach.is_some_and(|(_, _, at, _)| now - at > crate::anim::ATTACH_LENGTH + 12.0) {
            self.attach = None;
        }
        if let Some(h) = seen.held.as_ref().filter(|h| matches!(h.what, What::Gun(..))) {
            self.last_gun = Some((h.clone(), now));
        }
        self.held = seen.held.clone();
        self.spare_mags = seen.spare_mags;
        self.spare_rounds = seen.spare_rounds;
        self.ammo = seen.ammo;
        self.next_mag = seen.next_mag;
        self.creative = seen.creative;
        self.aim_prev = self.aim;
        self.sprint_prev = self.sprint;
        self.trigger_prev = self.trigger;
        self.bloom *= 0.82;
        let r_pressed = input.r && !self.r_was;
        let r_released = !input.r && self.r_was;
        let middle_pressed = input.middle && !self.middle_was;
        let kit = seen.held.as_ref().map(|h| data::kit(&h.stack)).unwrap_or_default();
        // Rounds going into a magazine from the inventory: the hands are busy with it until they are all in.
        match seen.inv_mag {
            Some((slot, mag, rounds)) => {
                if self.inv_load.is_some_and(|l| l.slot == slot && l.mag == mag) {
                    if let Some(l) = self.inv_load.as_mut()
                        && l.rounds != rounds
                    {
                        l.rounds = rounds;
                        l.bump = now;
                        l.anim.origin = now;
                        l.anim.first = false;
                    }
                } else {
                    let anim = LoadAnim { origin: now, first: true, unload: false };
                    self.inv_load = Some(InvLoad { slot, mag, rounds, anim, since: now, bump: -100.0 });
                    self.reload = None;
                    self.inspect = None;
                    self.check = None;
                }
            }
            None => {
                if self.inv_load.take().is_some() {
                    // What is in hand comes back up.
                    self.equip_at = now;
                }
            }
        }
        // At a night-vision scope's eyepiece: the server lends night vision while it is there.
        let night = self.scoped().is_some_and(|o| o.scope == crate::guns::Scope::Night);
        if night != self.night_sent {
            self.night_sent = night;
            acts.push(Act::Send(if night { crate::server::NIGHT_ON } else { crate::server::NIGHT_OFF }));
        }
        if input.laser && kit.laser && matches!(seen.held.as_ref().map(|h| &h.what), Some(What::Gun(gi, _)) if !crate::guns::GUNS[*gi].adapter) {
            self.laser_off = !self.laser_off;
            acts.push(Act::Send(if self.laser_off { LASER_OFF } else { LASER_ON }));
            acts.push(Act::Sound("gunworks:slide_lock", 0.35, 1.7, 0));
        }

        // The fire selector, on a gun that has one: as set here until the stack shows it so.
        let held_gun = seen.held.as_ref().and_then(|h| match h.what {
            What::Gun(gi, _) => Some((GUNS[gi], &h.stack)),
            What::Mag(..) => None,
        });
        let stack_mode = held_gun.map(|(g, st)| data::fire_mode(st, g));
        if self.mode_pending.is_some() && self.mode_pending == stack_mode {
            self.mode_pending = None;
        }
        let fire_mode = self.mode_pending.or(stack_mode).unwrap_or(FireMode::Semi);
        // The zeroing, likewise: as set here until the stack shows it.
        let stack_zero = held_gun.map(|(g, st)| data::zero(st, g).round() as i32);
        if self.zero_pending.is_some() && self.zero_pending == stack_zero {
            self.zero_pending = None;
        }
        if input.zero != 0
            && let Some((g, st)) = held_gun
        {
            let now_zero = self.zero_pending.or(stack_zero).unwrap_or(0) as f64;
            if let Some(to) = crate::guns::zero_step(g, data::kit(st).optic(), now_zero, input.zero > 0) {
                if to as f64 != now_zero {
                    self.zero_pending = Some(to);
                    acts.push(Act::Send(if input.zero > 0 { ZERO_UP } else { ZERO_DOWN }));
                    acts.push(Act::Sound("gunworks:slide_lock", 0.3, 2.2, 0));
                }
                // At the end of its range it only shows where it is.
                self.zero_note = Some(now);
            }
        }
        self.zero_now = held_gun
            .filter(|(g, st)| crate::guns::zero_range(g, data::kit(st).optic()).is_some())
            .and(self.zero_pending.or(stack_zero));
        match seen.held.map(|h| h.what) {
            Some(What::Gun(gi, state)) => {
                let gun = GUNS[gi];
                if self.seen != Some(state) {
                    // The shots the stack now shows are no longer pending; anything else (a reload) starts afresh.
                    let shown = self.seen.and_then(|before| shots_between(before, state));
                    self.pending = match shown {
                        Some(n) if n <= self.pending => self.pending - n,
                        _ => 0,
                    };
                    self.seen = Some(state);
                    self.dead_trigger = false;
                }
                if let Some((kind, start)) = self.reload
                    && now - start > kind.length(gun) as f32 + 2.0
                {
                    self.reload = None;
                }
                if self.inspect.is_some_and(|start| now - start > crate::anim::INSPECT_LEN) {
                    self.inspect = None;
                }
                if self.check.is_some_and(|start| now - start > crate::anim::CHECK_LEN) {
                    self.check = None;
                }
                let revolver = gun.action == Action::Revolver;
                // Opened to load: a revolver's cylinder swings out, a break action's barrels tip down.
                let opens = revolver || gun.action == Action::Break;
                // Rounds loaded straight into a gun that keeps a chamber: a fixed or tube magazine.
                let fixed = gun.cylinder > 0 && !opens;
                // A fixed magazine being loaded by hand keeps the hands busy too.
                let loading_fixed = gun.cylinder > 0 && !matches!(gun.action, Action::Revolver | Action::Break) && self.loading_sent;
                let busy = self.reload.is_some()
                    || self.check.is_some()
                    || self.cyl_open_at.is_some()
                    || self.inv_load.is_some()
                    || loading_fixed;
                // A bolt or pump worked after the shot keeps the eye at the sights (a scope stays up to watch the hit).
                let working = gun.action.manual() && matches!(self.reload, Some((ReloadKind::Rack, _)));
                let aim = input.aim && (!busy || (working && self.check.is_none())) && self.inspect.is_none();
                self.aim = approach(self.aim, aim as u8 as f32, 0.3);
                let sprinting = seen.speed > 0.235 && seen.on_ground && !input.aim && now - self.last_shot > 12.0;
                self.sprint = approach(self.sprint, (sprinting && !busy) as u8 as f32, 0.2);
                self.trigger = approach(self.trigger, input.trigger as u8 as f32, 0.6);

                // R on a revolver: pressed, the cylinder swings out. Held, it is loaded round by round from the
                // rounds carried (sneaking, emptied); tapped, a flick spins it (each tap faster). It swings shut once
                // R is let go and it has stopped.
                if opens {
                    let rounds = data::internal_rounds(gun, state);
                    let full = data::internal_capacity(gun);
                    if let Some(click) = self.spin_tick(now) {
                        acts.push(click);
                    }
                    if r_pressed && !self.r_held && self.reload.is_none() && self.check.is_none() {
                        self.r_start = Some(self.tick);
                        self.inspect = None;
                        if self.cyl_open_at.is_none() {
                            self.cyl_open_at = Some(now);
                            self.cyl_close_at = None;
                            let open = if revolver { "gunworks:cylinder_open" } else { "gunworks:break_open" };
                            acts.push(Act::Sound(open, 0.6, 1.0, 0));
                        }
                    }
                    if let Some(start) = self.r_start {
                        if input.r && self.tick - start >= HOLD {
                            let unload = input.sneak;
                            acts.push(Act::Send(if unload { UNLOAD } else { LOAD }));
                            self.loading_sent = true;
                            self.stop_spin(now);
                            let can = if unload { rounds > 0 } else { rounds < full && seen.ammo > 0 };
                            if can {
                                self.cyl_load = Some(LoadAnim { origin: now, first: true, unload });
                                self.cyl_end = None;
                            }
                            self.r_start = None;
                            self.r_held = true;
                        } else if r_released {
                            // A revolver's cylinder is flicked round; a break action is loaded with one round
                            // (sneaking, one taken out), then closed.
                            if revolver {
                                self.spin(now);
                                acts.push(Act::Sound("gunworks:slide_back", 0.3, 1.9, 0));
                            } else {
                                let unload = input.sneak;
                                let can = if unload { rounds > 0 } else { rounds < full && seen.ammo > 0 };
                                if can {
                                    acts.push(Act::Send(if unload { UNLOAD } else { LOAD }));
                                    self.loading_sent = true;
                                    self.load_once = true;
                                    self.cyl_load = Some(LoadAnim { origin: now, first: true, unload });
                                    self.cyl_end = None;
                                }
                            }
                            self.r_start = None;
                        }
                    }
                    if !input.r {
                        self.r_held = false;
                        // Let go mid-round, the round on its way still goes in (then it stops); with no round on its
                        // way, it stops now.
                        if self.loading_sent && !self.load_once {
                            if self.cyl_load.is_some() {
                                self.load_once = true;
                            } else {
                                acts.push(Act::Send(LOAD_STOP));
                                self.loading_sent = false;
                            }
                        }
                    }
                    // The server's word that a round went in (or out): the next cycle starts from here (or, loading
                    // one only, the loading ends).
                    let moved = self.prev_cyl.is_some_and(|p| p != rounds);
                    if moved && self.load_once && self.loading_sent {
                        acts.push(Act::Send(LOAD_STOP));
                        self.loading_sent = false;
                        self.load_once = false;
                        self.stop_cylinder_loading();
                    } else if moved
                        && let Some(a) = self.cyl_load.as_mut()
                    {
                        a.origin = now;
                        a.first = false;
                    }
                    self.prev_cyl = Some(rounds);
                    if let Some(a) = self.cyl_load {
                        let done = if a.unload { rounds <= 0 } else { rounds >= full || seen.ammo == 0 };
                        if done {
                            self.stop_cylinder_loading();
                        }
                    }
                    // (Full or out of rounds while loading one: nothing more is coming.)
                    if self.load_once && self.cyl_load.is_none() && !input.r {
                        if self.loading_sent {
                            acts.push(Act::Send(LOAD_STOP));
                        }
                        self.loading_sent = false;
                        self.load_once = false;
                    }
                    if self.cyl_open_at.is_some()
                        && !input.r
                        && self.r_start.is_none()
                        && !self.loading_sent
                        && !self.spinning()
                        && (revolver || self.check.is_none())
                    {
                        self.cyl_open_at = None;
                        self.cyl_close_at = Some(now);
                        let shut = if revolver { "gunworks:cylinder_close" } else { "gunworks:break_close" };
                        acts.push(Act::Sound(shut, 0.7, 1.0, 0));
                    }
                    // The chamber the cylinder shows: the next to fire under the hammer; while it is being loaded,
                    // the next empty one at the top, where the hand puts the round.
                    let step = if revolver { 360.0 / gun.cylinder.max(1) as f32 } else { 0.0 };
                    let presenting = self.cyl_load.is_some_and(|a| !a.unload) && rounds < gun.cylinder;
                    let target = step * (gun.cylinder - rounds) as f32 - if presenting { step } else { 0.0 };
                    if self.cyl_turn.1.is_nan() {
                        self.cyl_turn = (target, target, now);
                    } else if target != self.cyl_turn.1 {
                        self.cyl_turn = (self.turn_at(now), target, now);
                    }
                } else {
                    // On a pistol, a tap racks the slide (a round into the chamber), held it changes the magazine;
                    // on a fixed or tube magazine, held it loads it round by round (sneaking, empties it).
                    if r_pressed && !self.r_held {
                        self.r_start = Some(self.tick);
                    }
                    // Let go mid-round, the round on its way still goes in, then the loading stops.
                    if fixed && !input.r && self.loading_sent && !self.load_once {
                        if self.cyl_load.is_some() {
                            self.load_once = true;
                        } else {
                            acts.push(Act::Send(LOAD_STOP));
                            self.loading_sent = false;
                        }
                    }
                    if let Some(start) = self.r_start {
                        if input.r && self.tick - start >= HOLD {
                            if fixed {
                                let unload = input.sneak;
                                acts.push(Act::Send(if unload { UNLOAD } else { LOAD }));
                                self.loading_sent = true;
                                // The hands load it round by round (as a revolver's), the gun turned to its port.
                                let (rounds, full) = (data::internal_rounds(gun, state), data::internal_capacity(gun));
                                let can = if unload { rounds > 0 } else { rounds < full && seen.ammo > 0 };
                                if can {
                                    self.cyl_load = Some(LoadAnim { origin: now, first: true, unload });
                                    self.cyl_end = None;
                                    self.cyl_open_at = Some(now);
                                    self.cyl_close_at = None;
                                }
                            } else if !busy {
                                acts.push(Act::Send(RELOAD));
                            }
                            self.r_start = None;
                            self.r_held = true;
                        } else if r_released {
                            if !busy {
                                acts.push(Act::Send(CHAMBER));
                            }
                            self.r_start = None;
                        }
                    }
                }
                if !input.r {
                    self.r_held = false;
                }
                // A fixed or tube magazine being loaded: a round in (or out) starts the hands' next cycle; full (or
                // empty, or out of rounds) the loading stops, and the gun comes back from its port.
                if fixed && !opens {
                    let rounds = data::internal_rounds(gun, state);
                    let moved = self.prev_cyl.is_some_and(|p| p != rounds);
                    if moved && self.load_once && self.loading_sent {
                        acts.push(Act::Send(LOAD_STOP));
                        self.loading_sent = false;
                        self.load_once = false;
                        self.stop_cylinder_loading();
                    } else if moved
                        && let Some(a) = self.cyl_load.as_mut()
                    {
                        a.origin = now;
                        a.first = false;
                    }
                    self.prev_cyl = Some(rounds);
                    if let Some(a) = self.cyl_load {
                        let full = data::internal_capacity(gun);
                        if if a.unload { rounds <= 0 } else { rounds >= full || seen.ammo == 0 } {
                            self.stop_cylinder_loading();
                        }
                    }
                    if self.load_once && self.cyl_load.is_none() && !input.r {
                        if self.loading_sent {
                            acts.push(Act::Send(LOAD_STOP));
                        }
                        self.loading_sent = false;
                        self.load_once = false;
                    }
                    if self.cyl_open_at.is_some() && self.cyl_load.is_none() {
                        self.cyl_open_at = None;
                        self.cyl_close_at = Some(now);
                    }
                }

                if input.inspect && !busy {
                    self.inspect = Some(now);
                }
                // The middle button: a look at the magazine, to count what is left.
                if middle_pressed && !busy {
                    self.check = Some(now);
                    self.inspect = None;
                    // A break action is broken open to look into its chambers (it shuts again once the look is
                    // over).
                    if opens && !revolver && self.cyl_open_at.is_none() {
                        self.cyl_open_at = Some(now);
                        self.cyl_close_at = None;
                        acts.push(Act::Sound("gunworks:break_open", 0.6, 1.0, 0));
                    }
                    self.readout = Some(Readout {
                        from: now + 10.0,
                        to: now + 34.0,
                        mag: if opens { Some(data::internal_rounds(gun, state)) } else { state.mag },
                        chamber: state.chamber,
                        // A break action's barrels: just how many are loaded.
                        loose: opens && !revolver,
                        cylinder: revolver,
                        halves: (!revolver && state.mag.is_some() && MAGAZINES[state.kind].coupled)
                            .then(|| (state.mag.unwrap_or(0), state.other)),
                    });
                }
                // The fire selector (a rifle's): steps through the gun's settings, semi, burst or automatic.
                let selector = gun.modes.len() > 1;
                if input.mode && selector && !busy {
                    let to = crate::guns::next_mode(gun, fire_mode);
                    self.mode_pending = Some(to);
                    self.mode_note = Some((now, to));
                    acts.push(Act::Send(match to {
                        FireMode::Semi => SELECT_SEMI,
                        FireMode::Burst => SELECT_BURST,
                        FireMode::Auto => SELECT_AUTO,
                    }));
                    acts.push(Act::Sound("gunworks:slide_lock", 0.4, 1.9, 0));
                }
                let cycles = fire_mode.cycles();
                let pressed = input.trigger && !self.trigger_was;
                // A burst: a new pull is good for its rounds while the trigger stays held; let go, it stops.
                // A burst, once the trigger breaks, runs its three rounds (as the M16A2's burst cam, and DayZ, do),
                // a click or held; a pull while busy is not one.
                if pressed && fire_mode == FireMode::Burst && !busy && self.burst_left == 0 {
                    self.burst_left = crate::guns::BURST;
                }
                if fire_mode != FireMode::Burst || busy {
                    self.burst_left = 0;
                }
                let pulls = match fire_mode {
                    FireMode::Semi => pressed,
                    FireMode::Burst => self.burst_left > 0,
                    FireMode::Auto => input.trigger,
                };
                if pulls && !busy && now >= self.next_shot {
                    // Held on burst or automatic, shots keep their rhythm (1.5 ticks: one, then two, ...); a new pull
                    // starts it.
                    self.next_shot = if cycles && now - self.next_shot < 1.0 {
                        self.next_shot + gun.auto_interval
                    } else {
                        now + if cycles { gun.auto_interval } else { gun.interval as f32 }
                    };
                    self.burst_left = self.burst_left.saturating_sub(1);
                    let mut predicted = state;
                    for _ in 0..self.pending {
                        predicted = data::shot(gun, predicted).unwrap_or(predicted);
                    }
                    if let Some(after) = data::shot(gun, predicted) {
                        let aimed = self.aim > 0.5;
                        acts.push(Act::Send(if aimed { FIRE_AIMED } else { FIRE_HIP }));
                        // The round's own report (its caliber's sound), a hair different shot to shot.
                        let pitch = 1.0 + random(&mut self.seed) * 0.03;
                        let (plain, quiet) = crate::guns::shot_sounds(gun);
                        if kit.muzzle {
                            acts.push(Act::Sound(quiet, 0.9, pitch, 0));
                        } else {
                            acts.push(Act::Sound(plain, 1.0, pitch, 0));
                        }
                        self.pending += 1;
                        let yaw = random(&mut self.seed) * 1.2;
                        let roll = random(&mut self.seed) * 2.0;
                        self.shots.push(Shot { at: now, yaw, roll, locks: after.locked });
                        if gun.action.manual() {
                            self.manual_shot_at = Some(now);
                        }
                        if self.shots.len() > 8 {
                            self.shots.remove(0);
                        }
                        // An autoloader throws its case out; a revolver keeps its in the cylinder, a break action
                        // in the barrel, and a bolt or pump gun's comes out when it is worked.
                        if gun.action == Action::Autoloader {
                            self.casings.push(Casing {
                                at: now,
                                live: false,
                                from: None,
                                spin: [random(&mut self.seed) * 40.0, 25.0 + random(&mut self.seed) * 20.0, random(&mut self.seed) * 30.0],
                            });
                            let after_ticks = 14 + (random(&mut self.seed).abs() * 4.0) as u32;
                            acts.push(Act::Sound("gunworks:casing", 0.7, 1.0, after_ticks));
                        }
                        self.inspect = None;
                        self.last_shot = now;
                        self.bloom = (self.bloom + 1.0).min(4.0);
                        // A suppressor's weight at the muzzle holds it down a little.
                        let k = if aimed { 0.7 } else { 1.0 } * if kit.muzzle { 0.85 } else { 1.0 };
                        let side = random(&mut self.seed) * gun.kick_side;
                        acts.push(Act::Kick(gun.kick_up * k, side * k));
                        self.kicked = [self.kicked[0] + side * k, self.kicked[1] - gun.kick_up * k];
                    } else if pressed && predicted.mag == Some(0) && predicted.can_flip() {
                        // A coupled magazine's half is empty and the other full: the pull flips it over (the server
                        // does it as a reload, its animation comes with it).
                        acts.push(Act::Send(RELOAD));
                    } else if pressed {
                        // The striker falls on an empty chamber: a click, and the trigger goes dead until the slide
                        // is worked (a pull after that is a softer, gritty one). Run dry on automatic, the trigger
                        // still held, nothing more happens.
                        // (A revolver's double-action pull turns the cylinder on: every pull clicks.)
                        let pitch = 1.0 + random(&mut self.seed) * 0.03;
                        if self.dead_trigger && !opens {
                            acts.push(Act::Sound("gunworks:dry_fire_dead", 0.6, pitch, 0));
                        } else {
                            acts.push(Act::Sound("gunworks:dry_fire", 1.0, pitch, 0));
                            self.dead_trigger = true;
                        }
                    }
                }
                self.trigger_was = input.trigger;
            }
            Some(What::Mag(mi, rounds)) => {
                self.aim = approach(self.aim, 0.0, 0.3);
                self.sprint = approach(self.sprint, 0.0, 0.2);
                let mag = MAGAZINES[mi];
                // Held R fills the magazine in the hand (sneaking, empties it), as in DayZ.
                if r_pressed && !self.r_held {
                    let unload = input.sneak;
                    acts.push(Act::Send(if unload { UNLOAD } else { LOAD }));
                    self.loading_sent = true;
                    let can = if unload { rounds > 0 } else { rounds < mag.capacity && seen.ammo > 0 };
                    if can {
                        self.load_anim = Some(LoadAnim { origin: now, first: true, unload });
                        self.load_end = None;
                    }
                }
                if !input.r {
                    self.r_held = false;
                    if self.loading_sent {
                        acts.push(Act::Send(LOAD_STOP));
                        self.loading_sent = false;
                    }
                    self.stop_loading(mi);
                }
                if middle_pressed {
                    let halves = self.held.as_ref().filter(|_| mag.coupled).map(|h| {
                        let front = data::mag_front(&h.stack, mi);
                        (front, rounds - front)
                    });
                    self.readout = Some(Readout {
                        from: now,
                        to: now + 40.0,
                        mag: Some(rounds),
                        chamber: false,
                        loose: true,
                        cylinder: false,
                        halves,
                    });
                }
                if self.prev_rounds.is_some_and(|p| p != rounds) {
                    self.load_bump = now;
                    // The server's word that a round went in (or out): the next cycle starts from here.
                    if let Some(a) = self.load_anim.as_mut() {
                        a.origin = now;
                        a.first = false;
                    }
                }
                self.prev_rounds = Some(rounds);
                if let Some(a) = self.load_anim {
                    let done = if a.unload { rounds <= 0 } else { rounds >= mag.capacity || seen.ammo == 0 };
                    if done {
                        self.stop_loading(mi);
                    }
                }
                self.trigger_was = input.trigger;
            }
            None => {
                self.aim = approach(self.aim, 0.0, 0.3);
                self.sprint = approach(self.sprint, 0.0, 0.2);
                self.trigger_was = input.trigger;
                self.r_start = None;
            }
        }
        self.r_was = input.r;
        self.middle_was = input.middle;
        self.casings.retain(|c| now - c.at < 16.0);
        if self.readout.is_some_and(|r| now > r.to + 10.0) {
            self.readout = None;
        }
        if self.mode_note.is_some_and(|(at, _)| now - at > MODE_NOTE + 10.0) {
            self.mode_note = None;
        }
        if self.zoom_note.is_some_and(|at| now - at > MODE_NOTE + 10.0) {
            self.zoom_note = None;
        }
        if self.zero_note.is_some_and(|at| now - at > MODE_NOTE + 10.0) {
            self.zero_note = None;
        }
        acts
    }

    /// How far a revolver's cylinder is swung out (0 shut, 1 out), `partial` into the tick: it takes a few ticks
    /// either way.
    pub fn cylinder_out(&self, partial: f32) -> f32 {
        let now = self.tick as f32 + partial;
        let k = |since: f32| ((now - since) / 5.0).clamp(0.0, 1.0);
        match (self.cyl_open_at, self.cyl_close_at) {
            (Some(open), _) => k(open),
            (None, Some(shut)) => 1.0 - k(shut),
            (None, None) => 0.0,
        }
    }

    /// The cylinder's turn to its chambers as shown at `now` (degrees, without its spin).
    fn turn_at(&self, now: f32) -> f32 {
        let (from, to, at) = self.cyl_turn;
        if from.is_nan() {
            return 0.0;
        }
        from + (to - from) * crate::anim::smooth(((now - at) / CYLINDER_TURN).clamp(0.0, 1.0))
    }

    /// The cylinder's whole turn as drawn, `partial` into the tick: to its chambers, and its spin.
    pub fn cylinder_turn(&self, partial: f32) -> f32 {
        let now = self.tick as f32 + partial;
        self.turn_at(now) + self.spin_at(now, partial)
    }

    /// The spin's angle at `now` (degrees; `partial` into the tick, while it spins freely).
    fn spin_at(&self, now: f32, partial: f32) -> f32 {
        match self.spin_settle {
            Some((from, at, dist, len)) => {
                let s = ((now - at) / len).clamp(0.0, 1.0);
                from + dist * (1.0 - (1.0 - s) * (1.0 - s))
            }
            None => self.spin_angle + self.spin_vel * partial,
        }
    }

    /// The spin's speed at `now` (degrees a tick).
    fn spin_speed(&self, now: f32) -> f32 {
        match self.spin_settle {
            Some((_, at, dist, len)) => 2.0 * dist / len * (1.0 - ((now - at) / len).clamp(0.0, 1.0)),
            None => self.spin_vel,
        }
    }

    fn spinning(&self) -> bool {
        self.spin_vel > 0.0 || self.spin_settle.is_some()
    }

    /// A flick of the cylinder: faster, up to its most.
    fn spin(&mut self, now: f32) {
        let (angle, speed) = (self.spin_at(now, 0.0), self.spin_speed(now));
        self.spin_settle = None;
        self.spin_angle = angle % 360.0;
        self.spin_vel = (speed + SPIN_KICK).min(SPIN_MAX);
    }

    /// The hand on the cylinder, to load it: it comes to a stop at once, a whole turn on.
    fn stop_spin(&mut self, now: f32) {
        if self.spin_vel <= 0.0 {
            return;
        }
        let angle = self.spin_angle;
        let dist = (angle / 360.0).ceil() * 360.0 - angle;
        let len = (2.0 * dist / self.spin_vel.max(1.0)).clamp(3.0, 8.0);
        self.spin_vel = 0.0;
        self.spin_settle = if dist > 0.01 { Some((angle, now, dist, len)) } else { None };
        self.spin_angle = 0.0;
    }

    /// A tick of the spin: free, it runs down (slow enough, it eases to a stop a whole turn on); easing, it ends. A
    /// soft click each time a chamber passes the bolt.
    fn spin_tick(&mut self, now: f32) -> Option<Act> {
        let before = self.spin_at(now - 1.0, 0.0);
        if let Some((_, at, _, len)) = self.spin_settle {
            if now - at >= len {
                self.spin_settle = None;
                self.spin_angle = 0.0;
            }
        } else if self.spin_vel > 0.0 {
            self.spin_angle += self.spin_vel;
            self.spin_vel *= SPIN_DRAG;
            if self.spin_vel < SPIN_SETTLE {
                // Eased out over the rest: as fast as it was to begin with, stopping on a whole turn.
                let (angle, v) = (self.spin_angle, self.spin_vel);
                let dist = ((angle + v * 8.0) / 360.0).ceil() * 360.0 - angle;
                self.spin_settle = Some((angle, now, dist, 2.0 * dist / v));
                self.spin_vel = 0.0;
            }
        } else {
            return None;
        }
        let after = self.spin_at(now, 0.0);
        let speed = self.spin_speed(now);
        ((after / 60.0).floor() != (before / 60.0).floor() && speed > 0.5)
            .then(|| Act::Sound("gunworks:dry_fire", (0.08 + speed * 0.004).min(0.3), 1.7 + speed * 0.01, 0))
    }

    /// Ticks one round takes to load into a revolver's chamber by hand, or to take out.
    pub fn cylinder_load_length(unload: bool) -> f32 {
        (if unload { CYLINDER_UNLOAD_TICKS } else { CYLINDER_LOAD_TICKS }) as f32
    }

    fn stop_cylinder_loading(&mut self) {
        let now = self.tick as f32;
        if let Some(a) = self.cyl_load.take() {
            let phase = (now - a.origin).min(Client::cylinder_load_length(a.unload));
            self.cyl_end = Some(LoadEnd { at: now, phase, first: a.first, unload: a.unload });
        }
    }

    /// Ticks one round takes to load into magazine `mag` by hand, or to unload.
    pub fn load_length(mag: usize, unload: bool) -> f32 {
        let m = MAGAZINES[mag];
        (if unload { m.unload_ticks } else { m.load_ticks }) as f32
    }

    fn stop_loading(&mut self, mag: usize) {
        let now = self.tick as f32;
        if let Some(a) = self.load_anim.take() {
            let phase = (now - a.origin).min(Client::load_length(mag, a.unload));
            self.load_end = Some(LoadEnd { at: now, phase, first: a.first, unload: a.unload });
        }
    }

    /// The server's word.
    fn event(&mut self, event: Event) {
        let now = self.tick as f32;
        let start = |c: &mut Client, kind| {
            c.reload = Some((kind, now));
            c.inspect = None;
            c.check = None;
            // The slide is worked: the striker is cocked again.
            c.dead_trigger = false;
        };
        match event {
            Event::ReloadTactical | Event::ReloadEmpty => {
                // The magazine going in: the one the server picks, as the client last saw the inventory.
                self.reload_mag = self.next_mag;
                self.reload_flip = false;
                start(self, if event == Event::ReloadTactical { ReloadKind::Tactical } else { ReloadKind::Empty });
            }
            Event::FlipTactical | Event::FlipEmpty => {
                // The same coupled magazine comes out and goes back in, its other half in the well.
                self.reload_mag = match self.held {
                    Some(Held { what: What::Gun(_, state), .. }) => Some(state.kind),
                    _ => self.reload_mag,
                };
                self.reload_flip = true;
                start(self, if event == Event::FlipTactical { ReloadKind::Tactical } else { ReloadKind::Empty });
            }
            Event::Rack => {
                start(self, ReloadKind::Rack);
                // A bolt or a pump worked after a shot: its spent case flies out as the bolt comes back.
                if let Some(Held { what: What::Gun(gi, _), .. }) = self.held
                    && GUNS[gi].action.manual()
                    && self.manual_shot_at.take().is_some_and(|at| now - at < 20.0)
                {
                    // (Out as the bolt reaches the back, `anim::slide_pulled`, not as it starts to move.)
                    self.casings.push(Casing { at: now + 7.5, live: false, from: None, spin: [20.0, 35.0, 10.0] });
                }
            }
            Event::RackLive => {
                start(self, ReloadKind::Rack);
                // The chambered round flies out when the slide is back.
                self.casings.push(Casing { at: now + 7.0, live: true, from: None, spin: [20.0, 35.0, 10.0] });
            }
            Event::Single => start(self, ReloadKind::Single),
            Event::ReloadCancel => self.reload = None,
            // Nothing to say: as in DayZ, what is missing shows in the hands (nothing happens).
            Event::ReloadDone | Event::Hit | Event::Headshot | Event::Kill | Event::NoMagazine | Event::NoRounds => {}
            Event::MagazineFull | Event::NoAmmo | Event::MagazineEmpty => match self.held {
                Some(Held { what: What::Mag(mi, _), .. }) => self.stop_loading(mi),
                Some(Held { what: What::Gun(..), .. }) => self.stop_cylinder_loading(),
                None => {}
            },
        }
    }
}

pub fn on_event(code: i32) {
    crate::debug::note(format!("client: server says {:?}", Event::from_code(code)));
    if let Some(event) = Event::from_code(code) {
        client(|c| c.event(event));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shots_are_counted_off_the_rounds_and_a_reload_is_not_a_shot() {
        let s = |mag: Option<i32>, chamber: bool, kind: usize| GunState { mag, chamber, kind, locked: false, ..Default::default() };
        assert_eq!(shots_between(s(Some(20), true, 8), s(Some(17), true, 8)), Some(3));
        assert_eq!(shots_between(s(Some(0), true, 8), s(Some(0), false, 8)), Some(1));
        assert_eq!(shots_between(s(Some(3), true, 8), s(Some(29), true, 8)), None);
        assert_eq!(shots_between(s(Some(3), true, 0), s(Some(3), true, 1)), None);
        assert_eq!(shots_between(s(None, true, 0), s(Some(15), true, 0)), None);
    }
}

/// Whether the game's view bobbing is on (options.txt in the game folder, looked at every few seconds).
pub fn view_bob() -> bool {
    use std::sync::atomic::AtomicU64;
    static CHECKED: AtomicU64 = AtomicU64::new(0);
    static ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if now >= CHECKED.load(Ordering::Relaxed) + 3 {
        CHECKED.store(now, Ordering::Relaxed);
        let on = std::fs::read_to_string("options.txt").map_or(true, |o| !o.lines().any(|l| l.trim() == "bobView:false"));
        ON.store(on, Ordering::Relaxed);
    }
    ON.load(Ordering::Relaxed)
}
