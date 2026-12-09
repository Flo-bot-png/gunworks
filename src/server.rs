//! The server's half: shots and their bullets, reloads with the magazines a player carries, and loading magazines.
//!
//! A shot fires the chambered round; the bullet flies tick by tick (`Bullet`): it leaves the bore below the sights,
//! pointed a little up so it meets the line of sight at the zero, slows in the air, drops with gravity and drifts
//! with the wind, and hurts the first body it meets before a block with what it still carries. A reload takes the fullest magazine from the
//! inventory and gives the one in the gun back, with what it still holds. A magazine is loaded a round at a time
//! from the 9mm the player carries, while they hold right-click with it (sneaking, it is unloaded).
use std::collections::{HashMap, HashSet};
use std::f32::consts::PI;
use std::sync::Mutex;

use mod_api::*;
use crate::compat::ClipCompat;

use crate::compat::InventoryCompat;
use crate::data::{self, GunState, Kit};
use crate::guns::{self, FireMode, Gun, GUNS, MAGAZINES};
use crate::{Event, Place, keys, send_event};

/// Client to server: what the player did.
pub const FIRE_HIP: i32 = 1;
pub const FIRE_AIMED: i32 = 2;
pub const RELOAD: i32 = 3;
pub const LOAD: i32 = 4;
pub const UNLOAD: i32 = 5;
pub const LOAD_STOP: i32 = 6;
pub const CHAMBER: i32 = 7;
/// The laser switched on or off.
pub const LASER_ON: i32 = 8;
pub const LASER_OFF: i32 = 9;
/// Looking through a night-vision scope, and no longer.
pub const NIGHT_ON: i32 = 12;
pub const NIGHT_OFF: i32 = 13;
/// The fire selector set to semi-automatic, to automatic, or to bursts.
pub const SELECT_SEMI: i32 = 10;
pub const SELECT_AUTO: i32 = 11;
pub const SELECT_BURST: i32 = 14;
/// The sights zeroed a step (50 m) farther, or nearer.
pub const ZERO_UP: i32 = 15;
pub const ZERO_DOWN: i32 = 16;
/// The weapon panel (the inventory): the next click on the held gun's slot is for this place (`+ place`); fit one
/// from the inventory there; take what is there off into the inventory; and, creative, fit a new one (with the
/// kind and rounds of the magazine on the cursor: `PANEL_CREATIVE + kind * 1000 + place * 100 + rounds`).
pub const PANEL_TARGET: i32 = 20;
pub const PANEL_AUTO: i32 = 30;
pub const PANEL_DETACH: i32 = 40;
pub const PANEL_CREATIVE: i32 = 1000;

/// A shot with where the shooter looked as the trigger broke, before the view's kick (negative codes): read on the
/// server tick, the player's rotation may already be kicked up, and every first shot would go high by the kick.
/// Yaw and pitch in hundredths of a degree.
pub fn fire_code(aimed: bool, yaw: f32, pitch: f32) -> i32 {
    let y = ((yaw.rem_euclid(360.0) * 100.0).round() as i32).rem_euclid(36000);
    let p = ((pitch.clamp(-90.0, 90.0) + 90.0) * 100.0).round() as i32;
    -(1 + aimed as i32 + 2 * (y * 18001 + p))
}

/// A shot's code back to aimed, yaw and pitch.
pub fn fire_decode(code: i32) -> Option<(bool, f32, f32)> {
    let n = code.checked_neg()?.checked_sub(1).filter(|n| *n >= 0)?;
    let (aimed, rest) = (n % 2 == 1, n / 2);
    let (y, p) = (rest / 18001, rest % 18001);
    (y < 36000).then(|| (aimed, y as f32 / 100.0, p as f32 / 100.0 - 90.0))
}

/// How far ahead of their rhythm a player's shots may arrive (ticks): the network bunches them.
const SHOT_SLACK: f64 = 2.0;

