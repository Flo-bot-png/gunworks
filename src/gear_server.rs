//! Gear on the server: what a player wears is kept on them (`gunworks:gear`: each worn piece as an item, its
//! attachments and what it holds packed inside it, as DayZ's gear carries its contents); the gear window
//! (`gunworks:gear`, `J`) shows it unpacked; right-clicking a piece of gear puts it on; it stops bullets, feeds
//! reloads from its pouches and drops with its contents on death.
//!
//! In the window, a worn piece holds its contents packed only while it is moved: a click that would take it packs
//! its attachments and room into it first, and at the end of each tick whatever worn piece still holds packed
//! contents is unpacked again into its places. On close everything is packed and kept on the player.

use crate::data;
use crate::gear::{self, Att, Fit, Kind, Thing, Wear, ATTACHMENTS, GEAR, SLOTS, WORN};
use crate::guns::GUNS;
use crate::keys;
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

pub const MENU: &str = "gunworks:gear";
/// The action code a client sends to open its gear window.
pub const OPEN: i32 = 60;

const PACK: &str = "gw";
const WORN_KEYS: [&str; WORN] = ["head", "vest", "belt", "back", "top", "legs", "hands", "feet"];

#[derive(Default)]
struct Srv {
    /// Players whose gear window is open (by uuid), and those whose window wants a look at the end of the tick.
    open: HashSet<u128>,
    opening: HashSet<u128>,
    dirty: HashSet<u128>,
    menu_key: Option<MenuKey>,
    /// The worn look last sent, by player, and the players whose look is to be sent again (they joined, respawned
    /// or changed dimension: their clients start without it).
    looks: HashMap<u128, Compound>,
    resend: HashMap<u128, u32>,
}

static SRV: Mutex<Option<Srv>> = Mutex::new(None);

fn srv<R>(f: impl FnOnce(&mut Srv) -> R) -> R {
    let mut g = SRV.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Srv::default))
}

// ------------------------------------------------------------------------------------------------ items

/// What `stack` is to the gear rules.
pub fn thing(stack: &ItemStack) -> Thing {
    let Some(k) = keys() else { return Thing::Other };
    let item = stack.item();
    if let Some(g) = k.gear_items.iter().position(|i| *i == item) {
        return Thing::Gear(g);
    }
    if let Some(a) = k.att_items.iter().position(|i| *i == item) {
        return Thing::Attachment(a);
    }
    if crate::gun_index(stack).is_some_and(|gi| !GUNS[gi].rifle) {
        return Thing::Pistol;
    }
    Thing::Other
}

fn gear_of(stack: &ItemStack) -> Option<usize> {
    match thing(stack) {
        Thing::Gear(g) => Some(g),
        _ => None,
    }
}

fn attachment_of(stack: &ItemStack) -> Option<usize> {
    match thing(stack) {
        Thing::Attachment(a) => Some(a),
        _ => None,
    }
}

/// A gear item's packed contents: its attachments and its room (the holster's slot first), by place.
#[derive(Clone, Debug, Default)]
pub struct Packed {
    pub atts: Vec<Option<ItemStack>>,
    pub room: Vec<Option<ItemStack>>,
}

impl Packed {
    pub fn is_empty(&self) -> bool {
        self.atts.iter().chain(self.room.iter()).all(|s| s.is_none())
    }
}

fn list_of(host: &dyn Host, stacks: &[Option<ItemStack>]) -> Tag {
    Tag::List(
        stacks
            .iter()
            .map(|s| Tag::Compound(s.as_ref().and_then(|s| s.to_nbt(host)).unwrap_or_default()))
            .collect(),
    )
}

