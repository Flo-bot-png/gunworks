//! Gunworks: realistic guns for Sunrise, each done properly: the Glock 19 (black and desert) and 17, the SIG Sauer
//! P320, the Colt 1911, the FN FNX-45 Tactical, the Desert Eagle and the Colt Python revolver, and the M4A1 carbine.
//!
//! - **The gun** is a 3D model in parts, drawn in both hands in first person: its slide (a rifle's bolt) cycles on
//!   each shot and locks back on the last round, the trigger moves, the magazine drops out and the new one goes in on
//!   a reload. A rifle is shouldered and held by its handguard, and has moves of its own.
//! - **Magazines are items.** As in DayZ: with a magazine in hand, hold `R` to fill it round by round from the rounds
//!   carried (sneaking, it is emptied), or drop rounds onto it in the inventory. With the gun, hold `R` to put the
//!   fullest magazine in (the old one comes back with what it still holds); tap `R` to rack the slide (a rifle's
//!   charging handle), a round into the chamber (or one loose round into an empty chamber). The middle button checks
//!   the magazine.
//! - **The weapon panel**: with the gun in hand, the inventory shows it beside its window, as DayZ does, with its
//!   places: magazine, optic, muzzle, rail, chamber. Drop a magazine, a red dot, a suppressor, a laser or a round on
//!   them (or on the gun's hotbar slot), or click them to take what is there off.
//! - **Attachments**: a red dot (aim through its window), a suppressor (much quieter, no flash, less flip), a laser
//!   (`Z` switches it; its dot shows where the shot goes, and hip fire is steadier with it).
//! - **Shooting**: left click fires, right click aims down the sights; empty, it clicks. Rifles fire semi-automatic
//!   or automatic, the M16A2 semi-automatic or in three-round bursts (`X` switches). Bullets fly as real ones, each
//!   caliber at its own speed: slowed by the air, dropping with gravity, drifting with the wind. A rifle's sights are
//!   zeroed as in DayZ, kept on the gun: Page Up and Page Down, 50 m a step (iron sights and red dots 50 to 300 m,
//!   scopes 100 to 600 m, past 4x to 1000 m); the bullet meets the line of sight there. A pistol stays at 25 m.
//!   The wheel turns a variable scope's magnification while aiming. Headshots do double, damage follows the bullet's
//!   energy. `I` inspects the gun.
//! - **Military gear** (as DayZ's): a ballistic helmet, plate carriers (green, black), a chest rig, a military belt,
//!   an assault pack and a field backpack, worn in a gear window of its own (`H`; or right-click a piece to put it
//!   on). Attachments add room or places: the carrier's pouches (+12) and holster, the belt's holster and two
//!   pouches (+4 each), night-vision goggles on the helmet. A reload takes magazines from the pouches too; helmet
//!   and plates stop most of a bullet and wear; at death it all drops with what it holds. Players see each other's
//!   gear on their bodies (`gear_render`).
//! - **Night vision** on 9V batteries (found or crafted; each lasts 20 minutes of use): the goggles (`Y` down / up,
//!   a green, grainy view through two tubes) and the night scopes (the NV-PVS4 and DayZ's Starlight optic).
//!
//! The client draws and predicts (`client`, `render`, `hud`); the server decides (`server`).

mod anim;
mod client;
mod compat;
mod data;
mod debug;
mod gear;
mod gear_gen;
mod gear_render;
mod gear_menu;
mod gear_server;
mod guns;
mod hud;
mod loot;
mod nv;
mod nv_view;
mod panel;
mod render;
mod server;
mod skin;

use std::sync::OnceLock;

use mod_api::*;

pub const MOD_ID: &str = "gunworks";
pub const KEY_RELOAD: &str = "reload";
pub const KEY_INSPECT: &str = "inspect";
pub const KEY_LASER: &str = "laser";
pub const KEY_FIRE_MODE: &str = "fire_mode";
pub const KEY_ZERO_UP: &str = "zero_up";
pub const KEY_ZERO_DOWN: &str = "zero_down";
pub const KEY_GEAR: &str = "gear";
/// Night-vision goggles down or up.
pub const KEY_NVG: &str = "nvg";

/// The places on a gun: what the weapon panel beside the inventory shows, and where an item dropped on the gun goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Magazine = 0,
    Optic = 1,
    Muzzle = 2,
    Rail = 3,
    Chamber = 4,
}

impl Place {
    pub const ALL: [Place; 5] = [Place::Magazine, Place::Optic, Place::Muzzle, Place::Rail, Place::Chamber];

    pub fn from(code: i32) -> Option<Place> {
        Place::ALL.get(usize::try_from(code).ok()?).copied()
    }
}

/// Server to client: what happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    ReloadTactical = 1,
    ReloadEmpty = 2,
    ReloadCancel = 3,
    ReloadDone = 4,
    NoMagazine = 5,
    Hit = 6,
    Headshot = 7,
    Kill = 8,
    MagazineFull = 9,
    NoAmmo = 10,
    MagazineEmpty = 11,
    Rack = 12,
    RackLive = 13,
    Single = 14,
    NoRounds = 15,
    /// A coupled magazine flipped over to its other half, a round still chambered or not.
    FlipTactical = 16,
    FlipEmpty = 17,
}

impl Event {
    fn from_code(code: i32) -> Option<Event> {
        Some(match code {
            1 => Event::ReloadTactical,
            2 => Event::ReloadEmpty,
            3 => Event::ReloadCancel,
            4 => Event::ReloadDone,
            5 => Event::NoMagazine,
            6 => Event::Hit,
            7 => Event::Headshot,
            8 => Event::Kill,
            9 => Event::MagazineFull,
            10 => Event::NoAmmo,
            11 => Event::MagazineEmpty,
            12 => Event::Rack,
            13 => Event::RackLive,
            14 => Event::Single,
            15 => Event::NoRounds,
            16 => Event::FlipTactical,
            17 => Event::FlipEmpty,
            _ => return None,
        })
    }
}