/// What a bullet passes through.
const NOT_TARGETS: [&str; 16] = [
    "minecraft:item",
    "minecraft:experience_orb",
    "minecraft:arrow",
    "minecraft:spectral_arrow",
    "minecraft:trident",
    "minecraft:area_effect_cloud",
    "minecraft:marker",
    "minecraft:interaction",
    "minecraft:block_display",
    "minecraft:item_display",
    "minecraft:text_display",
    "minecraft:falling_block",
    "minecraft:lightning_bolt",
    "minecraft:fishing_bobber",
    "minecraft:snowball",
    "minecraft:egg",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReloadKind {
    /// A round still chambered: the magazine is swapped.
    Tactical,
    /// Empty: the magazine is swapped and the slide dropped.
    Empty,
    /// The slide racked (tap R): the chambered round out, the next one in from the magazine.
    Rack,
    /// One loose round put straight into the empty chamber.
    Single,
}

impl ReloadKind {
    /// How long it takes, and when the gun's state changes (ticks).
    pub fn length(self, gun: &Gun) -> u64 {
        match self {
            ReloadKind::Tactical => gun.reload_tactical,
            ReloadKind::Empty => gun.reload_empty,
            ReloadKind::Rack => gun.rack,
            ReloadKind::Single => gun.single,
        }
    }

    fn done(self, gun: &Gun) -> u64 {
        match self {
            ReloadKind::Tactical => gun.reload_tactical,
            ReloadKind::Empty => gun.reload_empty,
            ReloadKind::Rack => gun.rack_done,
            ReloadKind::Single => gun.single_done,
        }
    }

    /// The sounds on the way (ticks in).
    /// (Each action sounds its own: a pistol's slide, a rifle's charging handle and bolt carrier, a bolt, a pump.)
    fn sound(self, gun: &Gun, elapsed: u64) -> Option<&'static str> {
        let (back, home, mag_out, mag_in) = match guns::gun_sounds(gun.model) {
            Some(s) => (s.back, s.home, s.mag_out, s.mag_in),
            None => ("gunworks:slide_back", "gunworks:slide_release", "gunworks:mag_out", "gunworks:mag_in"),
        };
        match self {
            ReloadKind::Tactical | ReloadKind::Empty if elapsed == gun.sound_mag_out => Some(mag_out),
            ReloadKind::Tactical | ReloadKind::Empty if elapsed == gun.sound_mag_in => Some(mag_in),
            ReloadKind::Empty if elapsed == gun.sound_slide => Some(home),
            ReloadKind::Rack | ReloadKind::Single if elapsed == 5 => Some(back),
            ReloadKind::Rack if elapsed == 8 => Some(home),
            ReloadKind::Single if elapsed == 9 => Some("gunworks:slide_lock"),
            ReloadKind::Single if elapsed == 19 => Some("gunworks:round_in"),
            ReloadKind::Single if elapsed == 24 => Some(home),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct Reload {
    slot: u32,
    gun: usize,
    kind: ReloadKind,
    start: u64,
    /// A coupled magazine flipped over to its other half rather than changed.
    flip: bool,
    /// The new magazine, out of the inventory once the hand goes for it (where it was, which, its rounds, the front
    /// half's): it goes into the gun when the reload is done, back where it was if the reload stops.
    taken: Option<(MagFrom, usize, i32, i32)>,
}

#[derive(Clone, Copy)]
struct Loading {
    slot: u32,
    unload: bool,
    next: u64,
}

#[derive(Clone, Copy)]
struct Bullet {
    shooter: u128,
    gun: usize,
    pos: [f64; 3],
    vel: [f64; 3],
    /// This bullet's share of the gusts (the wind times it).
    gust: f64,
    age: u32,
    /// The bodies it has gone through already (entity ids, `u32::MAX` none): never hit twice.
    through: [u32; 4],
}

#[derive(Default)]
struct Server {
    tick: u64,
    /// This tick's bullet hits on bodies, summed per body and shooter and dealt at the tick's end as one hurt (a
    /// shotgun's pellets strike together: dealt one by one, the game's hurt cooldown would let only the first count):
    /// (body, shooter, damage, push).
    struck: Vec<(EntityRef, u128, f32, [f64; 3])>,
    /// When each player's next shot is due (ticks): a shot may come no sooner than `SHOT_SLACK` before it, and
    /// moves it on by the gun's interval.
    next_shot: HashMap<u128, f64>,
    reloads: HashMap<u128, Reload>,
    /// A magazine just put into an empty gun by hand (the inventory, the weapon panel): it is racked when due
    /// (once the magazine has gone in), a round into the chamber.
    rack_soon: Vec<(u128, u64)>,
    loading: HashMap<u128, Loading>,
    bullets: Vec<Bullet>,
    seed: u64,
    /// The wind (blocks a tick, level): it wanders slowly, a breath to a stiff breeze.
    wind: [f64; 3],
    wind_heading: f64,
    wind_speed: f64,
    /// Sounds an inventory click asked for, played the next tick (a click may write nothing through the host).
    sounds: Vec<(u128, &'static str)>,
    /// What the weapon panel asked the next click on the held gun to do, and when.
    panel: HashMap<u128, (Place, u64)>,
    /// Players who switched their laser off.
    laser_off: HashSet<u128>,
    /// Players looking through a night-vision scope.
    night: HashSet<u128>,
    /// What the clients asked, done on the next server tick: a payload arrives while its player's state is
    /// swapped in for the packet, and the player can't be read from inside it.
    actions: Vec<(u128, i32)>,
    /// A creative player's part fitted through the weapon panel, still on their screen's cursor (the creative screen
    /// keeps it): thrown out when the screen closes, it is not dropped. The item's id, and until which tick.
    swallow: HashMap<u128, (&'static str, u64)>,
    /// Players who may have rounds dropped on a magazine in their inventory still to go in, and the tick the next
    /// one is pressed in.
    inv_loading: HashMap<u128, u64>,
}

static SERVER: Mutex<Option<Server>> = Mutex::new(None);

fn server<T>(f: impl FnOnce(&mut Server) -> T) -> T {
    let mut guard = SERVER.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Server::default))
}

/// A random number in -1..1 (xorshift).
fn random(seed: &mut u64) -> f64 {
    if *seed == 0 {
        *seed = 0x9E37_79B9_7F4A_7C15;
    }
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    ((*seed >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
}

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn length(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

// ------------------------------------------------------------------------------------------------ inventory

/// The player's non-empty inventory slots by `Inventory`'s numbers (0..36 main, 36..40 armour, 40 off hand).
/// `inventory_slots` reads them all at once and gives nothing at all when one stack can't be read, such as an
/// item of a mod that is no longer there; then each slot of the player's inventory menu is read on its own and
/// only the unreadable ones are left out.
fn slots(host: &dyn Host, player: PlayerRef) -> Option<Vec<(u32, ItemStack)>> {
    read_slots(host, player).map(|(found, _)| found)
}

/// `slots`, and how many slots could not be read (none when the whole inventory was read at once).
fn read_slots(host: &dyn Host, player: PlayerRef) -> Option<(Vec<(u32, ItemStack)>, usize)> {
    if let Some(all) = player.inventory_slots(host) {
        return Some((all, 0));
    }
    let menu = player.container_menu(host)?;
    let count = menu.slot_count(host)?;
    let mut found = Vec::new();
    let mut unreadable = 0;
    for i in 0..count {
        let Some(MenuSlotBacking::Player(index)) = menu.slot_backing(host, i) else { continue };
        match menu.slot(host, i) {
            Some(Some(stack)) => found.push((index as u32, stack)),
            Some(None) => {}
            None => unreadable += 1,
        }
    }
    found.sort_by_key(|(slot, _)| *slot);
    found.dedup_by_key(|(slot, _)| *slot);
    if !SLOT_BY_SLOT_NOTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        crate::debug::note(format!(
            "inventory: read slot by slot, {} stacks, {unreadable} unreadable",
            found.len()
        ));
    }
    Some((found, unreadable))
}

/// Whether `stack` goes into the player's main inventory whole: an empty slot, or rounds onto rounds with room.
fn has_room(host: &dyn Host, player: PlayerRef, stack: &ItemStack) -> bool {
    let Some((found, unreadable)) = read_slots(host, player) else { return false };
    let main: Vec<&(u32, ItemStack)> = found.iter().filter(|(slot, _)| *slot < 36).collect();
    if main.len() + unreadable < 36 {
        return true;
    }
    let ammo = keys().is_some_and(|k| k.guns.iter().any(|g| g.ammo == stack.item()));
    ammo && main.iter().any(|(_, s)| s.item() == stack.item() && s.count() + stack.count() <= 64)
}

/// Gives back what came off or out of the gun: into the inventory. Where it has no room, a creative player's is let
/// go (creative has them all) rather than dropped at their feet; anyone else's drops as `/give` drops it.
fn give_back(host: &mut dyn ServerHost, player: PlayerRef, stack: ItemStack) {
    if player.is_creative(&*host) == Some(true) && !has_room(&*host, player, &stack) {
        crate::debug::note("give back: no room in a creative inventory, let go");
        return;
    }
    let _ = player.give_stack(host, stack);
}

/// The item id of what goes on a place (a magazine of `kind`): the one the creative screen's packets name.
fn place_item_id(gun: usize, place: Place, kind: usize) -> &'static str {
    match place {
        Place::Magazine => MAGAZINES[kind].item,
        Place::Chamber => GUNS[gun].ammo,
        Place::Optic => "gunworks:red_dot",
        Place::Muzzle if !GUNS[gun].rifle => "gunworks:suppressor",
        Place::Muzzle if GUNS[gun].eastern => "gunworks:east_suppressor",
        Place::Muzzle => "gunworks:rifle_suppressor",
        Place::Rail if GUNS[gun].adapter => "gunworks:ak_rail_adapter",
        Place::Rail => "gunworks:laser",
    }
}

/// A creative player sets a slot from the creative screen: the part just fitted through the weapon panel, thrown
/// out of the screen from the cursor where it stayed, is not dropped. Put into a slot by hand, it is kept.
pub fn creative_slot(_host: &mut dyn ServerHost, e: &mut CreativeSlotEvent<'_>) -> Flow {
    let now = server(|s| s.tick);
    let Some((item, until)) = server(|s| s.swallow.get(&e.player).copied()) else { return Flow::Continue };
    if now > until {
        server(|s| s.swallow.remove(&e.player));
        return Flow::Continue;
    }
    if e.item != item {
        return Flow::Continue;
    }
    server(|s| s.swallow.remove(&e.player));
    if e.slot < 0 {
        crate::debug::note(format!("creative: the fitted {item} left on the cursor is not dropped"));
        e.cancelled = true;
        return Flow::Cancel;
    }
    Flow::Continue
}

static SLOT_BY_SLOT_NOTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The player's selected hotbar slot and the stack in it.
pub fn held(host: &dyn Host, player: PlayerRef) -> Option<(u32, ItemStack)> {
    let slot = player.selected_slot(host)? as u32;
    let stack = slots(host, player)?.into_iter().find(|(s, _)| *s == slot)?.1;
    Some((slot, stack))
}

/// Where a magazine for a reload came from: an inventory slot, or a place in the worn gear's pouches.
#[derive(Clone, Copy, Debug)]
enum MagFrom {
    Slot(u32),
    Gear(crate::gear_server::GearPos),
}

/// The fullest of the player's loaded magazines that `gun` takes (main inventory, then the pouches of their vest,
/// belt and pack): where it is, the stack, which magazine it is and its rounds.
fn best_magazine(host: &mut dyn ServerHost, player: PlayerRef, gun: usize) -> Option<(MagFrom, ItemStack, usize, i32)> {
    let mut found: Vec<(MagFrom, ItemStack, i64)> = slots(&*host, player)?
        .into_iter()
        .filter(|(slot, _)| *slot < 36)
        .map(|(slot, s)| (MagFrom::Slot(slot), s, -(slot as i64)))
        .collect();
    found.extend(
        crate::gear_server::carried(host, player)
            .into_iter()
            .map(|(p, s)| (MagFrom::Gear(p), s, -1000 - (p.wear * 100 + p.index) as i64)),
    );
    found
        .into_iter()
        .filter_map(|(from, s, order)| {
            let kind = crate::magazine_index(&s).filter(|kind| crate::takes(gun, *kind))?;
            let n = data::mag_total(&s, MAGAZINES[kind].capacity);
            Some((from, s, kind, n, order))
        })
        .filter(|(_, _, _, n, _)| *n > 0)
        // The one that feeds most (a coupled one, its fuller half), the fuller on a tie, the inventory's first.
        .max_by_key(|(_, s, kind, n, order)| (data::mag_feeds(s, *kind), *n, *order))
        .map(|(from, s, kind, n, _)| (from, s, kind, n))
}

/// A slot holding rounds of the kind `ammo`.
fn ammo_slot(host: &dyn Host, player: PlayerRef, ammo: ItemKey) -> Option<(u32, ItemStack)> {
    slots(host, player)?.into_iter().find(|(slot, s)| *slot < 36 && s.item() == ammo)
}

/// The rounds gun `gun` fires.
fn gun_ammo(gun: usize) -> Option<ItemKey> {
    Some(keys()?.guns[gun].ammo)
}

// ------------------------------------------------------------------------------------------------ actions

pub fn on_action(code: i32, ctx: &mut dyn IPayloadContext) -> Result<(), String> {
    let player = ctx.player().map_err(|_| {
        crate::debug::note(format!("server: action {code} without a player"));
        "no player".to_owned()
    })?;
    let uuid = player.uuid();
    crate::debug::note(format!("server: action {code} arrived"));
    // Where the weapon panel points needs no player read, and the inventory click that follows comes before the
    // tick: it is kept at once.
    if let Some(place) = (PANEL_TARGET..PANEL_TARGET + 5).contains(&code).then(|| Place::from(code - PANEL_TARGET)).flatten() {
        server(|s| {
            let now = s.tick;
            s.panel.insert(uuid, (place, now));
        });
        return Ok(());
    }
    server(|s| s.actions.push((uuid, code)));
    Ok(())
}

/// One action a client asked for, on the server tick.
fn act(host: &mut dyn ServerHost, player: PlayerRef, code: i32) {
    match code {
        FIRE_HIP | FIRE_AIMED => fire(host, player, code == FIRE_AIMED, None),
        _ if let Some((aimed, yaw, pitch)) = fire_decode(code) => fire(host, player, aimed, Some([yaw, pitch])),
        RELOAD => start_reload(host, player),
        crate::gear_server::OPEN => crate::gear_server::on_open(host, player),
        CHAMBER => start_chamber(host, player),
        LOAD | UNLOAD => start_loading(host, player, code == UNLOAD),
        LOAD_STOP => {
            if let Some(uuid) = player.entity().uuid(host) {
                server(|s| s.loading.remove(&uuid));
            }
        }
        SELECT_SEMI => select(host, player, FireMode::Semi),
        SELECT_AUTO => select(host, player, FireMode::Auto),
        SELECT_BURST => select(host, player, FireMode::Burst),
        ZERO_UP | ZERO_DOWN => zero(host, player, code == ZERO_UP),
        NIGHT_ON | NIGHT_OFF => {
            if let Some(uuid) = player.entity().uuid(host) {
                server(|s| {
                    if code == NIGHT_ON {
                        s.night.insert(uuid);
                    } else {
                        s.night.remove(&uuid);
                    }
                });
                if code == NIGHT_ON {
                    crate::nv::scope(host, player);
                } else if !crate::nv::goggles_down(uuid) {
                    // Only the scope's own night vision goes (not a potion's, nor the goggles').
                    crate::nv::take_night_vision(host, player);
                }
            }
        }
        crate::nv::TOGGLE => crate::nv::toggle(host, player),
        LASER_ON | LASER_OFF => {
            if let Some(uuid) = player.entity().uuid(host) {
                server(|s| {
                    if code == LASER_OFF {
                        s.laser_off.insert(uuid);
                    } else {
                        s.laser_off.remove(&uuid);
                    }
                });
            }
        }
        c if (PANEL_TARGET..PANEL_TARGET + 5).contains(&c) => {
            if let (Some(place), Some(uuid)) = (Place::from(c - PANEL_TARGET), player.entity().uuid(host)) {
                server(|s| {
                    let now = s.tick;
                    s.panel.insert(uuid, (place, now));
                });
            }
        }
        c if (PANEL_AUTO..PANEL_AUTO + 5).contains(&c) => {
            if let Some(place) = Place::from(c - PANEL_AUTO) {
                let _ = panel_fit(host, player, place, None);
            }
        }
        c if (PANEL_DETACH..PANEL_DETACH + 5).contains(&c) => {
            if let Some(place) = Place::from(c - PANEL_DETACH) {
                panel_take(host, player, place);
            }
        }
        c if (PANEL_CREATIVE..PANEL_CREATIVE + 1000 * MAGAZINES.len() as i32).contains(&c) => {
            let c = c - PANEL_CREATIVE;
            let (kind, c) = ((c / 1000) as usize, c % 1000);
            if let Some(place) = Place::from(c / 100)
                && player.is_creative(&*host) == Some(true)
                && let Some(gi) = held(&*host, player).and_then(|(_, stack)| crate::gun_index(&stack))
                && panel_fit(host, player, place, Some((kind, c % 100)))
            {
                // The creative screen still has the part on its cursor: not dropped when the screen closes.
                let item = place_item_id(gi, place, kind);
                server(|s| {
                    let until = s.tick + 6000;
                    s.swallow.insert(player.uuid(), (item, until));
                });
                crate::debug::note(format!("creative: {item} fitted from the panel"));
            }
        }
        _ => {}
    }
}

/// The fire selector of the gun in hand, if it has one and that setting.
fn select(host: &mut dyn ServerHost, player: PlayerRef, mode: FireMode) {
    let Some((slot, stack)) = held(&*host, player) else { return };
    let Some(gi) = crate::gun_index(&stack).filter(|gi| GUNS[*gi].modes.contains(&mode)) else { return };
    if data::fire_mode(&stack, GUNS[gi]) != mode {
        crate::debug::note(format!("select: {} {mode:?}", GUNS[gi].item));
        let _ = player.set_inventory_slot(host, slot, Some(data::with_fire_mode(&stack, mode)));
    }
}

/// The zeroing of the gun in hand, a step farther or nearer (a pistol's stays).
fn zero(host: &mut dyn ServerHost, player: PlayerRef, up: bool) {
    let Some((slot, stack)) = held(&*host, player) else { return };
    let Some(gi) = crate::gun_index(&stack) else { return };
    let gun = GUNS[gi];
    let optic = data::kit(&stack).optic();
    let Some(to) = guns::zero_step(gun, optic, data::zero(&stack, gun), up) else { return };
    if data::stored_zero(&stack) != Some(to) {
        crate::debug::note(format!("zero: {} {to} m", gun.item));
        let _ = player.set_inventory_slot(host, slot, Some(data::with_zero(&stack, to)));
    }
}

fn fire(host: &mut dyn ServerHost, player: PlayerRef, aimed: bool, looked: Option<[f32; 2]>) {
    let Some((slot, stack)) = held(&*host, player) else {
        crate::debug::note(format!(
            "fire: nothing held (selected {:?}, slots {:?})",
            player.selected_slot(&*host),
            slots(&*host, player).map(|v| v.len())
        ));
        return;
    };
    let Some(gi) = crate::gun_index(&stack) else {
        crate::debug::note(format!("fire: slot {slot} holds no gun"));
        return;
    };
    let gun = GUNS[gi];
    let shooter = player.entity();
    let Some(uuid) = shooter.uuid(host) else { return };
    if let Some(r) = server(|s| s.reloads.get(&uuid).copied()) {
        crate::debug::note(format!("fire: still reloading ({:?} since tick {})", r.kind, r.start));
        return;
    }
    // As fast as the gun fires (on automatic, its cadence), give or take the network's bunching.
    let cycles = data::fire_mode(&stack, gun).cycles();
    let interval = if cycles { gun.auto_interval as f64 } else { gun.interval as f64 };
    let ready = server(|s| {
        let now = s.tick as f64;
        let due = s.next_shot.get(&uuid).copied().unwrap_or(0.0);
        if due > now + SHOT_SLACK {
            crate::debug::note(format!("fire: too soon, tick {now} before {due}"));
            return false;
        }
        s.next_shot.insert(uuid, due.max(now) + interval);
        true
    });
    if !ready {
        return;
    }
    // The view the client sent is taken only near the one the server has (the kick it adds after the shot, and a
    // tick's turning): a client can't aim one way and look another.
    let server_view = shooter.rotation(&*host);
    let looked = looked.filter(|[y, p]| {
        server_view.is_none_or(|[sy, sp]| {
            let dy = ((y - sy + 540.0).rem_euclid(360.0) - 180.0).abs();
            let reach = 8.0 + 3.0 * gun.kick_up;
            dy <= reach && (p - sp).abs() <= reach
        })
    });
    let (Some(level), Some(eye), Some([yaw, pitch])) =
        (player.level(&*host), shooter.eye_position(&*host), looked.or(server_view))
    else {
        crate::debug::note("fire: no level, eye or rotation");
        return;
    };
    let state = data::gun_state(&stack);
    crate::debug::note(format!("fire: {state:?}"));
    let Some(after) = data::shot(gun, state) else {
        let _ = level.play_sound(host, "gunworks:dry_fire", eye, SoundSource::Players, 1.0, 1.0, Some(player));
        return;
    };
    let _ = player.set_inventory_slot(host, slot, Some(data::with_gun_state(&stack, after)));
    // The last round of a coupled magazine's half: the pair is flipped over to the other at once, as a reload.
    let auto_flip = after.locked && after.mag == Some(0) && after.can_flip();

    // The bullet, where the barrel points, give or take the hands' wobble and the gun's own dispersion. Crouched,
    // the hands are steadier.
    let moving = shooter.delta_movement(&*host).is_some_and(|v| v[0].hypot(v[2]) > 0.08);
    let crouched = shooter.is_crouching(&*host).unwrap_or(false);
    let kit = data::kit(&stack);
    let laser = kit.laser && !gun.adapter && !server(|s| s.laser_off.contains(&uuid));
    // A red dot is quicker and steadier on the target than iron sights; from the hip, the laser's dot shows where
    // the gun points.
    let aid = if aimed {
        if kit.has_optic() { 0.8 } else { 1.0 }
    } else if laser {
        0.55
    } else {
        1.0
    };
    let hands = if aimed { gun.ads_spread } else { gun.hip_spread } * if crouched { 0.6 } else { 1.0 } * aid;
    let spread = hands + if moving { gun.move_spread } else { 0.0 };
    let (dy, dp, jitter, gust) = server(|s| {
        let r = spread * (random(&mut s.seed).abs().sqrt() as f32);
        let a = random(&mut s.seed) as f32 * PI;
        // The dispersion, roughly normal: the sum of three.
        let mut normal = || ((random(&mut s.seed) + random(&mut s.seed) + random(&mut s.seed)) / 3.0) as f32;
        let (nx, ny) = (normal(), normal());
        let d = gun.dispersion;
        let gust = 1.0 + random(&mut s.seed) * 0.35;
        (r * a.cos() + nx * d, r * a.sin() + ny * d, 1.0 + random(&mut s.seed) as f32 * 0.04, gust)
    });
    // The bore is below the sights and pointed up through their line, to meet it again at the zero it is set to.
    let up = guns::direction(yaw, pitch - 90.0);
    let height = if kit.has_optic() { gun.optic_height } else { gun.sight_height };
    let rise = guns::zero_angle(gun, height, data::zero(&stack, gun)).to_degrees() as f32;
    crate::debug::note(format!("fire: from {eye:.2?} looking {yaw:.2} {pitch:.2}, zeroed {} m, bore {rise:.3}° up", data::zero(&stack, gun)));
    let start = [eye[0] - up[0] * height, eye[1] - up[1] * height, eye[2] - up[2] * height];
    // A shotgun's pellets spread over a cone about where the barrel points, each a bullet of its own.
    for _ in 0..gun.pellets.max(1) {
        let (ey, ep) = if gun.pellets > 1 {
            server(|s| {
                let r = gun.pellet_spread / 2.0 * (random(&mut s.seed).abs().sqrt() as f32);
                let a = random(&mut s.seed) as f32 * PI;
                (r * a.cos(), r * a.sin())
            })
        } else {
            (0.0, 0.0)
        };
        let dir = guns::direction(yaw + dy + ey, pitch + dp - rise + ep);
        let mut bullet = Bullet { shooter: uuid, gun: gi, pos: start, vel: dir.map(|k| k * gun.speed), gust, age: 0, through: [u32::MAX; 4] };
        // Its first stretch now, so a target at arm's length is hit this tick.
        if step(host, &mut bullet) {
            server(|s| s.bullets.push(bullet));
        }
    }

    // Everyone else hears it where it is (a suppressed shot not half as far); the shooter's client played it at once.
    let (plain, quiet) = guns::shot_sounds(gun);
    let (sound, volume) = if kit.muzzle { (quiet, 2.0) } else { (plain, 6.0) };
    let (volume, tone) = (volume * gun.shot_volume, jitter);
    let _ = level.play_sound(host, sound, eye, SoundSource::Players, volume, tone, Some(player));
    if let Some(k) = keys() {
        let look = guns::direction(yaw, pitch);
        let right = [-look[2], 0.0, look[0]];
        let muzzle = [
            eye[0] + look[0] * 0.75 + right[0] * 0.12,
            eye[1] + look[1] * 0.75 - 0.12,
            eye[2] + look[2] * 0.75 + right[2] * 0.12,
        ];
        let puffs = if kit.muzzle { 1 } else { 2 };
        let _ = level.send_particles(host, &ParticleOptions::simple(k.smoke), None, muzzle, [0.02; 3], 0.01, puffs);
    }
    if auto_flip {
        crate::debug::note("fire: half empty, the coupled magazine flips over");
        start_reload(host, player);
    }
    // A bolt or a pump is worked at once, as DayZ's player does: the spent case out, the next round in.
    if gun.action.manual() && after.mag.is_some_and(|n| n > 0) {
        start_chamber(host, player);
    }
}

/// Moves a bullet one tick: false once it hit something or flew its life. Its path over the tick is the straight
/// line between where gravity has it at both ends (the drop exact at each tick, as `y = v t - g t² / 2`).
fn step(host: &mut dyn ServerHost, b: &mut Bullet) -> bool {
    let gun = GUNS[b.gun];
    let Some(player) = host.player(b.shooter) else { return false };
    let shooter = player.entity();
    let Some(level) = player.level(&*host) else { return false };
    let to = add(b.pos, [b.vel[0], b.vel[1] - 0.5 * gun.gravity, b.vel[2]]);
    let block = level.clip_old(&*host, b.pos, to, ClipBlock::Collider, ClipFluid::None).filter(|h| !h.miss);
    let stop = block.map(|h| h.location).unwrap_or(to);
    let mut hits: Vec<EntityRayHit> = level
        .ray_trace_entities(&*host, b.pos, stop, 0.05, Some(shooter))
        .unwrap_or_default()
        .into_iter()
        .filter(|h| {
            let kind = h.entity.kind(&*host).and_then(|k| k.id(&*host));
            !NOT_TARGETS.contains(&kind.as_ref().map_or("", |k| k.as_str())) && !b.through.contains(&h.entity.id())
        })
        .collect();
    hits.sort_by(|a, c| a.distance.total_cmp(&c.distance));
    // Each body along the path in turn: a round with energy left after one goes on into the next (`passes_through`).
    for h in hits {
        let kind = h.entity.kind(&*host).and_then(|k| k.id(&*host)).map(|k| k.to_string()).unwrap_or_default();
        if kind.starts_with("helicopters:") {
            // The Helicopters mod's helicopter (or a seat in it): it takes the hit itself, where it struck, from an
            // attachment it reads (its own hull decides whether the round went into the airframe).
            let damage = guns::damage_at(gun, length(b.vel));
            let at = h.location;
            if let Some(key) = crate::HITS.get() {
                let holder = Holder::Entity(h.entity.id());
                let mut list = key.get_existing(host, holder, |c| c.cloned()).ok().flatten().unwrap_or_default();
                let mut v = match list.get(&"v".into()) {
                    Some(Tag::LongArray(v)) => v.clone(),
                    _ => Vec::new(),
                };
                v.extend([damage as f64, at[0], at[1], at[2], b.vel[0], b.vel[1], b.vel[2]].map(|x| x.to_bits() as i64));
                list.insert("v".into(), Tag::LongArray(v));
                let _ = key.set(host, holder, list);
            }
            hit_block_sound(host, level, at);
            return false;
        }
        let stopped = hit_entity(host, player, level, gun, h, b.vel);
        let width = h.entity.dimensions(&*host).map_or(0.6, |d| d[0]);
        let speed = length(b.vel);
        match guns::passes_through(gun, speed, width).filter(|_| !stopped) {
            Some(left) => {
                crate::debug::note(format!("hit: through a {kind} ({width:.1} wide), {:.0} -> {:.0} m/s", speed * 20.0, left * 20.0));
                b.vel = b.vel.map(|v| v * left / speed.max(1e-9));
                if let Some(free) = b.through.iter_mut().find(|t| **t == u32::MAX) {
                    *free = h.entity.id();
                } else {
                    return false;
                }
            }
            None => return false,
        }
    }
    if let Some(h) = block {
        hit_block(host, level, h);
        return false;
    }
    b.pos = to;
    b.vel[1] -= gun.gravity;
    // Drag, on the speed through the air: it slows the bullet and carries it with the wind.
    let wind = server(|s| s.wind).map(|w| w * b.gust);
    let rel = [b.vel[0] - wind[0], b.vel[1] - wind[1], b.vel[2] - wind[2]];
    let keep = (-length(rel) / gun.drag_length).exp();
    b.vel = [wind[0] + rel[0] * keep, wind[1] + rel[1] * keep, wind[2] + rel[2] * keep];
    b.age += 1;
    b.age < gun.life
}

fn hit_entity(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    gun: &Gun,
    h: EntityRayHit,
    vel: [f64; 3],
) -> bool {
    let e = h.entity;
    let head = e.eye_position(&*host).is_some_and(|eye| h.location[1] >= eye[1] - 0.22);
    let speed = length(vel);
    let damage = guns::damage_at(gun, speed) * if head { gun.headshot } else { 1.0 };
    // A player's helmet or plates stop most of it (and wear); the plates cover the torso, not the legs.
    let target = e.uuid(host).and_then(|u| host.player(u));
    let torso = e.position(&*host).is_some_and(|feet| h.location[1] >= feet[1] + 0.72);
    // (A round stopped by a helmet or plates goes no further.)
    let mut stopped = false;
    let damage = match target {
        Some(target) if head || torso => {
            let left = crate::gear_server::armour(host, target, head, damage);
            stopped = left < damage * 0.99;
            left
        }
        _ => damage,
    };
    crate::debug::note(format!("hit: entity {} head {head} damage {damage:.1} at {:.0} m/s", e.id(), speed * 20.0));
    // Dealt at the tick's end with the others striking it now (`deal_struck`). (A shotgun's pellets share the shove
    // of one shot.)
    let n = speed.max(1e-6);
    let k = gun.knockback / gun.pellets.max(1) as f64;
    let push = [vel[0] / n * k, 0.0, vel[2] / n * k];
    if let Some(shooter) = player.entity().uuid(host) {
        server(|s| match s.struck.iter_mut().find(|(b, p, _, _)| *b == e && *p == shooter) {
            Some(hit) => {
                hit.2 += damage;
                hit.3 = add(hit.3, push);
            }
            None => s.struck.push((e, shooter, damage, push)),
        });
    }
    if let Some(k) = keys() {
        let _ = level.send_particles(host, &ParticleOptions::simple(k.crit), None, h.location, [0.1; 3], 0.2, 6);
        let _ = level.send_particles(host, &ParticleOptions::simple(k.damage), None, h.location, [0.1; 3], 0.1, 1);
    }
    stopped
}

/// This tick's hits, one hurt a body and shooter with all their damage.
fn deal_struck(host: &mut dyn ServerHost) {
    for (e, shooter, damage, push) in server(|s| std::mem::take(&mut s.struck)) {
        let source = host.player(shooter).map(|p| p.entity());
        // No grace ticks after a hit: every shot counts.
        let _ = e.set_invulnerable_time(host, 0);
        let before = e.delta_movement(&*host);
        let hurt = e.hurt(host, "minecraft:arrow", damage, None, source);
        crate::debug::note(format!("hit: entity {} takes {damage:.1} -> {hurt:?}", e.id()));
        // The hurt's own knockback (an arrow's) is far more than a bullet gives: the body keeps moving as it was,
        // nudged a little along the shot. (A player keeps the game's.)
        if hurt == Some(true)
            && let Some(v) = before
        {
            let _ = e.set_delta_movement(host, [v[0] + push[0], v[1], v[2] + push[2]]);
            let _ = e.sync_velocity(host);
        }
    }
}

/// A round striking metal that isn't a block (a helicopter): sparks and the impact.
fn hit_block_sound(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3]) {
    if let Some(k) = keys() {
        let _ = level.send_particles(host, &ParticleOptions::simple(k.crit), None, at, [0.1; 3], 0.2, 6);
    }
    let _ = level.play_sound(host, "gunworks:impact", at, SoundSource::Players, 1.0, 1.3, None);
}

fn hit_block(host: &mut dyn ServerHost, level: LevelRef, h: ClipHit) {
    crate::debug::note(format!("hit: block at {:.2?}", h.location));
    if let (Some(k), Some(state)) = (keys(), level.block_state(&*host, h.block)) {
        let _ = level.send_particles(host, &ParticleOptions::simple(k.block), Some(state), h.location, [0.04; 3], 0.15, 8);
        let _ = level.send_particles(host, &ParticleOptions::simple(k.smoke), None, h.location, [0.03; 3], 0.01, 2);
    }
    let _ = level.play_sound(host, "gunworks:impact", h.location, SoundSource::Players, 1.0, 1.0, None);
}

// ------------------------------------------------------------------------------------------------ reloading

fn start_reload(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some((slot, stack)) = held(&*host, player) else { return };
    // A gun fed from magazines, whatever works its bolt (a bolt action's too).
    let Some(gi) = crate::gun_index(&stack).filter(|gi| GUNS[*gi].action.chambers() && GUNS[*gi].cylinder == 0) else {
        return;
    };
    let Some(uuid) = player.entity().uuid(host) else { return };
    if server(|s| s.reloads.contains_key(&uuid)) {
        return;
    }
    let state = data::gun_state(&stack);
    if state.mag == Some(data::feed_capacity(state.kind)) && state.chamber {
        return;
    }
    // A coupled magazine with more in its other half is flipped over, not changed.
    if state.can_flip() {
        crate::debug::note(format!("reload: flip starts ({state:?})"));
        let kind = if state.chamber { ReloadKind::Tactical } else { ReloadKind::Empty };
        server(|s| {
            let start = s.tick;
            s.reloads.insert(uuid, Reload { slot, gun: gi, kind, start, flip: true, taken: None });
            s.loading.remove(&uuid);
        });
        send_event(host, player, if kind == ReloadKind::Tactical { Event::FlipTactical } else { Event::FlipEmpty });
        return;
    }
    let worth = best_magazine(host, player, gi)
        .is_some_and(|(_, mag, kind, _)| data::mag_feeds(&mag, kind) > state.mag.unwrap_or(-1) || !state.chamber);
    if !worth {
        crate::debug::note(format!("reload: no better magazine ({state:?})"));
        send_event(host, player, Event::NoMagazine);
        return;
    }
    crate::debug::note(format!("reload: starts ({state:?})"));
    let kind = if state.chamber { ReloadKind::Tactical } else { ReloadKind::Empty };
    server(|s| {
        let start = s.tick;
        s.reloads.insert(uuid, Reload { slot, gun: gi, kind, start, flip: false, taken: None });
        s.loading.remove(&uuid);
    });
    send_event(host, player, if kind == ReloadKind::Tactical { Event::ReloadTactical } else { Event::ReloadEmpty });
}

/// After a magazine went into the gun by hand (`stack` the gun after): an empty chamber with rounds to feed it is
/// racked shortly, with its animation, as one would.
fn rack_after_mag_in(player: u128, stack: &ItemStack) {
    let state = data::gun_state(stack);
    if crate::gun_index(stack).is_some() && !state.chamber && state.mag.is_some_and(|n| n > 0) {
        server(|s| {
            let due = s.tick + RACK_AFTER_MAG;
            s.rack_soon.retain(|(p, _)| *p != player);
            s.rack_soon.push((player, due));
        });
    }
}

/// Ticks from a magazine going in by hand to the rack (its attach animation over).
const RACK_AFTER_MAG: u64 = 10;

fn tick_rack_soon(host: &mut dyn ServerHost, now: u64) {
    let due: Vec<u128> = server(|s| {
        let (go, wait): (Vec<_>, Vec<_>) = s.rack_soon.drain(..).partition(|(_, at)| now >= *at);
        s.rack_soon = wait;
        go.into_iter().map(|(p, _)| p).collect()
    });
    for p in due {
        let Some(player) = host.player(p) else { continue };
        // Still the gun in hand, still with nothing chambered.
        let ready = held(&*host, player).is_some_and(|(_, st)| {
            let state = data::gun_state(&st);
            crate::gun_index(&st).is_some() && !state.chamber && state.mag.is_some_and(|n| n > 0)
        });
        if ready {
            start_chamber(host, player);
        }
    }
}

/// Tap R: rack the slide (the chambered round out, the next in from the magazine), or with nothing in the magazine
/// put a loose round into the empty chamber.
fn start_chamber(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some((slot, stack)) = held(&*host, player) else { return };
    let Some(gi) = crate::gun_index(&stack).filter(|gi| GUNS[*gi].action.chambers()) else { return };
    let Some(uuid) = player.entity().uuid(host) else { return };
    if server(|s| s.reloads.contains_key(&uuid)) {
        return;
    }
    let state = data::gun_state(&stack);
    let kind = if state.mag.is_some_and(|n| n > 0) || state.chamber {
        ReloadKind::Rack
    } else if gun_ammo(gi).and_then(|ammo| ammo_slot(&*host, player, ammo)).is_some() {
        ReloadKind::Single
    } else {
        crate::debug::note("chamber: no rounds");
        send_event(host, player, Event::NoRounds);
        return;
    };
    crate::debug::note(format!("chamber: {kind:?} starts ({state:?})"));
    server(|s| {
        let start = s.tick;
        s.reloads.insert(uuid, Reload { slot, gun: gi, kind, start, flip: false, taken: None });
        s.loading.remove(&uuid);
    });
    let event = match kind {
        ReloadKind::Single => Event::Single,
        _ if state.chamber => Event::RackLive,
        _ => Event::Rack,
    };
    send_event(host, player, event);
}

fn tick_reloads(host: &mut dyn ServerHost, now: u64) {
    let list: Vec<(u128, Reload)> = server(|s| s.reloads.iter().map(|(u, r)| (*u, *r)).collect());
    for (uuid, r) in list {
        let gun = GUNS[r.gun];
        let Some(player) = host.player(uuid) else {
            server(|s| s.reloads.remove(&uuid));
            continue;
        };
        let still = held(&*host, player).filter(|(slot, s)| *slot == r.slot && crate::gun_index(s) == Some(r.gun));
        let Some((slot, stack)) = still else {
            server(|s| s.reloads.remove(&uuid));
            if let Some(taken) = r.taken {
                put_back_taken(host, player, taken);
            }
            send_event(host, player, Event::ReloadCancel);
            continue;
        };
        let elapsed = now.saturating_sub(r.start);
        if let (Some(level), Some(at), Some(sound)) =
            (player.level(&*host), player.entity().eye_position(&*host), r.kind.sound(gun, elapsed))
        {
            // (A pump's chick-chick carries far.)
            let volume = if gun.action == crate::guns::Action::Pump { 2.0 } else { 1.0 };
            let _ = level.play_sound(host, sound, at, SoundSource::Players, volume, 1.0, None);
        }
        // The hand goes for the new magazine (as the old one comes out): it leaves the inventory now, not when the
        // reload is done, so the inventory shows where it is.
        let mut r = r;
        if matches!(r.kind, ReloadKind::Tactical | ReloadKind::Empty)
            && !r.flip
            && r.taken.is_none()
            && elapsed >= gun.sound_mag_out.min(r.kind.done(gun))
        {
            let Some((from, mag, kind, rounds)) = best_magazine(host, player, r.gun) else {
                server(|s| s.reloads.remove(&uuid));
                send_event(host, player, Event::ReloadCancel);
                continue;
            };
            let front = data::mag_front(&mag, kind);
            match from {
                MagFrom::Slot(s) => {
                    let _ = player.set_inventory_slot(host, s, None);
                }
                MagFrom::Gear(p) => {
                    crate::gear_server::put(host, player, p, None);
                }
            }
            r.taken = Some((from, kind, rounds, front));
            server(|s| {
                if let Some(live) = s.reloads.get_mut(&uuid) {
                    live.taken = r.taken;
                }
            });
        }
        if elapsed < r.kind.done(gun) {
            continue;
        }
        crate::debug::note(format!("reload: {:?} done after {elapsed} ticks", r.kind));
        server(|s| s.reloads.remove(&uuid));
        let state: GunState = data::gun_state(&stack);
        if r.kind == ReloadKind::Rack {
            // The round in the chamber flies out (into the inventory); the next comes up from the magazine.
            let mut after = state;
            match state.mag {
                Some(n) if n > 0 => {
                    after.mag = Some(n - 1);
                    after.chamber = true;
                    after.locked = false;
                }
                Some(_) => {
                    after.chamber = false;
                    after.locked = true;
                }
                None => {
                    after.chamber = false;
                    after.locked = false;
                }
            }
            let _ = player.set_inventory_slot(host, slot, Some(data::with_gun_state(&stack, after)));
            if state.chamber && let Some(k) = keys() {
                give_back(host, player, ItemStack::of(k.guns[r.gun].ammo));
            }
            send_event(host, player, Event::ReloadDone);
            continue;
        }
        if r.kind == ReloadKind::Single {
            match gun_ammo(r.gun).and_then(|ammo| ammo_slot(&*host, player, ammo)) {
                Some((ammo_slot, ammo)) if !state.chamber => {
                    let _ = player.set_inventory_slot(host, ammo_slot, ammo.shrink(1));
                    let after = GunState { chamber: true, locked: false, ..state };
                    let _ = player.set_inventory_slot(host, slot, Some(data::with_gun_state(&stack, after)));
                    send_event(host, player, Event::ReloadDone);
                }
                _ => send_event(host, player, Event::ReloadCancel),
            }
            continue;
        }
        // A coupled magazine flipped over: the other half feeds.
        if r.flip {
            if state.can_flip() {
                let _ = player.set_inventory_slot(host, slot, Some(data::with_gun_state(&stack, state.flipped_over())));
                send_event(host, player, Event::ReloadDone);
            } else {
                send_event(host, player, Event::ReloadCancel);
            }
            continue;
        }
        // The swap: the magazine taken goes in, the one in the gun back to the inventory.
        let Some((from, kind, rounds, front)) = r.taken else {
            send_event(host, player, Event::ReloadCancel);
            continue;
        };
        let _ = player.set_inventory_slot(host, slot, Some(data::with_gun_state(&stack, state.inserted(kind, rounds, front))));
        if let Some(old) = keys().and_then(|k| magazine_of(k, &state)) {
            // Taken from a pouch, the old one goes into its place there (as DayZ swaps them).
            match from {
                MagFrom::Gear(p) => {
                    crate::gear_server::put(host, player, p, Some(old));
                }
                MagFrom::Slot(_) => give_back(host, player, old),
            }
        }
        send_event(host, player, Event::ReloadDone);
    }
}

/// A reload stopped after it took the new magazine: the magazine goes back where it came from (into the
/// inventory, if that place has been filled meanwhile).
fn put_back_taken(host: &mut dyn ServerHost, player: PlayerRef, (from, kind, rounds, front): (MagFrom, usize, i32, i32)) {
    let Some(k) = keys() else { return };
    let mag = magazine(k, kind, rounds);
    let mag = if MAGAZINES[kind].coupled { data::with_mag_front(&mag, front) } else { mag };
    let free = match from {
        MagFrom::Slot(s) => slots(&*host, player).is_some_and(|all| !all.iter().any(|(at, _)| *at == s)),
        MagFrom::Gear(_) => false,
    };
    match from {
        MagFrom::Slot(s) if free => {
            let _ = player.set_inventory_slot(host, s, Some(mag));
        }
        _ => give_back(host, player, mag),
    }
}

// ------------------------------------------------------------------------------------------------ magazines

/// What is loaded round by round in the hand: a magazine, or a revolver's cylinder. Its capacity, rounds, and the
/// ticks a round takes to go in or come out.
/// A round pressed into magazine `mi`.
fn mag_load_sound(mi: usize) -> &'static str {
    if MAGAZINES[mi].rifle { "gunworks:rifle_round_in" } else { "gunworks:round_in" }
}

#[derive(Clone, Copy)]
enum Feed {
    Magazine(usize),
    Cylinder(usize),
}

impl Feed {
    /// The sound of one round going in: into a pistol's or a rifle's magazine, or into this gun by hand (a shell into
    /// a tube or a chamber, a round into a revolver's cylinder or down into a fixed magazine).
    fn load_sound(&self) -> &'static str {
        match *self {
            Feed::Magazine(mi) => mag_load_sound(mi),
            Feed::Cylinder(gi) => guns::gun_sounds(GUNS[gi].model).map_or("gunworks:round_in", |s| s.load),
        }
    }

    fn of(stack: &ItemStack) -> Option<Feed> {
        if let Some(mi) = crate::magazine_index(stack) {
            return Some(Feed::Magazine(mi));
        }
        // Rounds loaded straight into the gun: a revolver's cylinder, a break action's barrels, a fixed magazine.
        crate::gun_index(stack).filter(|gi| GUNS[*gi].cylinder > 0).map(Feed::Cylinder)
    }

    /// What it holds full: a fixed magazine one more in the chamber.
    fn capacity(self) -> i32 {
        match self {
            Feed::Magazine(mi) => MAGAZINES[mi].capacity,
            Feed::Cylinder(gi) => data::internal_capacity(GUNS[gi]),
        }
    }

    fn rounds(self, stack: &ItemStack) -> i32 {
        match self {
            Feed::Magazine(_) => data::mag_rounds(stack),
            Feed::Cylinder(gi) => data::internal_rounds(GUNS[gi], data::gun_state(stack)),
        }
    }

    fn with_rounds(self, stack: &ItemStack, rounds: i32) -> ItemStack {
        match self {
            Feed::Magazine(_) => data::with_mag_rounds(stack, rounds),
            Feed::Cylinder(gi) => {
                let state = data::gun_state(stack);
                data::with_gun_state(stack, data::with_internal_rounds(GUNS[gi], state, rounds))
            }
        }
    }

    fn ammo(self, k: &crate::Keys) -> ItemKey {
        match self {
            Feed::Magazine(mi) => k.mags[mi].ammo,
            Feed::Cylinder(gi) => k.guns[gi].ammo,
        }
    }

    /// A revolver's chambers go faster than a magazine's spring: a round pushed straight in.
    fn ticks(self, unload: bool) -> u64 {
        match self {
            Feed::Magazine(mi) => if unload { MAGAZINES[mi].unload_ticks } else { MAGAZINES[mi].load_ticks },
            Feed::Cylinder(_) => if unload { crate::guns::CYLINDER_UNLOAD_TICKS } else { crate::guns::CYLINDER_LOAD_TICKS },
        }
    }
}

/// Ticks the hands take to turn a coupled magazine over between its halves, loading or unloading it.
const COUPLED_FLIP_TICKS: u64 = 14;

fn start_loading(host: &mut dyn ServerHost, player: PlayerRef, unload: bool) {
    let Some((slot, stack)) = held(&*host, player) else { return };
    let Some(feed) = Feed::of(&stack) else { return };
    let Some(uuid) = player.entity().uuid(host) else { return };
    // Not while the gun is reloaded or its bolt worked.
    if server(|s| s.reloads.contains_key(&uuid)) {
        return;
    }
    let wait = feed.ticks(unload);
    crate::debug::note(format!("magazine: {} starts, {} rounds", if unload { "unloading" } else { "loading" }, data::mag_rounds(&stack)));
    server(|s| {
        let next = s.tick + wait;
        s.loading.insert(uuid, Loading { slot, unload, next });
    });
}

fn tick_loading(host: &mut dyn ServerHost, now: u64) {
    let list: Vec<(u128, Loading)> = server(|s| s.loading.iter().map(|(u, l)| (*u, *l)).collect());
    for (uuid, l) in list {
        let Some(player) = host.player(uuid) else {
            server(|s| s.loading.remove(&uuid));
            continue;
        };
        let still = held(&*host, player).and_then(|(slot, s)| Feed::of(&s).filter(|_| slot == l.slot).map(|f| (s, f)));
        let Some((stack, feed)) = still else {
            server(|s| s.loading.remove(&uuid));
            continue;
        };
        if now < l.next || server(|s| s.reloads.contains_key(&uuid)) {
            continue;
        }
        let Some(k) = keys() else { continue };
        let (capacity, ammo) = (feed.capacity(), feed.ammo(k));
        let rounds = feed.rounds(&stack);
        // Rounds dropped on it in the inventory take their room already.
        let pending = if matches!(feed, Feed::Magazine(_)) { data::mag_pending(&stack) } else { 0 };
        let (Some(level), Some(at)) = (player.level(&*host), player.entity().eye_position(&*host)) else {
            continue;
        };
        let done = if !l.unload {
            if rounds + pending >= capacity {
                Some(Event::MagazineFull)
            } else if let Some((from, rounds_in)) = ammo_slot(&*host, player, ammo) {
                let _ = player.set_inventory_slot(host, from, rounds_in.shrink(1));
                let _ = player.set_inventory_slot(host, l.slot, Some(feed.with_rounds(&stack, rounds + 1)));
                // The spring tighter with each round: the click a little higher (a drum's, over its 50).
                let pitch = 0.95 + rounds as f32 * 0.18 / capacity as f32;
                let _ = level.play_sound(host, feed.load_sound(), at, SoundSource::Players, 1.0, pitch, None);
                // The first shell laid through an empty pump gun's port: the action snaps shut on it.
                if let Feed::Cylinder(gi) = feed
                    && GUNS[gi].action == crate::guns::Action::Pump
                    && !data::gun_state(&stack).chamber
                    && let Some(snd) = guns::gun_sounds(GUNS[gi].model)
                {
                    let _ = level.play_sound(host, snd.home, at, SoundSource::Players, 1.0, 1.0, None);
                }
                (rounds + pending + 1 >= capacity).then_some(Event::MagazineFull)
            } else {
                Some(Event::NoAmmo)
            }
        } else if rounds <= 0 {
            Some(Event::MagazineEmpty)
        } else {
            let _ = player.set_inventory_slot(host, l.slot, Some(feed.with_rounds(&stack, rounds - 1)));
            give_back(host, player, ItemStack::of(ammo));
            let _ = level.play_sound(host, "gunworks:round_out", at, SoundSource::Players, 1.0, 1.0, None);
            (rounds - 1 <= 0).then_some(Event::MagazineEmpty)
        };
        crate::debug::note(format!("magazine: had {rounds}, ends with {done:?}"));
        // A coupled magazine is two: one half done, the hands turn the pair over before the other.
        let mut flip = 0;
        if let Feed::Magazine(mi) = feed
            && MAGAZINES[mi].coupled
            && done.is_none()
            && let Some((_, after)) = held(&*host, player)
        {
            let half = MAGAZINES[mi].capacity / 2;
            let halves = |st: &ItemStack| {
                let f = data::mag_front(st, mi);
                (f, data::mag_total(st, MAGAZINES[mi].capacity) - f)
            };
            let ((f0, b0), (f1, b1)) = (halves(&stack), halves(&after));
            let switched = if l.unload {
                (f1 == 0 && f0 > 0 && b1 > 0) || (b1 == 0 && b0 > 0 && f1 > 0)
            } else {
                (f1 == half && f0 < half && b1 < half) || (b1 == half && b0 < half && f1 < half)
            };
            if switched {
                flip = COUPLED_FLIP_TICKS;
                let _ = level.play_sound(host, "gunworks:mag_out", at, SoundSource::Players, 0.7, 1.15, None);
                crate::debug::note("magazine: one half done, the pair turned over");
            }
        }
        match done {
            Some(event) => {
                server(|s| s.loading.remove(&uuid));
                send_event(host, player, event);
            }
            None => {
                let wait = feed.ticks(l.unload) + flip;
                server(|s| {
                    if let Some(e) = s.loading.get_mut(&uuid) {
                        e.next = now + wait;
                    }
                });
            }
        }
    }
}

/// What an inventory click does to the stacks: the cursor's and the slot's after it, and the sound it makes. `None`
/// leaves the click to the game.
type Click = Option<(StackResult, StackResult, Option<&'static str>)>;

/// The inventory, as in DayZ:
///
/// - rounds onto a magazine: left click loads all that fit, right click one; a magazine right-clicked onto rounds
///   takes what fits; an empty hand right-clicking a magazine takes one round out;
/// - the gun in hand (its hotbar slot, or the weapon panel beside the inventory, which clicks it): a magazine, a red
///   dot, a suppressor, a laser or a round dropped on it goes on or in (what was there comes off onto the cursor);
///   an empty hand right-clicking it takes the magazine out (or the chambered round), or what the panel pointed at.
///   A gun that is not in hand is an ordinary item.
pub fn stacked_on_other(host: HostSide<'_>, event: &mut ItemStackedOnOtherEvent<'_, '_>) -> Flow {
    let Some(k) = keys() else { return Flow::Continue };
    let e = &*event.click;
    // Anything moved about the inventory may be a magazine with rounds still to go in: looked at from the next tick.
    if let (HostSide::Server(_), Some(player)) = (&host, e.player) {
        track(player);
    }
    // Only the gun in hand, and not while it is being reloaded.
    let side = if matches!(host, HostSide::Server(_)) { "server" } else { "client" };
    let busy = e.player.is_some_and(|p| server(|s| s.reloads.contains_key(&p)));
    let held = !busy
        && match host {
            HostSide::Server(h) => clicks_held_gun(&*h, e),
            HostSide::Client(_) => false,
        };
    let target = e.player.and_then(|p| {
        server(|s| {
            let now = s.tick;
            s.panel.remove(&p).filter(|(_, at)| now.saturating_sub(*at) <= 20).map(|(place, _)| place)
        })
    });
    let primary = e.action == ClickAction::Primary;
    let Some((carried, clicked, sound)) = click(k, primary, e.carried(), e.clicked(), held, target) else {
        crate::debug::note(format!("inventory ({side}): slot {} left to the game (held gun {held}, busy {busy}, panel {target:?})", e.slot));
        return Flow::Continue;
    };
    let (slot, player) = (e.slot, e.player);
    crate::debug::note(format!("inventory ({side}): slot {slot} handled"));
    event.cancelled = true;
    event.click.handled = true;
    if let StackResult::Set(stack) = carried {
        event.click.set_carried(stack);
    }
    if let StackResult::Set(stack) = clicked {
        // A magazine put into the empty gun: racked once it is in.
        if let (Some(p), Some(gun), Some("gunworks:mag_in")) = (player, stack.as_ref(), sound) {
            rack_after_mag_in(p, gun);
        }
        event.click.set_clicked(stack);
    }
    if let (Some(sound), Some(player)) = (sound, player) {
        server(|s| s.sounds.push((player, sound)));
    }
    Flow::Cancel
}

/// Whether the click is on the slot of the gun in the player's hand (the selected hotbar slot).
fn clicks_held_gun(server_host: &dyn ServerHost, e: &StackedOnOther<'_>) -> bool {
    let host: &dyn Host = server_host;
    // The click's own player is swapped in while the hook runs: reached as the acting player.
    let Some(player) = e.player.and_then(|u| host.player(u).or_else(|| server_host.players().acting_player().filter(|p| p.uuid() == u)))
    else {
        crate::debug::note("inventory: the clicking player can't be read");
        return false;
    };
    let (Some(selected), Some(menu)) = (player.selected_slot(host), player.container_menu(host)) else {
        return false;
    };
    matches!(menu.slot_backing(host, e.slot), Some(MenuSlotBacking::Player(i)) if i == selected)
}

/// One round of `gun`'s.
fn round(k: &crate::Keys, gun: usize) -> ItemStack {
    ItemStack::of(k.guns[gun].ammo)
}

/// A magazine of `kind` (its place in `guns::MAGAZINES`) holding `rounds`.
fn magazine(k: &crate::Keys, kind: usize, rounds: i32) -> ItemStack {
    data::with_mag_rounds(&ItemStack::of(k.mags[kind].item), rounds)
}

/// The magazine in the gun as it comes out (a coupled one with both its halves, the one that fed in front), or
/// `None` with none in.
fn magazine_of(k: &crate::Keys, state: &GunState) -> Option<ItemStack> {
    let (total, front) = state.removed()?;
    let mag = magazine(k, state.kind, total);
    Some(if MAGAZINES[state.kind].coupled { data::with_mag_front(&mag, front) } else { mag })
}

/// Which place on `gun` a stack goes to, if any: only those the gun has (a revolver's rounds go in its cylinder,
/// which stands in its magazine's place).
fn place_of(k: &crate::Keys, gun: usize, stack: &ItemStack) -> Option<Place> {
    let item = stack.item();
    let g = &k.guns[gun];
    let place = if crate::magazine_index(stack).is_some_and(|kind| crate::takes(gun, kind)) {
        Place::Magazine
    } else if item == g.ammo {
        // Loaded straight in, rounds go where the magazine would; otherwise one into the chamber.
        if GUNS[gun].cylinder > 0 { Place::Magazine } else { Place::Chamber }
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

/// The attachment item for a place, for one coming off: the optic fitted, the suppressor a gun of its kind takes.
fn part_item(k: &crate::Keys, gun: usize, kit: Kit, place: Place) -> Option<ItemStack> {
    match place {
        Place::Optic => kit.optic_index().map(|i| ItemStack::of(k.optics[i])),
        Place::Muzzle => Some(ItemStack::of(k.muzzle_item(gun))),
        Place::Rail => Some(ItemStack::of(k.rail_item(gun))),
        Place::Magazine | Place::Chamber => None,
    }
}

fn kit_has(kit: Kit, place: Place) -> bool {
    match place {
        Place::Optic => kit.has_optic(),
        Place::Muzzle => kit.muzzle,
        Place::Rail => kit.laser,
        Place::Magazine | Place::Chamber => false,
    }
}

fn kit_with(kit: Kit, place: Place, on: bool) -> Kit {
    let mut k = kit;
    match place {
        Place::Optic => k.optic = if on { k.optic.max(1) } else { 0 },
        Place::Muzzle => k.muzzle = on,
        Place::Rail => k.laser = on,
        Place::Magazine | Place::Chamber => {}
    }
    k
}

/// What comes off (or out of) a place on the gun: the item, the gun after, and its sound. None when nothing is
/// there. The chambered round comes out with the slide worked by hand.
fn take_off(k: &crate::Keys, gun: usize, stack: &ItemStack, place: Place) -> Option<(ItemStack, ItemStack, &'static str)> {
    let state = data::gun_state(stack);
    if !crate::gun_takes(gun, place) {
        return None;
    }
    // A gun loaded straight in (a revolver's cylinder, a fixed magazine, the barrels) gives its rounds back one at
    // a time; its chamber (a bolt or pump gun's) as any other.
    if GUNS[gun].cylinder > 0 && place == Place::Magazine {
        let n = data::internal_rounds(GUNS[gun], state);
        if n <= 0 {
            return None;
        }
        let after = data::with_internal_rounds(GUNS[gun], state, n - 1);
        return Some((round(k, gun), data::with_gun_state(stack, after), "gunworks:round_out"));
    }
    match place {
        Place::Magazine => {
            let out = magazine_of(k, &state)?;
            let after = GunState { mag: None, kind: 0, other: 0, flipped: false, ..state };
            Some((out, data::with_gun_state(stack, after), "gunworks:mag_out"))
        }
        Place::Chamber => {
            if !state.chamber {
                return None;
            }
            let after = GunState { chamber: false, locked: false, ..state };
            Some((round(k, gun), data::with_gun_state(stack, after), "gunworks:slide_back"))
        }
        _ => {
            let kit = data::kit(stack);
            if !kit_has(kit, place) {
                return None;
            }
            // An AK's side-rail adapter stays on while an optic sits on it.
            if place == Place::Rail && GUNS[gun].adapter && kit.has_optic() {
                return None;
            }
            Some((part_item(k, gun, kit, place)?, data::with_kit(stack, kit_with(kit, place, false)), "gunworks:slide_lock"))
        }
    }
}

/// `item` onto its place on the gun: the gun after, what was there before (back to the cursor or the inventory),
/// how many of `item` it took, and the sound. None where it doesn't go (a second round into a full chamber).
fn fit(k: &crate::Keys, gun: usize, stack: &ItemStack, place: Place, item: &ItemStack) -> Option<(ItemStack, Option<ItemStack>, &'static str)> {
    let state = data::gun_state(stack);
    if !crate::gun_takes(gun, place) {
        return None;
    }
    // Loaded straight in: one round, if there is room.
    if GUNS[gun].cylinder > 0 && place == Place::Magazine {
        let n = data::internal_rounds(GUNS[gun], state);
        if item.item() != k.guns[gun].ammo || n >= data::internal_capacity(GUNS[gun]) {
            return None;
        }
        let after = data::with_internal_rounds(GUNS[gun], state, n + 1);
        return Some((data::with_gun_state(stack, after), None, "gunworks:round_in"));
    }
    match place {
        Place::Magazine => {
            let kind = crate::magazine_index(item).filter(|kind| crate::takes(gun, *kind))?;
            let old = magazine_of(k, &state);
            let (total, front) = (data::mag_total(item, MAGAZINES[kind].capacity), data::mag_front(item, kind));
            let coupled = MAGAZINES[kind].coupled;
            // A coupled one goes on with its fuller half in the well.
            let front = if coupled { front.max(total - front) } else { front };
            let after = GunState {
                mag: Some(if coupled { front } else { total }),
                kind,
                other: if coupled { total - front } else { 0 },
                flipped: false,
                ..state
            };
            Some((data::with_gun_state(stack, after), old, "gunworks:mag_in"))
        }
        Place::Chamber => {
            if state.chamber {
                return None;
            }
            let after = GunState { chamber: true, locked: false, ..state };
            Some((data::with_gun_state(stack, after), None, "gunworks:slide_release"))
        }
        _ => {
            let kit = data::kit(stack);
            // Optics go on Picatinny rails only: an AK's only once its side-rail adapter is on.
            if place == Place::Optic && GUNS[gun].adapter && !kit.laser {
                return None;
            }
            let old = if kit_has(kit, place) { part_item(k, gun, kit, place) } else { None };
            let mut after = kit_with(kit, place, true);
            // Which optic it is.
            if place == Place::Optic && let Some(o) = k.optics.iter().position(|o| *o == item.item()) {
                after.optic = o as u8 + 1;
            }
            Some((data::with_kit(stack, after), old, "gunworks:slide_lock"))
        }
    }
}

/// One fewer of a stack (rounds), or the stack replaced (a magazine, a part).
fn used(stack: &ItemStack, place: Place, old: Option<ItemStack>) -> Option<ItemStack> {
    if place == Place::Chamber { stack.clone().shrink(1) } else { old }
}

fn click(
    k: &crate::Keys,
    primary: bool,
    carried: Option<&ItemStack>,
    clicked: Option<&ItemStack>,
    held: bool,
    target: Option<Place>,
) -> Click {
    use StackResult::{Keep, Set};
    let right = !primary;
    let item = |s: Option<&ItemStack>| s.map(|s| s.item());
    let (c, s) = (item(carried), item(clicked));
    for (mi, m) in k.mags.iter().enumerate() {
        let cap = MAGAZINES[mi].capacity;
        // Rounds onto a magazine: they go in one by one (in the hands, as when it is loaded with R), from the next
        // tick on.
        if c == Some(m.ammo) && s == Some(m.item) {
            let (ammo, mag) = (carried?, clicked?);
            let (rounds, pending) = (data::mag_rounds(mag), data::mag_pending(mag));
            let want = if right { 1 } else { ammo.count() };
            let n = ((cap - rounds - pending).max(0) as u32).min(want);
            if n == 0 {
                return Some((Keep, Keep, None));
            }
            let mag = data::with_mag_pending(mag, pending + n as i32);
            return Some((Set(ammo.clone().shrink(n)), Set(Some(mag)), None));
        }
        // A magazine right-clicked onto rounds.
        if c == Some(m.item) && s == Some(m.ammo) && right {
            let (mag, ammo) = (carried?, clicked?);
            let rounds = data::mag_rounds(mag);
            let n = ((cap - rounds - data::mag_pending(mag)).max(0) as u32).min(ammo.count());
            if n == 0 {
                return Some((Keep, Keep, None));
            }
            let mag = data::with_mag_rounds(mag, rounds + n as i32);
            return Some((Set(Some(mag)), Set(ammo.clone().shrink(n)), Some("gunworks:round_in")));
        }
        // An empty hand takes a round out of a magazine (one still to go in, first).
        if c.is_none() && s == Some(m.item) && right {
            let mag = clicked?;
            let (rounds, pending) = (data::mag_rounds(mag), data::mag_pending(mag));
            if pending > 0 {
                let mag = data::with_mag_pending(mag, pending - 1);
                return Some((Set(Some(ItemStack::of(m.ammo))), Set(Some(mag)), None));
            }
            if rounds <= 0 {
                return None;
            }
            let mag = data::with_mag_rounds(mag, rounds - 1);
            return Some((Set(Some(ItemStack::of(m.ammo))), Set(Some(mag)), Some("gunworks:round_out")));
        }
    }
    for (gi, g) in k.guns.iter().enumerate() {
        // The gun in hand.
        if s == Some(g.item) && held {
            let gun = clicked?;
            let Some(on) = carried else {
                // An empty hand: what the panel pointed at comes off; a right click takes the magazine (or the
                // chambered round).
                let place = match target {
                    Some(p) => p,
                    None if right => {
                        if data::gun_state(gun).mag.is_some() { Place::Magazine } else { Place::Chamber }
                    }
                    None => return None,
                };
                return Some(match take_off(k, gi, gun, place) {
                    Some((out, gun, sound)) => (Set(Some(out)), Set(Some(gun)), Some(sound)),
                    None if target.is_some() || right => (Keep, Keep, None),
                    None => return None,
                });
            };
            let Some(place) = place_of(k, gi, on) else {
                return if target.is_some() { Some((Keep, Keep, None)) } else { None };
            };
            if target.is_some_and(|t| t != place) {
                return Some((Keep, Keep, None));
            }
            // Rounds onto a gun loaded straight in: as many as it has room for (right click: one).
            if GUNS[gi].cylinder > 0 && place == Place::Magazine {
                let state = data::gun_state(gun);
                let n = data::internal_rounds(GUNS[gi], state);
                let want = if right { 1 } else { on.count() };
                let took = ((data::internal_capacity(GUNS[gi]) - n).max(0) as u32).min(want);
                if took == 0 {
                    return Some((Keep, Keep, None));
                }
                let after = data::with_gun_state(gun, data::with_internal_rounds(GUNS[gi], state, n + took as i32));
                return Some((Set(on.clone().shrink(took)), Set(Some(after)), Some("gunworks:round_in")));
            }
            return Some(match fit(k, gi, gun, place, on) {
                Some((after, old, sound)) => (Set(used(on, place, old)), Set(Some(after)), Some(sound)),
                None => (Keep, Keep, None),
            });
        }
    }
    None
}

/// The weapon panel, with nothing on the cursor (or in creative): fit a magazine, part or round from the
/// inventory, or (creative, `rounds` given) a new one.
fn panel_fit(host: &mut dyn ServerHost, player: PlayerRef, place: Place, creative: Option<(usize, i32)>) -> bool {
    let Some((slot, stack)) = held(&*host, player) else { return false };
    let Some(gi) = crate::gun_index(&stack) else { return false };
    let (Some(k), Some(uuid)) = (keys(), player.entity().uuid(host)) else { return false };
    if server(|s| s.reloads.contains_key(&uuid)) {
        return false;
    }
    // What goes on: a new one (creative: a magazine of the kind and rounds on the cursor), or the best the inventory
    // has, and the slot it came from.
    let (item, from) = match creative {
        Some((kind, rounds)) => {
            let item = match place {
                Place::Magazine if GUNS[gi].cylinder > 0 => round(k, gi),
                Place::Magazine => {
                    let kind = if crate::takes(gi, kind) { kind } else { GUNS[gi].magazines[0] };
                    magazine(k, kind, rounds.clamp(0, MAGAZINES[kind].capacity))
                }
                Place::Chamber => round(k, gi),
                // (Creative: the optic on the cursor, by its place in `OPTICS`.)
                Place::Optic => match k.optics.get(kind).filter(|_| crate::guns::takes_optic(gi, kind)) {
                    Some(o) => ItemStack::of(*o),
                    None => return false,
                },
                _ => match part_item(k, gi, data::Kit { optic: 1, ..Default::default() }, place) {
                    Some(i) => i,
                    None => return false,
                },
            };
            (item, None)
        }
        None => {
            let found = slots(&*host, player)
                .unwrap_or_default()
                .into_iter()
                .filter(|(s, st)| *s < 36 && *s != slot && place_of(k, gi, st) == Some(place))
                .max_by_key(|(s, st)| {
                    let full = crate::magazine_index(st).map(|m| data::mag_total(st, MAGAZINES[m].capacity));
                    (if place == Place::Magazine { full.unwrap_or(0) } else { 0 }, -(*s as i64))
                });
            match found {
                Some((s, st)) => (st, Some(s)),
                None => return false,
            }
        }
    };
    let Some((after, old, sound)) = fit(k, gi, &stack, place, &item) else { return false };
    if let Some(s) = from {
        let _ = player.set_inventory_slot(host, s, item.clone().shrink(1));
    }
    if place == Place::Magazine {
        rack_after_mag_in(uuid, &after);
    }
    let _ = player.set_inventory_slot(host, slot, Some(after));
    // What was on the place comes back; in creative a part that was already there is just the same one again.
    let same_part = creative.is_some() && !matches!(place, Place::Magazine | Place::Chamber);
    if let Some(old) = old.filter(|_| !same_part) {
        give_back(host, player, old);
    }
    server(|s| s.sounds.push((uuid, sound)));
    true
}

/// The weapon panel: take what is on a place off, into the inventory.
fn panel_take(host: &mut dyn ServerHost, player: PlayerRef, place: Place) {
    let Some((slot, stack)) = held(&*host, player) else { return };
    let Some(gi) = crate::gun_index(&stack) else { return };
    let (Some(k), Some(uuid)) = (keys(), player.entity().uuid(host)) else { return };
    if server(|s| s.reloads.contains_key(&uuid)) {
        return;
    }
    let Some((out, after, sound)) = take_off(k, gi, &stack, place) else { return };
    let _ = player.set_inventory_slot(host, slot, Some(after));
    give_back(host, player, out);
    server(|s| s.sounds.push((uuid, sound)));
}

// ------------------------------------------------------------------------------------------------ the tick

/// The wind's slow wander: its heading turns a few degrees a second, its speed between still and about 6 m/s.
fn tick_wind(s: &mut Server) {
    if s.tick == 1 {
        s.wind_heading = random(&mut s.seed) * std::f64::consts::PI;
        s.wind_speed = 0.06 + random(&mut s.seed).abs() * 0.12;
    }
    s.wind_heading += random(&mut s.seed) * 0.004;
    s.wind_speed = (s.wind_speed + random(&mut s.seed) * 0.002).clamp(0.0, 0.3);
    s.wind = [s.wind_heading.cos() * s.wind_speed, 0.0, s.wind_heading.sin() * s.wind_speed];
}

pub fn tick(host: &mut dyn ServerHost) {
    let now = server(|s| {
        s.tick += 1;
        tick_wind(s);
        s.tick
    });
    if now % 20 == 0 {
        for uuid in server(|s| s.night.iter().copied().collect::<Vec<_>>()) {
            match host.player(uuid) {
                Some(player) => crate::nv::scope(host, player),
                None => {
                    server(|s| s.night.remove(&uuid));
                }
            }
        }
    }
    if now % 10 == 0 {
        fit_default_optics(host);
    }
    if now % 200 == 1 {
        let (r, l, b) = server(|s| (s.reloads.len(), s.loading.len(), s.bullets.len()));
        crate::debug::note(format!("server: tick {now}, reloads {r}, loading {l}, bullets {b}"));
    }
    for (uuid, sound) in server(|s| std::mem::take(&mut s.sounds)) {
        if let Some(player) = host.player(uuid)
            && let (Some(level), Some(at)) = (player.level(&*host), player.entity().eye_position(&*host))
        {
            let _ = level.play_sound(host, sound, at, SoundSource::Players, 0.8, 1.0, None);
        }
    }
    for (uuid, code) in server(|s| std::mem::take(&mut s.actions)) {
        match host.player(uuid) {
            Some(player) => act(host, player, code),
            None => crate::debug::note(format!("server: no player {uuid:032x} for action {code}")),
        }
    }
    let mut bullets = server(|s| std::mem::take(&mut s.bullets));
    bullets.retain_mut(|b| step(host, b));
    server(|s| s.bullets.extend(bullets));
    deal_struck(host);
    tick_reloads(host, now);
    tick_rack_soon(host, now);
    tick_loading(host, now);
    tick_inventory_loading(host, now);
}

/// A held gun that has never had an optic (no `optic` in its data) gets the one it is sold with
/// (`Gun::default_optic`): a new AWM comes scoped. Once it has a word on its optic, taken off stays off.
fn fit_default_optics(host: &mut dyn ServerHost) {
    let players: Vec<PlayerRef> = host.players().server_players();
    for player in players {
        let Some((slot, stack)) = held(&*host, player) else { continue };
        let Some(gi) = crate::gun_index(&stack) else { continue };
        let want = crate::guns::GUNS[gi].default_optic;
        if want.is_empty() || data::custom_data(&stack).is_some_and(|c| c.get(&data::key("optic")).is_some()) {
            continue;
        }
        let Some(i) = crate::guns::OPTICS.iter().position(|o| o.item == want) else { continue };
        let kit = Kit { optic: i as u8 + 1, ..data::kit(&stack) };
        let _ = player.set_inventory_slot(host, slot, Some(data::with_kit(&stack, kit)));
    }
}

/// Player `uuid` may have a magazine with rounds still to go in: looked at from the next tick.
pub fn track(uuid: u128) {
    server(|s| {
        let now = s.tick;
        s.inv_loading.entry(uuid).or_insert(now + 10);
    });
}

/// Rounds dropped on a magazine in the inventory go in one by one, as fast as by hand (the client shows the hands
/// doing it): the first such magazine in the inventory, a round each time. A player with none left is let go.
fn tick_inventory_loading(host: &mut dyn ServerHost, now: u64) {
    let list: Vec<(u128, u64)> = server(|s| s.inv_loading.iter().map(|(u, t)| (*u, *t)).collect());
    for (uuid, due) in list {
        if now < due {
            continue;
        }
        let (Some(player), Some(k)) = (host.player(uuid), keys()) else {
            server(|s| s.inv_loading.remove(&uuid));
            continue;
        };
        let found = slots(&*host, player)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(slot, st)| {
                let mi = crate::magazine_index(&st)?;
                (data::mag_pending(&st) > 0).then_some((slot, st, mi))
            })
            .min_by_key(|(slot, _, _)| *slot);
        let Some((slot, stack, mi)) = found else {
            server(|s| s.inv_loading.remove(&uuid));
            continue;
        };
        let (rounds, pending, cap) = (data::mag_rounds(&stack), data::mag_pending(&stack), MAGAZINES[mi].capacity);
        if rounds < cap {
            let after = data::with_mag_pending(&data::with_mag_rounds(&stack, rounds + 1), pending - 1);
            let _ = player.set_inventory_slot(host, slot, Some(after));
            if let (Some(level), Some(at)) = (player.level(&*host), player.entity().eye_position(&*host)) {
                let pitch = 0.95 + rounds as f32 * 0.18 / cap as f32;
                let _ = level.play_sound(host, mag_load_sound(mi), at, SoundSource::Players, 1.0, pitch, None);
            }
        } else {
            // Full already (loaded by hand meanwhile): what is left comes back.
            let _ = player.set_inventory_slot(host, slot, Some(data::with_mag_pending(&stack, 0)));
            for _ in 0..pending {
                give_back(host, player, ItemStack::of(k.mags[mi].ammo));
            }
        }
        server(|s| {
            if let Some(t) = s.inv_loading.get_mut(&uuid) {
                *t = now + MAGAZINES[mi].load_ticks;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shot_carries_where_it_was_aimed() {
        for (aimed, yaw, pitch) in [(true, 0.0, 0.0), (false, -0.15, -0.38), (true, 359.99, 90.0), (false, -720.5, -90.0)] {
            let code = fire_code(aimed, yaw, pitch);
            assert!(code < 0, "{code}");
            let (a, y, p) = fire_decode(code).unwrap();
            assert_eq!(a, aimed);
            assert!(((y - yaw.rem_euclid(360.0) + 180.0).rem_euclid(360.0) - 180.0).abs() < 0.006, "{yaw} -> {y}");
            assert!((p - pitch).abs() < 0.006, "{pitch} -> {p}");
        }
        // The other actions are not shots.
        for code in [FIRE_HIP, FIRE_AIMED, SELECT_BURST, ZERO_UP, PANEL_CREATIVE + 5, 0] {
            assert!(fire_decode(code).is_none(), "{code}");
        }
    }
}