fn stacks_of(host: &dyn Host, tag: Option<&Tag>) -> Vec<Option<ItemStack>> {
    match tag {
        Some(Tag::List(l)) => l
            .iter()
            .map(|t| match t {
                Tag::Compound(c) if !c.is_empty() => ItemStack::from_nbt(host, c),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn pack_tag(stack: &ItemStack) -> Option<Compound> {
    match data::custom_data(stack)?.get(&data::key(PACK)) {
        Some(Tag::Compound(c)) => Some(c.clone()),
        _ => None,
    }
}

/// What gear item `stack` holds packed (nothing if it holds none).
pub fn packed(host: &dyn Host, stack: &ItemStack) -> Packed {
    let Some(c) = pack_tag(stack) else { return Packed::default() };
    Packed { atts: stacks_of(host, c.get(&data::key("att"))), room: stacks_of(host, c.get(&data::key("inv"))) }
}

/// Gear item `stack` holding `p` (its durability kept).
pub fn with_packed(host: &dyn Host, stack: &ItemStack, p: &Packed) -> ItemStack {
    let mut c = data::custom_data(stack).unwrap_or_default();
    let mut pk = pack_tag(stack).unwrap_or_default();
    pk.insert(data::key("att"), list_of(host, &p.atts));
    pk.insert(data::key("inv"), list_of(host, &p.room));
    c.insert(data::key(PACK), Tag::Compound(pk));
    data::with_custom_data(stack, c)
}

/// What is left of gear item `stack`'s protection (its durability when new).
pub fn durability(stack: &ItemStack) -> u32 {
    let max = gear_of(stack).map_or(0, |g| GEAR[g].durability);
    pack_tag(stack).and_then(|c| data::int(&c, "dur")).map_or(max, |d| d.clamp(0, max as i32) as u32)
}

pub fn with_durability(stack: &ItemStack, dur: u32) -> ItemStack {
    let mut c = data::custom_data(stack).unwrap_or_default();
    let mut pk = pack_tag(stack).unwrap_or_default();
    pk.insert(data::key("dur"), Tag::Int(dur as i32));
    c.insert(data::key(PACK), Tag::Compound(pk));
    data::with_custom_data(stack, c)
}

// ------------------------------------------------------------------------------------------------ the worn gear

/// What a player wears (each piece packed), as kept on them.
pub fn worn(host: &mut dyn ServerHost, player: PlayerRef) -> [Option<ItemStack>; WORN] {
    let Some(k) = keys() else { return Default::default() };
    let c = k.gear.get_existing(&mut *host, Holder::Player(player.uuid()), |c| c.cloned()).ok().flatten().unwrap_or_default();
    WORN_KEYS.map(|key| match c.get(&data::key(key)) {
        Some(Tag::Compound(n)) if !n.is_empty() => ItemStack::from_nbt(&*host, n),
        _ => None,
    })
}

/// Keeps what a player wears on them, and shows it to everyone.
pub fn set_worn(host: &mut dyn ServerHost, player: PlayerRef, w: &[Option<ItemStack>; WORN]) {
    let Some(k) = keys() else { return };
    let mut c = Compound::new();
    for (i, key) in WORN_KEYS.iter().enumerate() {
        if let Some(n) = w[i].as_ref().and_then(|s| s.to_nbt(&*host)) {
            c.insert(data::key(key), Tag::Compound(n));
        }
    }
    let _ = k.gear.set(host, Holder::Player(player.uuid()), c);
    update_look(host, player, w);
}

/// The look of what is worn, as clients draw it: the first four places' gear (place in `GEAR` + 1, 0 none), each
/// attachment slot's (place in `ATTACHMENTS` + 1), then the clothes' places, whether the goggles are down, and which
/// holsters hold a pistol (bit 0 the vest's, bit 1 the belt's).
fn look_of(host: &dyn Host, w: &[Option<ItemStack>; WORN], nvg_down: bool) -> Compound {
    let mut ids = vec![0i32; LOOK_IDS];
    let mut pistols = 0;
    for (i, s) in w.iter().enumerate() {
        let Some(s) = s else { continue };
        let Some(g) = gear_of(s) else { continue };
        ids[look_index(i)] = g as i32 + 1;
        let wear = Wear::ALL[i];
        let (a0, _) = gear::att_range(wear);
        let p = packed(host, s);
        // The holster's place comes first in the room (gear::contents_of).
        if gear::holster_of(wear).is_some() && p.room.first().is_some_and(|x| x.is_some()) {
            pistols |= if wear == Wear::Vest { 1 } else { 2 };
        }
        for (j, a) in p.atts.iter().enumerate() {
            if let Some(ai) = a.as_ref().and_then(attachment_of) {
                if let Some(slot) = ids.get_mut(4 + a0 - gear::ATT_HEAD + j) {
                    *slot = ai as i32 + 1;
                }
            }
        }
    }
    let mut c = Compound::new();
    c.insert(data::key("ids"), Tag::IntArray(ids));
    c.insert(data::key("nvg"), Tag::Int(nvg_down as i32));
    c.insert(data::key("pistols"), Tag::Int(pistols));
    c
}

/// The look's ids: the first four places, the six attachment slots, then the other places (clients before the
/// clothes read the first ten).
pub const LOOK_IDS: usize = WORN + 6;

/// Where worn place `i`'s gear is in the look's ids.
pub fn look_index(i: usize) -> usize {
    if i < 4 { i } else { i + 6 }
}

fn update_look(host: &mut dyn ServerHost, player: PlayerRef, w: &[Option<ItemStack>; WORN]) {
    let down = crate::nv::goggles_down(player.uuid());
    let c = look_of(&*host, w, down);
    send_look(host, player, c);
}

/// The look of what an open gear window holds (its pieces unpacked into their places), so the player in the window
/// and everyone around see each change at once.
fn window_look(host: &dyn Host, menu: MenuRef, nvg_down: bool) -> Compound {
    let slot = |i: usize| menu.slot(host, i).flatten();
    let mut ids = vec![0i32; LOOK_IDS];
    for i in 0..WORN {
        if let Some(g) = slot(i).as_ref().and_then(gear_of) {
            ids[look_index(i)] = g as i32 + 1;
        }
    }
    for j in 0..6 {
        if let Some(a) = slot(gear::ATT_HEAD + j).as_ref().and_then(attachment_of) {
            ids[4 + j] = a as i32 + 1;
        }
    }
    let pistols = slot(gear::HOLSTER_VEST).is_some() as i32 | (slot(gear::HOLSTER_BELT).is_some() as i32) << 1;
    let mut c = Compound::new();
    c.insert(data::key("ids"), Tag::IntArray(ids));
    c.insert(data::key("nvg"), Tag::Int(nvg_down as i32));
    c.insert(data::key("pistols"), Tag::Int(pistols));
    c
}

fn send_look(host: &mut dyn ServerHost, player: PlayerRef, c: Compound) {
    let Some(k) = keys() else { return };
    let uuid = player.uuid();
    if srv(|s| s.looks.get(&uuid) == Some(&c)) {
        return;
    }
    srv(|s| s.looks.insert(uuid, c.clone()));
    let _ = k.gear_look.set(host, Holder::Player(uuid), c);
    let _ = k.gear_look.sync_data(host, Holder::Player(uuid));
}

/// Whether the helmet a player wears has the goggles on it.
pub fn goggles_fitted(host: &mut dyn ServerHost, player: PlayerRef) -> bool {
    let w = worn(host, player);
    let Some(helmet) = w[Wear::Head as usize].as_ref() else { return false };
    packed(&*host, helmet).atts.first().and_then(|a| a.as_ref()).and_then(attachment_of).is_some_and(|a| ATTACHMENTS[a].kind == Att::Nvg)
}

/// Refreshes a player's look (the goggles went up or down).
pub fn refresh_look(host: &mut dyn ServerHost, player: PlayerRef) {
    let w = worn(host, player);
    update_look(host, player, &w);
}

/// Whether a player's gear window is open (their gear is in it, not on them).
pub fn window_open(uuid: u128) -> bool {
    srv(|s| s.open.contains(&uuid))
}

// ------------------------------------------------------------------------------------------------ the window

fn menu_key(host: &dyn Host) -> Option<MenuKey> {
    if let Some(k) = srv(|s| s.menu_key) {
        return Some(k);
    }
    let k = host.menu_keys().into_iter().find(|k| k.id(host).is_some_and(|id| id.as_ref() as &str == MENU))?;
    srv(|s| s.menu_key = Some(k));
    Some(k)
}

/// The fit of the gear a window shows (read by `slot`).
fn fit_from(slot: impl Fn(usize) -> Option<ItemStack>) -> Fit {
    let mut fit = Fit::default();
    for i in 0..WORN {
        fit.worn[i] = slot(i).as_ref().and_then(gear_of);
    }
    for i in 0..6 {
        fit.atts[i] = slot(gear::ATT_HEAD + i).as_ref().and_then(attachment_of);
    }
    fit
}

/// Opens the gear window. The worn pieces go into it once the game has installed it (`filled`).
pub fn open(host: &mut dyn ServerHost, player: PlayerRef) {
    let uuid = player.uuid();
    if window_open(uuid) || srv(|s| s.opening.contains(&uuid)) {
        return;
    }
    let Some(key) = menu_key(&*host) else {
        crate::debug::note("gear: no menu type gunworks:gear");
        return;
    };
    let mut req = ModMenuOpen::new(key, Text::translate("gear.gunworks.title", vec![]));
    req.data = Fit::default().masks().to_vec();
    srv(|s| s.opening.insert(uuid));
    match player.open_mod_menu(host, req) {
        Ok(Some(_)) => {}
        other => {
            srv(|s| s.opening.remove(&uuid));
            crate::debug::note(format!("gear: window did not open ({other:?})"));
        }
    }
}

/// The game installed a window: if it is a gear window being opened, the worn gear goes in (packed, unpacked at
/// the end of the tick) and is no longer kept on the player until it closes.
pub fn filled(host: &mut dyn ServerHost, event: &mut PlayerContainerOpenEvent<'_>) {
    if event.menu_type != MENU {
        return;
    }
    let uuid = event.player;
    if !srv(|s| s.opening.remove(&uuid)) {
        return;
    }
    let (Some(player), Some(menu)) = (host.player(uuid), event.menu) else { return };
    let w = worn(host, player);
    let r = host.transaction(|h, tx| {
        for (i, s) in w.iter().enumerate() {
            if let Some(s) = s {
                let place = ItemPlace::MenuSlot { menu, slot: i };
                if place.insert(h, tx, &ItemResource::of(s), 1).map_err(|_| ())? != 1 {
                    return Err(());
                }
            }
        }
        Ok(())
    });
    if r.is_err() {
        crate::debug::note("gear: could not put the worn gear into the window; closing it");
        let _ = menu.close_container(host);
        return;
    }
    srv(|s| s.open.insert(uuid));
    if let Some(k) = keys() {
        let _ = k.gear.set(host, Holder::Player(player.uuid()), Compound::new());
    }
    settle(host, player);
    crate::debug::note(format!("gear: window opened for {uuid:x} with {:?}", w.iter().map(|s| s.is_some()).collect::<Vec<_>>()));
}

/// A window's tidy-up at the end of a tick: worn pieces holding packed contents unpack them into their places, and
/// the client is told which slots are in use.
fn settle(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(menu) = player.container_menu(&*host) else { return };
    if menu.kind(&*host).flatten().as_deref() != Some(MENU) {
        return;
    }
    for i in 0..WORN {
        let Some(stack) = menu.slot(&*host, i).flatten() else { continue };
        if gear_of(&stack).is_none() {
            continue;
        }
        let p = packed(&*host, &stack);
        if p.is_empty() && pack_tag(&stack).is_none_or(|c| c.get(&data::key("att")).is_none()) {
            continue;
        }
        let (att_slots, room_slots) = gear::contents_of(Wear::ALL[i]);
        let stripped = strip(&stack);
        let r = host.transaction(|h, tx| {
            let place = ItemPlace::MenuSlot { menu, slot: i };
            if place.exchange(h, tx, &ItemResource::of(&stripped), 1).map_err(|_| ())? != 1 {
                return Err(());
            }
            for (slots, items) in [(&att_slots, &p.atts), (&room_slots, &p.room)] {
                for (j, it) in items.iter().enumerate() {
                    let (Some(it), Some(&s)) = (it, slots.get(j)) else { continue };
                    let place = ItemPlace::MenuSlot { menu, slot: s };
                    if place.insert(h, tx, &ItemResource::of(it), it.count()).map_err(|_| ())? != it.count() {
                        return Err(());
                    }
                }
            }
            Ok(())
        });
        if r.is_err() {
            crate::debug::note(format!("gear: could not unpack slot {i}"));
        }
    }
    let fit = fit_from(|i| menu.slot(&*host, i).flatten());
    for (i, m) in fit.masks().iter().enumerate() {
        let _ = menu.set_data_slot(host, i, *m);
    }
    let look = window_look(&*host, menu, crate::nv::goggles_down(player.uuid()));
    send_look(host, player, look);
}

/// Gear item `stack` without its packed contents (its durability kept).
fn strip(stack: &ItemStack) -> ItemStack {
    let mut c = data::custom_data(stack).unwrap_or_default();
    let mut pk = pack_tag(stack).unwrap_or_default();
    pk.remove(&data::key("att"));
    pk.remove(&data::key("inv"));
    c.insert(data::key(PACK), Tag::Compound(pk));
    data::with_custom_data(stack, c)
}

/// The window's rules: what goes where, what may come off (a pouch with something in it stays on).
pub fn slot_rules(event: &mut MenuSlotRulesEvent<'_>) {
    if event.container != MenuContainer::Main || event.slot >= SLOTS {
        return;
    }
    let ctx = event.context;
    let fit = fit_from(|i| ctx.slot(MenuContainer::Main, i));
    let kind = fit.kind(event.slot);
    event.may_place = event.may_place && gear::may_place(&fit, event.slot, thing(event.stack));
    if matches!(kind, Kind::Worn(_) | Kind::Attach(..) | Kind::Holster(_)) {
        event.max_stack = event.max_stack.min(1);
    }
    if matches!(kind, Kind::Attach(..)) {
        let freed = gear::freed_by(&fit, event.slot);
        if freed.iter().any(|s| ctx.slot(MenuContainer::Main, *s).is_some()) {
            event.may_pickup = false;
        }
    }
    if kind == Kind::Unused {
        event.may_place = false;
    }
}

/// A shift-click on a piece of gear in the player's inventory while its place is taken: the two swap, as in DayZ
/// (the piece worn goes into that inventory slot with its attachments and room packed in it).
fn swap_in(host: &mut dyn ServerHost, event: &MenuClickedEvent<'_>) -> Option<Flow> {
    if event.mode != 1 || event.slot < SLOTS as i32 {
        return None;
    }
    let player = host.player(event.uuid)?;
    let menu = player.container_menu(&*host)?;
    let s = event.slot as usize;
    let new = menu.slot(&*host, s).flatten()?;
    let g = gear_of(&new)?;
    if new.count() != 1 {
        return None;
    }
    let w = GEAR[g].wear as usize;
    let old = menu.slot(&*host, w).flatten()?;
    let (att_slots, room_slots) = gear::contents_of(Wear::ALL[w]);
    let read = |i: &usize| menu.slot(&*host, *i).flatten();
    let p = Packed { atts: att_slots.iter().map(read).collect(), room: room_slots.iter().map(read).collect() };
    let full = if p.is_empty() { old.clone() } else { with_packed(&*host, &old, &p) };
    let r = host.transaction(|h, tx| {
        for (i, it) in room_slots.iter().zip(p.room.iter()).chain(att_slots.iter().zip(p.atts.iter())) {
            let Some(it) = it else { continue };
            let place = ItemPlace::MenuSlot { menu, slot: *i };
            if place.extract(h, tx, &ItemResource::of(it), it.count()).map_err(|_| ())? != it.count() {
                return Err(());
            }
        }
        for (at, put) in [(w, &new), (s, &full)] {
            let place = ItemPlace::MenuSlot { menu, slot: at };
            if place.exchange(h, tx, &ItemResource::of(put), 1).map_err(|_| ())? != 1 {
                return Err(());
            }
        }
        Ok(())
    });
    if r.is_err() {
        crate::debug::note(format!("gear: could not swap slot {s} with place {w}"));
        return Some(Flow::Cancel);
    }
    srv(|x| x.dirty.insert(event.uuid));
    Some(Flow::Cancel)
}

/// A click that would take a worn piece away: its contents are packed into it first.
pub fn clicked(host: &mut dyn ServerHost, event: &mut MenuClickedEvent<'_>) -> Flow {
    if let Some(f) = swap_in(host, event) {
        return f;
    }
    let slot = event.slot;
    if !(0..WORN as i32).contains(&slot) || !matches!(event.mode, 0 | 1 | 2 | 4) {
        return Flow::Continue;
    }
    let Some(player) = host.player(event.uuid) else { return Flow::Continue };
    let Some(menu) = player.container_menu(&*host) else { return Flow::Continue };
    let i = slot as usize;
    let Some(stack) = menu.slot(&*host, i).flatten() else { return Flow::Continue };
    if gear_of(&stack).is_none() {
        return Flow::Continue;
    }
    let (att_slots, room_slots) = gear::contents_of(Wear::ALL[i]);
    let read = |s: &usize| menu.slot(&*host, *s).flatten();
    let p = Packed { atts: att_slots.iter().map(read).collect(), room: room_slots.iter().map(read).collect() };
    if p.is_empty() {
        return Flow::Continue;
    }
    let full = with_packed(&*host, &stack, &p);
    let r = host.transaction(|h, tx| {
        // The room first: an attachment with something in its room doesn't come off.
        for (s, it) in room_slots.iter().zip(p.room.iter()).chain(att_slots.iter().zip(p.atts.iter())) {
            let Some(it) = it else { continue };
            let place = ItemPlace::MenuSlot { menu, slot: *s };
            if place.extract(h, tx, &ItemResource::of(it), it.count()).map_err(|_| ())? != it.count() {
                return Err(());
            }
        }
        let place = ItemPlace::MenuSlot { menu, slot: i };
        if place.exchange(h, tx, &ItemResource::of(&full), 1).map_err(|_| ())? != 1 {
            return Err(());
        }
        Ok(())
    });
    if r.is_err() {
        crate::debug::note(format!("gear: could not pack slot {i}; the click is refused"));
        return Flow::Cancel;
    }
    srv(|s| s.dirty.insert(event.uuid));
    Flow::Continue
}

pub fn slot_changed(event: &mut MenuSlotChangedEvent<'_>) {
    if let Some(p) = event.context.player {
        srv(|s| s.dirty.insert(p));
    }
}

/// The window closes: everything packed into its piece and kept on the player; what is anywhere else goes back.
pub fn removed(host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
    let uuid = event.uuid;
    let was_open = srv(|s| {
        s.dirty.remove(&uuid);
        s.opening.remove(&uuid);
        s.open.remove(&uuid)
    });
    if !was_open {
        // Never filled: the gear is still kept on the player; anything in the window goes back.
        if let Some(player) = event.player {
            for s in event.owned_slots.iter().flatten() {
                let _ = player.give_stack(host, s.clone());
            }
        }
        return;
    }
    let slots = event.owned_slots.to_vec();
    let get = |i: usize| slots.get(i).cloned().flatten();
    let mut w: [Option<ItemStack>; WORN] = Default::default();
    let mut used = vec![false; slots.len()];
    for i in 0..WORN {
        let Some(stack) = get(i) else { continue };
        used[i] = true;
        if gear_of(&stack).is_none() {
            continue;
        }
        let (att_slots, room_slots) = gear::contents_of(Wear::ALL[i]);
        let already = packed(&*host, &stack);
        let p = Packed {
            atts: att_slots.iter().map(|s| get(*s)).collect(),
            room: room_slots.iter().map(|s| get(*s)).collect(),
        };
        for s in att_slots.iter().chain(room_slots.iter()) {
            if *s < used.len() {
                used[*s] = true;
            }
        }
        // (A piece still holding packed contents, never unpacked, keeps them.)
        let p = if p.is_empty() && !already.is_empty() { already } else { p };
        w[i] = Some(with_packed(&*host, &stack, &p));
    }
    let stray: Vec<ItemStack> = (0..slots.len()).filter(|i| !used[*i]).filter_map(get).collect();
    match event.player {
        Some(player) => {
            set_worn(host, player, &w);
            for s in stray {
                let _ = player.give_stack(host, s);
            }
        }
        None => {
            // The player is gone (left the game): what they wore can't be kept on them; it is lost with the session
            // only if the game never asks again, so note it.
            crate::debug::note(format!("gear: window of {uuid:x} closed without a player; gear not kept"));
        }
    }
    crate::debug::note(format!("gear: window closed for {uuid:x}"));
}

/// Each server tick: windows that changed are settled.
pub fn tick(host: &mut dyn ServerHost) {
    let dirty: Vec<u128> = srv(|s| s.dirty.drain().collect());
    for uuid in dirty {
        if let Some(player) = host.player(uuid) {
            settle(host, player);
        }
    }
    // Looks to send again, a few ticks after the event (the client has the player by then).
    let due: Vec<u128> = srv(|s| {
        let mut due = Vec::new();
        s.resend.retain(|u, t| {
            *t = t.saturating_sub(1);
            if *t == 0 {
                due.push(*u);
            }
            *t > 0
        });
        due
    });
    for uuid in due {
        if let Some(player) = host.player(uuid) {
            srv(|s| s.looks.remove(&uuid));
            refresh_look(host, player);
        }
    }
}

/// A player joined, respawned or changed dimension: send their look again shortly.
pub fn resend_look(uuid: u128) {
    srv(|s| s.resend.insert(uuid, 10));
}

/// A player left: forget what was sent.
pub fn left(uuid: u128) {
    srv(|s| {
        s.looks.remove(&uuid);
        s.resend.remove(&uuid);
    });
}

// ------------------------------------------------------------------------------------------------ wearing

/// Right-click with a piece of gear in the main hand: put it on (what was worn there comes into the hand, with its
/// contents).
pub fn use_gear(host: &mut dyn ServerHost, player: PlayerRef) -> bool {
    if window_open(player.uuid()) {
        return false;
    }
    let Some((slot, held)) = crate::server::held(&*host, player) else { return false };
    let Some(g) = gear_of(&held) else { return false };
    let place = GEAR[g].wear as usize;
    let mut w = worn(host, player);
    let old = w[place].take();
    let mut new = held.clone();
    let rest = held.count().saturating_sub(1);
    if rest > 0 {
        let _ = new.set_count(1);
    }
    w[place] = Some(new);
    let in_hand = if rest > 0 {
        let mut s = held.clone();
        let _ = s.set_count(rest);
        Some(s)
    } else {
        old.clone()
    };
    let _ = player.set_inventory_slot(host, slot, in_hand);
    if rest > 0 {
        if let Some(o) = old {
            let _ = player.give_stack(host, o);
        }
    }
    set_worn(host, player, &w);
    crate::debug::note(format!("gear: {} put on", GEAR[g].item));
    true
}

// ------------------------------------------------------------------------------------------------ bullets, reloads, death

/// A bullet of `damage` hit `player` (`head`: in the head): what gets through their helmet or vest, which wears.
pub fn armour(host: &mut dyn ServerHost, player: PlayerRef, head: bool, damage: f32) -> f32 {
    if window_open(player.uuid()) {
        return damage;
    }
    let mut w = worn(host, player);
    let place = if head { Wear::Head } else { Wear::Vest } as usize;
    let Some(stack) = w[place].clone() else { return damage };
    let Some(g) = gear_of(&stack) else { return damage };
    let dur = durability(&stack);
    let (through, left) = gear::stop(&GEAR[g], dur, damage);
    if left != dur {
        w[place] = Some(with_durability(&stack, left));
        set_worn(host, player, &w);
        crate::debug::note(format!("gear: {} stopped {:.1} of {damage:.1} ({left} left)", GEAR[g].item, damage - through));
    }
    through
}

/// Where in the gear a magazine was found: worn place, room index (the holster's slot first).
#[derive(Clone, Copy, Debug)]
pub struct GearPos {
    pub wear: usize,
    pub index: usize,
}

/// Every stack in the worn gear's room (vest, belt, back), for a reload looking for magazines.
pub fn carried(host: &mut dyn ServerHost, player: PlayerRef) -> Vec<(GearPos, ItemStack)> {
    if window_open(player.uuid()) {
        return Vec::new();
    }
    let w = worn(host, player);
    let host: &dyn Host = &*host;
    let mut out = Vec::new();
    for (i, s) in w.iter().enumerate() {
        let Some(s) = s else { continue };
        for (j, it) in packed(host, s).room.into_iter().enumerate() {
            if let Some(it) = it {
                out.push((GearPos { wear: i, index: j }, it));
            }
        }
    }
    out
}

/// Puts `stack` (or nothing) at `pos` in the worn gear.
pub fn put(host: &mut dyn ServerHost, player: PlayerRef, pos: GearPos, stack: Option<ItemStack>) -> bool {
    let mut w = worn(host, player);
    let Some(g) = w[pos.wear].clone() else { return false };
    let mut p = packed(&*host, &g);
    if p.room.len() <= pos.index {
        p.room.resize(pos.index + 1, None);
    }
    p.room[pos.index] = stack;
    w[pos.wear] = Some(with_packed(&*host, &g, &p));
    set_worn(host, player, &w);
    true
}

fn keep_inventory(host: &dyn Host, player: PlayerRef) -> bool {
    let Some(level) = player.level(host) else { return false };
    ["keepInventory", "keep_inventory", "minecraft:keep_inventory"]
        .iter()
        .any(|r| matches!(level.game_rule(host, r), Ok(Some(GameRuleValue::Bool(true)))))
}

/// A player died: what they wore drops with its contents (unless the world keeps inventories).
pub fn drops(host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) {
    let Some(uuid) = event.player else { return };
    let Some(player) = host.player(uuid) else { return };
    // An open gear window closes first: its gear goes back onto the player, and from there it drops.
    if window_open(uuid) {
        if let Some(menu) = player.container_menu(&*host) {
            let _ = menu.close_container(host);
        }
    }
    if keep_inventory(&*host, player) {
        return;
    }
    let pos = player.entity().position(&*host).unwrap_or([0.0; 3]);
    let w = worn(host, player);
    for s in w.into_iter().flatten() {
        event.drops.push(ItemDrop::new(s, [pos[0], pos[1] + 0.5, pos[2]], [0.0, 0.2, 0.0], 40));
    }
    set_worn(host, player, &Default::default());
}

/// The tooltip lines of a piece of gear: its protection and durability, its attachments, what it holds.
pub fn tooltip(host: &dyn Host, stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
    let Some(g) = gear_of(stack) else { return };
    let gear = &GEAR[g];
    let grey = 0xFFB8_C0B0;
    let num = |v: usize| Text::literal(v.to_string());
    let place = ["head", "vest", "belt", "back", "top", "legs", "hands", "feet"][gear.wear as usize];
    lines.push((Text::translate("tooltip.gunworks.worn", vec![Text::translate(format!("gear.gunworks.place.{place}"), Vec::new())]), grey));
    if gear.durability > 0 {
        let dur = durability(stack);
        let pct = dur * 100 / gear.durability.max(1);
        let col = if pct > 50 { 0xFF9C_D88C } else if pct > 0 { 0xFFE8_C060 } else { 0xFFE0_6050 };
        let prot = (gear.protection * 100.0).round() as usize;
        lines.push((Text::translate("tooltip.gunworks.protection", vec![num(prot), num(pct as usize)]), col));
    }
    if gear.storage > 0 {
        lines.push((Text::translate("tooltip.gunworks.room", vec![num(gear.storage)]), grey));
    }
    let p = packed(host, stack);
    for a in p.atts.iter().flatten().filter_map(attachment_of) {
        let id = ATTACHMENTS[a].item.trim_start_matches("gunworks:");
        lines.push((Text::translate("tooltip.gunworks.with", vec![Text::translate(format!("item.gunworks.{id}"), Vec::new())]), grey));
    }
    let n = p.room.iter().flatten().count();
    if n > 0 {
        lines.push((Text::translate("tooltip.gunworks.inside", vec![num(n)]), grey));
    }
    lines.push((Text::translate("tooltip.gunworks.put_on", Vec::new()), 0xFF80_8880));
}

/// An attachment's tooltip: where it goes and the room it adds.
pub fn att_tooltip(stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
    let Some(a) = attachment_of(stack) else { return };
    let att = &ATTACHMENTS[a];
    let fits = match att.kind {
        Att::Nvg => "tooltip.gunworks.fits_helmet",
        Att::VestPouches | Att::VestHolster => "tooltip.gunworks.fits_carrier",
        Att::BeltHolster | Att::BeltPouch => "tooltip.gunworks.fits_belt",
    };
    lines.push((Text::translate(fits, Vec::new()), 0xFFB0_B0B0));
    if att.storage > 0 {
        lines.push((Text::translate("tooltip.gunworks.adds_room", vec![Text::literal(att.storage.to_string())]), 0xFF9C_D88C));
    }
    if matches!(att.kind, Att::VestHolster | Att::BeltHolster) {
        lines.push((Text::translate("tooltip.gunworks.holds_pistol", Vec::new()), 0xFF9C_D88C));
    }
}

/// The client asked for its gear window.
pub fn on_open(host: &mut dyn ServerHost, player: PlayerRef) {
    open(host, player);
}