static LOW_READY: OnceLock<CustomArmPose> = OnceLock::new();
/// E was pressed for the gear window; when it was asked for (client ticks, 0: not waiting); none ever came.
static E_GEAR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static GEAR_ASKED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static GEAR_UNAVAILABLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static ACTION: OnceLock<ToServer<i32>> = OnceLock::new();
/// Rounds that struck an entity which takes no ordinary damage (the Helicopters mod's helicopters): that mod reads
/// and clears them (`v`: damage, where it struck x, y, z, its velocity x, y, z per hit, as f64 bits). Not saved.
pub static HITS: OnceLock<AttachmentKey<Compound>> = OnceLock::new();
/// The weapon panel took the last mouse press on the screen, so it takes its release too.
static PANEL_PRESS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static EVENTS: OnceLock<ToClient<i32>> = OnceLock::new();
/// Server to client: the player's own skin, for the arms (`hash;slim`).
static SKIN: OnceLock<ToClient<String>> = OnceLock::new();

/// Tells `player` what happened.
pub fn send_event(host: &mut dyn ServerHost, player: PlayerRef, event: Event) {
    if let Some(token) = EVENTS.get() {
        let _ = token.send(host, player, &(event as i32));
    }
}

/// The registry keys of a gun's items: the gun, its rounds.
pub struct GunKeys {
    pub item: ItemKey,
    pub ammo: ItemKey,
}

/// The registry keys of a magazine's items: the magazine, its rounds.
pub struct MagKeys {
    pub item: ItemKey,
    pub ammo: ItemKey,
}

pub struct Keys {
    pub guns: Vec<GunKeys>,
    /// In `guns::MAGAZINES` order.
    pub mags: Vec<MagKeys>,
    /// The attachments: the optics (in `guns::OPTICS` order; the first the pistols' red dot), the pistols' and the
    /// rifles' suppressors, the laser.
    pub red_dot: ItemKey,
    pub optics: Vec<ItemKey>,
    pub suppressor: ItemKey,
    pub rifle_suppressor: ItemKey,
    /// The eastern rifles' suppressor (the PBS) and the AKs' side-rail adapter.
    pub east_suppressor: ItemKey,
    pub rail_adapter: ItemKey,
    pub laser: ItemKey,
    /// What looking through a night-vision scope gives.
    pub night_vision: EffectKey,
    pub smoke: ParticleKey,
    pub crit: ParticleKey,
    pub damage: ParticleKey,
    pub block: ParticleKey,
    /// The gear (in `gear::GEAR` order), its attachments (in `gear::ATTACHMENTS` order), the 9V battery.
    pub gear_items: Vec<ItemKey>,
    pub att_items: Vec<ItemKey>,
    pub battery: ItemKey,
    /// What a player wears (kept, copied on death), and its look (synced to clients for drawing).
    pub gear: AttachmentKey<Compound>,
    pub gear_look: AttachmentKey<Compound>,
}

impl Keys {
    /// The suppressor gun `gun` takes: a pistol's, a western rifle's, or an eastern rifle's (the PBS).
    pub fn muzzle_item(&self, gun: usize) -> ItemKey {
        let g = &guns::GUNS[gun];
        if !g.rifle {
            self.suppressor
        } else if g.eastern {
            self.east_suppressor
        } else {
            self.rifle_suppressor
        }
    }

    /// What goes in gun `gun`'s rail place: the laser, or on an AK the side-rail adapter.
    pub fn rail_item(&self, gun: usize) -> ItemKey {
        if guns::GUNS[gun].adapter { self.rail_adapter } else { self.laser }
    }
}

static KEYS: OnceLock<Keys> = OnceLock::new();

pub fn keys() -> Option<&'static Keys> {
    KEYS.get()
}

/// Which gun `stack` is, if one.
pub fn gun_index(stack: &ItemStack) -> Option<usize> {
    let item = stack.item();
    keys()?.guns.iter().position(|g| g.item == item)
}

/// Which magazine `stack` is (its place in `guns::MAGAZINES`), if one.
pub fn magazine_index(stack: &ItemStack) -> Option<usize> {
    let item = stack.item();
    keys()?.mags.iter().position(|m| m.item == item)
}

/// Whether gun `gun` takes magazine `kind`.
pub fn takes(gun: usize, kind: usize) -> bool {
    guns::GUNS[gun].magazines.contains(&kind)
}

/// The name of gun `gun`'s rounds.
pub fn ammo_name(gun: usize) -> &'static str {
    guns::GUNS[gun].caliber
}

/// The name of the rounds with item id `ammo`, as the guns firing them call it.
pub fn caliber_of(ammo: &str) -> &'static str {
    guns::GUNS.iter().find(|g| g.ammo == ammo).map(|g| g.caliber).unwrap_or("")
}

/// Whether gun `gun` takes what goes on `place`: an attachment it has the rail, cut or thread for; a revolver has
/// no magazine to change and no chamber of its own to load (its cylinder is the magazine place).
pub fn gun_takes(gun: usize, place: Place) -> bool {
    let g = guns::GUNS[gun];
    match place {
        Place::Magazine => true,
        Place::Chamber => g.action.chambers(),
        Place::Optic => g.fits.optic,
        Place::Muzzle => g.fits.muzzle,
        Place::Rail => g.fits.rail,
    }
}

// ------------------------------------------------------------------------------------------------ the items

/// A gear attachment or a battery: its tooltip (what it adds, its charge).
struct NotePart;

#[mod_api::sunrise_part]
impl ItemPart for NotePart {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let mut lines = Vec::new();
        nv::tooltip(event.stack, &mut lines);
        gear_server::att_tooltip(event.stack, &mut lines);
        for l in lines {
            let _ = event.lines.push(l);
        }
    }
}

/// A piece of gear: right-click puts it on; its tooltip tells its protection and contents.
struct GearPart;

#[mod_api::sunrise_part]
impl ItemPart for GearPart {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        if event.hand != Hand::Main {
            return None;
        }
        match host {
            HostSide::Server(h) => {
                let player = h.player(event.player)?;
                gear_server::use_gear(h, player).then_some(InteractionResult::Success)
            }
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let mut lines = Vec::new();
        gear_server::tooltip(host, event.stack, &mut lines);
        for l in lines {
            let _ = event.lines.push(l);
        }
    }
}

/// The gear window's rules and bookkeeping.
struct GearMenuPart;

#[mod_api::sunrise_part]
impl MenuPart for GearMenuPart {
    fn menu_slot_rules(&self, _host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        gear_server::slot_rules(event);
    }

    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent<'_>) -> Flow {
        gear_server::clicked(host, event)
    }

    fn menu_slot_changed(&self, _host: &mut dyn ServerHost, event: &mut MenuSlotChangedEvent<'_>) {
        gear_server::slot_changed(event);
    }

    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        gear_server::removed(host, event);
    }
}

/// What a gun says and does as an item.
struct GunPart;

#[mod_api::sunrise_part]
impl ItemPart for GunPart {
    /// A shot changes the stack: the hand stays up.
    fn should_cause_reequip_animation(&self, _host: &dyn ClientHost, event: &mut ShouldCauseReequipAnimationEvent<'_>) {
        if !event.slot_changed && event.old.is_some_and(|old| old.item() == event.stack.item()) {
            event.reequip = false;
        }
    }

    /// Only what is in it and on it: the controls are in the key settings, the panel shows what fits.
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let Some(gi) = gun_index(event.stack) else { return };
        let gun = guns::GUNS[gi];
        let state = data::gun_state(event.stack);
        if gun.action == guns::Action::Revolver {
            let n = data::cylinder_rounds(state);
            let _ = event.lines.push((Text::literal(format!("Cylinder: {n}/{}", gun.cylinder)), 0xFFFF_DD88));
            return;
        }
        // Barrels, or a fixed magazine, loaded straight in.
        if gun.cylinder > 0 {
            let line = if gun.action == guns::Action::Break {
                format!("Loaded: {}/{}", data::internal_rounds(gun, state), gun.cylinder)
            } else {
                format!(
                    "Magazine: {}/{}{}",
                    state.mag.unwrap_or(0).max(0),
                    gun.cylinder,
                    if state.chamber { " + 1 chambered" } else { "" }
                )
            };
            let _ = event.lines.push((Text::literal(line), 0xFFFF_DD88));
        } else {
            let cap = data::feed_capacity(state.kind);
            let line = match state.mag {
                Some(n) if guns::MAGAZINES[state.kind].coupled => format!(
                    "Magazine: {n}/{cap}{} · other half {}/{cap}",
                    if state.chamber { " + 1 chambered" } else { "" },
                    state.other
                ),
                Some(n) => format!("Magazine: {n}/{cap}{}", if state.chamber { " + 1 chambered" } else { "" }),
                None if state.chamber => "No magazine · 1 chambered".to_owned(),
                None => "No magazine".to_owned(),
            };
            let _ = event.lines.push((Text::literal(line), 0xFFFF_DD88));
        }
        if gun.modes.len() > 1 {
            let mode = match data::fire_mode(event.stack, gun) {
                guns::FireMode::Semi => "Fire mode: Semi",
                guns::FireMode::Burst => "Fire mode: Burst",
                guns::FireMode::Auto => "Fire mode: Auto",
            };
            let _ = event.lines.push((Text::literal(mode), 0xFFFF_DD88));
        }
        let kit = data::kit(event.stack);
        if guns::zero_range(gun, kit.optic()).is_some() {
            let zero = format!("Zeroed: {} m", data::zero(event.stack, gun));
            let _ = event.lines.push((Text::literal(zero), 0xFFFF_DD88));
        }
        if let Some(o) = kit.optic() {
            let _ = event.lines.push((Text::translate(o.name, Vec::new()), 0xFF6F_E07F));
        }
        let rail_name = if gun.adapter { "Side rail adapter" } else { "Laser" };
        for (on, name) in [(kit.muzzle, "Suppressor"), (kit.laser, rail_name)] {
            if on {
                let _ = event.lines.push((Text::literal(format!("✔ {name}")), 0xFF6F_E07F));
            }
        }
    }
}

/// What a magazine says and does as an item.
struct MagazinePart;

#[mod_api::sunrise_part]
impl ItemPart for MagazinePart {
    fn should_cause_reequip_animation(&self, _host: &dyn ClientHost, event: &mut ShouldCauseReequipAnimationEvent<'_>) {
        if !event.slot_changed && event.old.is_some_and(|old| old.item() == event.stack.item()) {
            event.reequip = false;
        }
    }

    /// How full it is, as a bar.
    fn item_bar(&self, _host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        let Some(mi) = magazine_index(event.stack) else { return };
        let rounds = data::mag_rounds(event.stack);
        let cap = guns::MAGAZINES[mi].capacity;
        let width = (rounds * 13 + cap - 1) / cap;
        *event.bar = Some((width.clamp(0, 13), 0x00E0_B040));
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let Some(mi) = magazine_index(event.stack) else { return };
        let rounds = data::mag_rounds(event.stack);
        let cap = guns::MAGAZINES[mi].capacity;
        let caliber = caliber_of(guns::MAGAZINES[mi].ammo);
        if guns::MAGAZINES[mi].coupled {
            let (half, front) = (cap / 2, data::mag_front(event.stack, mi));
            let line = format!("Rounds: {front}/{half} + {}/{half} ({caliber})", (rounds - front).max(0));
            let _ = event.lines.push((Text::literal(line), 0xFFFF_DD88));
        } else {
            let _ = event.lines.push((Text::literal(format!("Rounds: {rounds}/{cap} ({caliber})")), 0xFFFF_DD88));
        }
        let pending = data::mag_pending(event.stack);
        if pending > 0 {
            let _ = event.lines.push((Text::literal(format!("+{pending} going in")), 0xFFAA_AAAA));
        }
    }
}

/// Whether a right click now would use what the crosshair is on: a block that does something when used (doors,
/// trapdoors, gates, buttons, levers, containers, workstations, beds, signs...) or an entity one rides, trades with
/// or opens (villagers, horses, boats, minecarts, item frames, helicopters).
fn use_target_usable(host: &dyn ClientHost) -> bool {
    let h: &dyn Host = host;
    match host.crosshair_target() {
        Some(CrosshairTarget::Block { state, .. }) => {
            let full = h.block_state_string(state).unwrap_or_default();
            usable_block(full.split('[').next().unwrap_or_default())
        }
        Some(CrosshairTarget::Entity { entity, .. }) => entity
            .kind(h)
            .and_then(|k| k.id(h).map(|id| usable_entity(&id.to_string())))
            .unwrap_or(false),
        _ => false,
    }
}

fn usable_block(id: &str) -> bool {
    let id = id.strip_prefix("minecraft:").unwrap_or(id);
    const ENDS: [&str; 12] = [
        "_door", "_trapdoor", "_fence_gate", "_button", "_bed", "_shulker_box", "_sign", "_hanging_sign", "anvil",
        "cauldron", "campfire", "_table",
    ];
    const EXACT: [&str; 34] = [
        "lever", "chest", "trapped_chest", "ender_chest", "barrel", "furnace", "blast_furnace", "smoker",
        "brewing_stand", "hopper", "dropper", "dispenser", "crafter", "loom", "grindstone", "stonecutter", "lectern",
        "bell", "note_block", "repeater", "comparator", "daylight_detector", "cake", "composter", "beacon", "jukebox",
        "respawn_anchor", "flower_pot", "chiseled_bookshelf", "decorated_pot", "command_block", "structure_block",
        "jigsaw", "vault",
    ];
    if id.starts_with("iron_") && (id.ends_with("_door") || id.ends_with("_trapdoor")) {
        return false;
    }
    id.starts_with("potted_") || id.ends_with("candle_cake") || EXACT.contains(&id) || ENDS.iter().any(|e| id.ends_with(e))
}

fn usable_entity(id: &str) -> bool {
    if id.starts_with("helicopters:") {
        return true;
    }
    let id = id.strip_prefix("minecraft:").unwrap_or(id);
    const EXACT: [&str; 15] = [
        "villager", "wandering_trader", "horse", "donkey", "mule", "llama", "trader_llama", "camel", "skeleton_horse",
        "zombie_horse", "strider", "pig", "item_frame", "glow_item_frame", "happy_ghast",
    ];
    EXACT.contains(&id) || id.ends_with("boat") || id.ends_with("raft") || id.ends_with("minecart")
}

/// What a stack shows for item model property `property`: a gun draws the magazine in it (none, standard, extended,
/// or a drum, which needs the whole gun drawn smaller to fit a slot: `gunworks:fit`) and what is fitted on it; a
/// magazine with rounds shows its top round. `None` draws the fallback.
fn select_property(property: &str, stack: &ItemStack) -> Option<String> {
    if property == "gunworks:view" {
        return Some(if data::is_drawn_big(stack) { "big" } else { "slot" }.to_owned());
    }
    if gun_index(stack).is_some() && property != "gunworks:state" {
        let kit = data::kit(stack);
        let state = data::gun_state(stack);
        let drum = state.mag.is_some() && guns::MAGAZINES[state.kind].look == "drum";
        let value = match property {
            "gunworks:fit" => drum.then_some("drum"),
            "gunworks:optic" => kit.optic().map(|o| o.look),
            "gunworks:muzzle" => kit.muzzle.then_some("suppressor"),
            "gunworks:rail" => kit.laser.then_some("laser"),
            _ => return None,
        };
        return Some(value.unwrap_or("none").to_owned());
    }
    if property != "gunworks:state" {
        return None;
    }
    if gun_index(stack).is_some() {
        let state = data::gun_state(stack);
        let value = match state.mag {
            // (A gun loaded straight in has no magazine to draw.)
            _ if guns::GUNS[gun_index(stack).unwrap_or(0)].cylinder > 0 => "nomag",
            None => "nomag",
            Some(_) => guns::MAGAZINES[state.kind].look,
        };
        Some(value.to_owned())
    } else if let Some(mi) = magazine_index(stack) {
        let coupled = guns::MAGAZINES[mi].coupled;
        Some(data::mag_look(coupled, data::mag_rounds(stack), data::mag_front(stack, mi)).to_owned())
    } else {
        None
    }
}

// ------------------------------------------------------------------------------------------------ the mod

/// The registry key of item `id`, asked for only the first time.
fn key_of(r: &mut dyn Registrar, made: &mut Vec<(&'static str, ItemKey)>, id: &'static str) -> ItemKey {
    if let Some((_, key)) = made.iter().find(|(seen, _)| *seen == id) {
        return *key;
    }
    let key = r.item_key(id);
    made.push((id, key));
    key
}

#[derive(Default)]
struct Mod;

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let (action, events, skin) = {
            let mut handlers = r.payload_handlers();
            // Optional: a client with Gunworks still joins servers without it (its messages just stay unused there).
            let mut payloads = handlers.registrar("2").optional();
            let action = payloads.play_to_server_typed::<i32>(PayloadId("gunworks:action".into()), |value, ctx| {
                server::on_action(value, ctx)
            });
            let events = payloads.play_to_client_typed::<i32>(PayloadId("gunworks:event".into()), |value, _ctx| {
                client::on_event(value);
                Ok(())
            });
            let skin = payloads.play_to_client_typed::<String>(PayloadId("gunworks:skin".into()), |value, _ctx| {
                skin::on_told(&value);
                Ok(())
            });
            (action, events, skin)
        };
        let _ = ACTION.set(action);
        let _ = EVENTS.set(events);
        let _ = LOW_READY.set(r.register_arm_pose("gunworks:low_ready", true, true));
        let _ = SKIN.set(skin);
        if let Ok(k) = r.register_attachment_type(AttachmentDescriptor::new("gunworks:hits", Compound::new)) {
            let _ = HITS.set(k);
        }
        debug::note("register: payloads gunworks:action and gunworks:event");

        // Each item's key asked for once: the guns and magazines share their rounds.
        let mut made: Vec<(&'static str, ItemKey)> = Vec::new();
        let mut list: Vec<GunKeys> = Vec::new();
        for gun in guns::GUNS {
            let item = key_of(r, &mut made, gun.item);
            r.item_part(item, GunPart);
            let ammo = key_of(r, &mut made, gun.ammo);
            list.push(GunKeys { item, ammo });
        }
        let mut mags: Vec<MagKeys> = Vec::new();
        for mag in guns::MAGAZINES {
            let item = key_of(r, &mut made, mag.item);
            r.item_part(item, MagazinePart);
            let ammo = key_of(r, &mut made, mag.ammo);
            mags.push(MagKeys { item, ammo });
        }
        let optics: Vec<ItemKey> = guns::OPTICS.iter().map(|o| r.item_key(o.item)).collect();
        let red_dot = optics[0];
        let suppressor = r.item_key("gunworks:suppressor");
        let rifle_suppressor = r.item_key("gunworks:rifle_suppressor");
        let laser = r.item_key("gunworks:laser");
        let east_suppressor = r.item_key("gunworks:east_suppressor");
        let rail_adapter = r.item_key("gunworks:ak_rail_adapter");
        let night_vision = r.effect_key("minecraft:night_vision");
        let gear_items: Vec<ItemKey> = gear::GEAR.iter().map(|g| r.item_key(g.item)).collect();
        for k in &gear_items {
            r.item_part(*k, GearPart);
        }
        let att_items: Vec<ItemKey> = gear::ATTACHMENTS.iter().map(|a| r.item_key(a.item)).collect();
        let battery = r.item_key("gunworks:battery_9v");
        for k in att_items.iter().chain([&battery]) {
            r.item_part(*k, NotePart);
        }
        let same = || AttachmentCodec::<Compound> { encode: |c, _| Ok(Some(c.clone())), decode: |c, _| Ok(c.clone()) };
        let same_sync = || AttachmentSyncCodec::<Compound> { encode: |c, _, _| Ok(Some(c.clone())), decode: |c, _| Ok(c.clone()) };
        let gear_key = r
            .register_attachment_type(AttachmentDescriptor::new("gunworks:gear", Compound::new).serialize(same()).copy_on_death())
            .expect("gunworks:gear");
        let gear_look = r
            .register_attachment_type(AttachmentDescriptor::new("gunworks:gear_look", Compound::new).sync(same_sync()))
            .expect("gunworks:gear_look");
        r.menu_part(gear_server::MENU, GearMenuPart);
        gear_menu::register(r);
        debug::note("register: item keys");
        let _ = KEYS.set(Keys {
            guns: list,
            mags,
            red_dot,
            optics,
            suppressor,
            rifle_suppressor,
            east_suppressor,
            rail_adapter,
            laser,
            night_vision,
            smoke: r.particle_key("minecraft:smoke"),
            crit: r.particle_key("minecraft:crit"),
            damage: r.particle_key("minecraft:damage_indicator"),
            block: r.particle_key("minecraft:block"),
            gear_items,
            att_items,
            battery,
            gear: gear_key,
            gear_look,
        });
        r.register_key_mapping(
            KeyRegistration::new(KEY_RELOAD, "key.keyboard.r")
                .label("key.gunworks.reload")
                .category("gunworks.category.controls")
                .context(KeyConflictContext::InGame),
        );
        r.register_key_mapping(
            KeyRegistration::new(KEY_INSPECT, "key.keyboard.i")
                .label("key.gunworks.inspect")
                .category("gunworks.category.controls")
                .context(KeyConflictContext::InGame),
        );
        r.register_key_mapping(
            KeyRegistration::new(KEY_LASER, "key.keyboard.z")
                .label("key.gunworks.laser")
                .category("gunworks.category.controls")
                .context(KeyConflictContext::InGame),
        );
        r.register_key_mapping(
            KeyRegistration::new(KEY_FIRE_MODE, "key.keyboard.x")
                .label("key.gunworks.fire_mode")
                .category("gunworks.category.controls")
                .context(KeyConflictContext::InGame),
        );
        r.register_key_mapping(
            KeyRegistration::new(KEY_ZERO_UP, "key.keyboard.page.up")
                .label("key.gunworks.zero_up")
                .category("gunworks.category.controls")
                .context(KeyConflictContext::InGame),
        );
        r.register_key_mapping(
            KeyRegistration::new(KEY_GEAR, "key.keyboard.h")
                .label("key.gunworks.gear")
                .category("gunworks.category.controls")
                .context(KeyConflictContext::InGame),
        );
        r.register_key_mapping(
            KeyRegistration::new(KEY_NVG, "key.keyboard.y")
                .label("key.gunworks.nvg")
                .category("gunworks.category.controls")
                .context(KeyConflictContext::InGame),
        );
        r.register_key_mapping(
            KeyRegistration::new(KEY_ZERO_DOWN, "key.keyboard.page.down")
                .label("key.gunworks.zero_down")
                .category("gunworks.category.controls")
                .context(KeyConflictContext::InGame),
        );
    }

    /// A magazine left with rounds still to go in is loaded on.
    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        server::track(event.player);
        gear_server::resend_look(event.player);
        // Their own skin for their arms in first person.
        if let Some(player) = host.player(event.player)
            && let Some(told) = skin::told(player, &*host)
            && let Some(token) = SKIN.get()
        {
            let _ = token.send(host, player, &told);
            debug::note(format!("skin: told {} theirs", event.name));
        }
    }

    fn player_logged_out(&self, _host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        gear_server::left(event.player);
        nv::left(event.player);
    }

    fn player_respawned(&self, _host: &mut dyn ServerHost, event: &mut PlayerRespawnedEvent<'_>) {
        gear_server::resend_look(event.player);
    }

    fn player_changed_dimension(&self, _host: &mut dyn ServerHost, event: &mut PlayerChangedDimensionEvent<'_>) {
        gear_server::resend_look(event.player);
    }

    /// Guns are found, not made: a chest being filled may hold some, the stronger the harder the place.
    fn container_loot_filled(&self, _level: &dyn LevelHost, event: &mut ContainerLootFilledEvent<'_, '_>) {
        loot::filled(event);
    }

    /// A trial chamber's vault giving its reward: it may give a gun too.
    fn vault_loot(&self, host: &mut dyn ServerHost, event: &mut VaultLootEvent<'_>) {
        loot::vault(host, event.pos);
    }

    /// Once a tick: the hook fires at its start and its end, and only the end is used.
    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            server::tick(host);
            gear_server::tick(host);
            nv::tick(host);
        }
    }

    /// A gear window was installed: the worn gear goes into it.
    fn player_container_open(&self, host: &mut dyn ServerHost, event: &mut PlayerContainerOpenEvent<'_>) {
        gear_server::filled(host, event);
    }

    /// A player died: their gear drops with what it holds.
    fn living_drops(&self, host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        gear_server::drops(host, event);
        Flow::Continue
    }

    /// E opens the gear window (the inventory with the worn gear and what it carries) in place of the plain
    /// inventory, as DayZ's inventory always shows the gear. On a server without Gunworks (no gear window comes)
    /// E falls back to the plain inventory.
    /// Shift+E opens the plain inventory still (its crafting grid).
    fn screen_opening(&self, host: &dyn ClientHost, event: &mut ScreenOpeningEvent<'_>) -> Option<ScreenOpening> {
        let new = event.new;
        if new.menu == Some(gear_server::MENU) {
            GEAR_ASKED.store(0, std::sync::atomic::Ordering::Relaxed);
            return None;
        }
        let plain = new.id == "inventory" && new.menu.is_none() && new.title.is_none();
        let shift = matches!(compat::InputCompat::mapping_physical_down(host, "key.sneak"), Ok(Some(true)));
        if !plain || shift || GEAR_UNAVAILABLE.load(std::sync::atomic::Ordering::Relaxed) {
            return None;
        }
        E_GEAR.store(true, std::sync::atomic::Ordering::Relaxed);
        Some(ScreenOpening::Cancel)
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        panel::tick(host);
        let tick = client::client(|c| c.tick);
        if E_GEAR.swap(false, std::sync::atomic::Ordering::Relaxed) {
            if let Some(a) = ACTION.get() {
                let _ = a.send(host, &gear_server::OPEN);
            }
            GEAR_ASKED.store(tick.max(1), std::sync::atomic::Ordering::Relaxed);
        }
        let asked = GEAR_ASKED.load(std::sync::atomic::Ordering::Relaxed);
        if asked > 0 && tick > asked + 20 {
            // No gear window came: this server has no Gunworks; E opens the plain inventory from now on.
            GEAR_ASKED.store(0, std::sync::atomic::Ordering::Relaxed);
            GEAR_UNAVAILABLE.store(true, std::sync::atomic::Ordering::Relaxed);
            debug::note("gear: no gear window from the server, E opens the plain inventory");
        }
        if host.is_paused() {
            client::paused();
        } else {
            client::tick(host);
            skin::tick(host);
            gear_render::tick(host);
            while compat::InputCompat::consume_click(host, MOD_ID, KEY_GEAR) {
                if let Some(a) = ACTION.get() {
                    let _ = a.send(host, &gear_server::OPEN);
                }
            }
            while compat::InputCompat::consume_click(host, MOD_ID, KEY_NVG) {
                if let Some(a) = ACTION.get() {
                    let _ = a.send(host, &nv::TOGGLE);
                }
            }
            nv_view::tick(host);
        }
    }

    fn client_level_unload(&self, _host: &mut dyn ClientHost, _event: &mut ClientLevelUnloadEvent<'_>) {
        client::reset();
        skin::reset();
        gear_render::reset();
    }

    /// The middle button, for the magazine check: heard here as it goes down, whatever the pick-block mapping makes
    /// of it.
    fn mouse_button_pre(&self, host: &mut dyn ClientHost, event: &mut MouseButtonPreEvent) -> Flow {
        if event.button == 2 && event.pressed && host.playing() {
            client::middle_pressed();
        }
        Flow::Continue
    }

    /// And through the pick-block mapping, for a player who moved it off the middle button.
    fn key_mapping_pre(&self, _host: &mut dyn ClientHost, event: &mut KeyMappingPreEvent<'_>) -> Flow {
        if event.pressed && event.mapping == "key.pickItem" {
            client::middle_pressed();
        }
        Flow::Continue
    }

    /// With a gun in hand the mouse buttons are the trigger, the sights and the magazine check; with a magazine, the
    /// middle button counts it.
    fn interaction_key_mapping_triggered(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut InteractionKeyMappingTriggeredEvent,
    ) -> Flow {
        let what = client::client(|c| c.held.as_ref().map(|h| matches!(h.what, client::What::Gun(..))));
        // A right click on something usable (a door, a chest, a villager, a boat...) uses it, gun or not; the gun
        // doesn't aim while that click is held.
        if what.is_some() && event.key == InteractionKey::Use {
            let on_thing = client::USE_ON_THING.load(std::sync::atomic::Ordering::Relaxed);
            if on_thing || (event.attempt == InteractionAttempt::Press && use_target_usable(&*_host)) {
                client::USE_ON_THING.store(true, std::sync::atomic::Ordering::Relaxed);
                return Flow::Continue;
            }
        }
        let blocked = match what {
            Some(true) => true,
            Some(false) => matches!(event.key, InteractionKey::Use | InteractionKey::PickBlock),
            None => false,
        };
        if blocked {
            event.cancelled = true;
            event.swing_hand = false;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn compute_fov(&self, _host: &dyn ClientHost, event: &mut ComputeFovEvent) {
        // Aimed: the gun's own small zoom, or a scope's magnification (a variable one at its step).
        let zoom = client::client(|c| match c.held.as_ref() {
            Some(h) if let client::What::Gun(gi, _) = h.what => {
                let aim = anim::smooth(anim::lerp(c.aim_prev, c.aim, event.partial));
                let scope = data::kit(&h.stack).optic().is_some_and(|o| !o.zoom.is_empty());
                // (A scope's view is its own: the gun's slight zoom on iron sights doesn't add to it.)
                Some((if scope { 1.0 } else { guns::GUNS[gi].zoom }, c.zoom_now(), aim))
            }
            _ => None,
        });
        if let Some((gun_zoom, m, aim)) = zoom {
            // The gun's own slight zoom on the sights, then the magnification (a scope's, or the wheel's on sights).
            let d = event.degrees * anim::lerp(1.0, gun_zoom, aim);
            let d = if m > 1.0 {
                let magnified = (2.0 * ((d.to_radians() / 2.0).tan() / m).atan()).to_degrees();
                anim::lerp(d, magnified, aim)
            } else {
                d
            };
            event.degrees = d;
        }
        let degrees = event.degrees;
        client::client(|c| c.fov = degrees);
    }

    /// Aimed, the wheel zooms (Shift + wheel zeroes); it never changes the hotbar slot then.
    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut MouseScrollingEvent) -> Flow {
        let steps = event.accumulated[1];
        let shift = matches!(crate::compat::InputCompat::mapping_physical_down(&*host, "key.sneak"), Ok(Some(true)));
        if steps != 0 && client::client(|c| c.turn_scope(steps, shift)) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// The kick of recent shots tilts the view, as the game's camera shake did.
    fn render_view_transform(&self, host: &dyn ClientHost, event: &mut RenderViewTransformEvent<'_, '_>) {
        render::shake(host, event);
    }

    fn render_hand(&self, host: &dyn ClientHost, event: &mut RenderHandEvent<'_, '_>) -> Flow {
        render::render_hand(host, event)
    }

    fn standalone_models(&self, _cx: &RegistrationContext, event: &mut StandaloneModelsEvent<'_>) {
        for name in render::model_files() {
            event.register_model(format!("gunworks:gun/{name}"));
        }
        for name in gear_render::model_files() {
            event.register_model(name);
        }
    }

    /// The worn gear's layer on both player models (it draws in screens too, where the render hooks don't run).
    fn register_entity_layers(&self, _context: &RegistrationContext, event: &mut RegisterEntityLayersEvent<'_>) {
        for (target, slim) in [(PlayerModel::Wide, false), (PlayerModel::Slim, true)] {
            if let Err(e) = event.layers.add(LayerTarget::Player(target), std::sync::Arc::new(gear_render::GearLayer { slim })) {
                debug::note(format!("gear: no layer on the {target:?} player: {e:?}"));
            }
        }
    }

    /// Vanilla's first-person arm (empty hand, maps): the sleeves and gloves worn.
    fn render_arm(&self, _host: &dyn ClientHost, event: &mut RenderArmEvent<'_>) -> Flow {
        let slim = gear_render::local_slim().unwrap_or(false);
        let draw = &mut *event.draw;
        draw.push();
        // From the arm model's origin to the arm's pivot (texels: the right arm hangs from x -5, y 2).
        draw.translate([if event.left { 5.0 } else { -5.0 } / 16.0, 2.0 / 16.0, 0.0]);
        gear_render::first_person_arm(draw, !event.left, slim);
        draw.pop();
        Flow::Continue
    }

    /// Clothes hide the skin's outer layer they cover (it would show through them).
    fn render_player_pre(&self, _host: &dyn ClientHost, event: &mut RenderPlayerPreEvent<'_>) -> Flow {
        gear_render::pre(event);
        Flow::Continue
    }

    /// Worn gear, drawn on each player.
    fn render_player_post(&self, _host: &dyn ClientHost, event: &mut RenderPlayerPostEvent<'_>) {
        gear_render::render(event);
    }

    fn model_baking_completed(&self, host: &mut dyn ClientHost, _event: &mut ModelBakingCompletedEvent) {
        render::load(host);
        gear_render::load(host);
    }

    /// Each property's cases are the strings of their `when`; each stack answers through `select_property`.
    fn register_select_item_model_property(
        &self,
        _cx: &RegistrationContext,
        event: &mut RegisterSelectItemModelPropertyEvent<'_>,
    ) {
        for p in ["gunworks:state", "gunworks:fit", "gunworks:optic", "gunworks:muzzle", "gunworks:rail", "gunworks:view"] {
            let Ok(id) = Identifier::parse(p) else { continue };
            event.register(id, move |_config: &Tag| {
                Ok((
                    |when: &Tag| match when {
                        Tag::String(s) => Ok(s.to_string_lossy()),
                        _ => Err("expected a string".to_owned()),
                    },
                    move |_host: &dyn ClientHost, input: &ItemModelPropertyInput<'_>| select_property(p, input.stack),
                ))
            });
        }
    }

    /// Seen from outside, a gun is held in both hands: at the low ready, the muzzle down ahead, and up at the eye
    /// (the crossbow's aim, which follows the look) while this player aims.
    fn get_arm_pose(&self, host: &dyn ClientHost, event: &mut GetArmPoseEvent<'_>) -> Option<ArmPose> {
        if event.hand != Hand::Main || gun_index(event.stack).is_none() {
            return None;
        }
        let me = host.local_player().map(|p| p.entity().id());
        let aiming = me == Some(event.entity_id) && client::client(|c| c.aim > 0.5);
        match LOW_READY.get() {
            Some(low) if !aiming => Some(ArmPose::Custom(*low)),
            _ => Some(ArmPose::CrossbowHold),
        }
    }

    /// The low ready: the right hand on the grip below the chest, the left across on the handguard (a pistol's on
    /// the right hand), so the gun points down ahead, as it is carried.
    fn arm_pose_transform(&self, _host: &dyn ClientHost, event: &mut ArmPoseTransformEvent<'_>) {
        if LOW_READY.get() != Some(&event.pose) {
            return;
        }
        let rifle = event.humanoid.main_hand.and_then(gun_index).is_some_and(|g| guns::GUNS[g].rifle);
        let (right, left) = if rifle {
            ([-0.95, -0.12, 0.0], [-1.15, 0.62, 0.0])
        } else {
            ([-1.0, -0.28, 0.0], [-1.05, 0.48, 0.0])
        };
        event.angles.right = right;
        event.angles.left = left;
    }

    fn item_stacked_on_other(&self, host: HostSide, event: &mut ItemStackedOnOtherEvent<'_, '_>) -> Flow {
        server::stacked_on_other(host, event)
    }

    /// A part the creative screen fitted through the weapon panel stays on its cursor: thrown out when the screen
    /// closes, it is not dropped in the world.
    fn creative_slot(&self, host: &mut dyn ServerHost, event: &mut CreativeSlotEvent<'_>) -> Flow {
        server::creative_slot(host, event)
    }

    /// The weapon panel beside the inventory, as DayZ's "in hands": the gun, what is on it and in it.
    fn screen_render_foreground(&self, host: &dyn ClientHost, event: &mut ScreenRenderForegroundEvent<'_>) {
        panel::draw(host, event.draw, event.screen);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        panel::tooltip(host, event.draw, event.screen);
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if panel::click(host, event.screen, event.button) {
            PANEL_PRESS.store(true, std::sync::atomic::Ordering::Relaxed);
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// The release of a press the panel took goes no further: the screen would take it for a click outside its
    /// window and throw what is on the cursor (a part just taken off, a magazine that doesn't fit) to the ground.
    fn screen_mouse_button_released_pre(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if PANEL_PRESS.swap(false, std::sync::atomic::Ordering::Relaxed) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_exclusion_areas(&self, _host: &dyn ClientHost, event: &mut ScreenExclusionAreasEvent<'_>) {
        if let Some(a) = panel::area(event.screen) {
            event.areas.push(a.rect);
        }
    }

    /// The HUD layer draws itself: not while the HUD is hidden (F1), as the game left mod layers out then.
    fn register_gui_layers(&self, _cx: &RegistrationContext, event: &mut RegisterGuiLayersEvent<'_>) {
        event.layers.register(
            hud::LAYER.to_owned(),
            GuiLayerPlacement::Above("minecraft:crosshair".to_owned()),
            Box::new(|host: &dyn ClientHost, draw: &mut dyn DrawContext| {
                if matches!(host.hud_mode(), HudMode::AllVisible) {
                    hud::draw(host, draw);
                }
            }),
        );
    }

    /// Our own crosshair stands in for vanilla's while a gun is held.
    fn gui_layer_pre(&self, _host: &dyn ClientHost, event: &mut GuiLayerPreEvent<'_>) -> Flow {
        if event.layer == "minecraft:crosshair"
            && client::client(|c| c.held.as_ref().is_some_and(|h| matches!(h.what, client::What::Gun(..))))
        {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }
}
