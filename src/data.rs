//! What a gun and a magazine keep on their stacks (`minecraft:custom_data`): the gun its magazine (which one, and its
//! rounds, or none) and its chamber and what is fitted to it, a magazine its rounds. A stack without them is empty: no
//! magazine, nothing chambered. A gun from before there were several magazines has the standard one in it.
use mod_api::{Compound, ItemStack, JavaString, Tag};

/// A gun's state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GunState {
    /// Rounds in the magazine in the gun, `None` with no magazine in it.
    pub mag: Option<i32>,
    /// Which magazine is in it (its place in `guns::MAGAZINES`; 0, the standard one, when none is).
    pub kind: usize,
    /// A round in the chamber.
    pub chamber: bool,
    /// The slide held back (fired dry on an emptied magazine).
    pub locked: bool,
    /// A coupled magazine's other half: its rounds (`mag` is the half that feeds), and whether the pair has been
    /// flipped over to it (so it is drawn shifted across). 0 and false for any other magazine.
    pub other: i32,
    pub flipped: bool,
}

impl GunState {
    /// After a shot: the chamber fed from the magazine, or empty and the slide held back on an empty magazine.
    pub fn fired(&self) -> GunState {
        let mut s = *self;
        match s.mag {
            Some(n) if n > 0 => {
                s.mag = Some(n - 1);
                s.chamber = true;
            }
            Some(_) => {
                s.chamber = false;
                s.locked = true;
            }
            None => s.chamber = false,
        }
        s
    }

    /// After a new magazine (`kind`) of `rounds` went in: chambered from it if the chamber was empty, the slide home.
    pub fn loaded(&self, kind: usize, rounds: i32) -> GunState {
        let mut s = *self;
        s.kind = kind;
        if s.chamber || rounds == 0 {
            s.mag = Some(rounds);
        } else {
            s.mag = Some(rounds - 1);
            s.chamber = true;
        }
        s.locked = false;
        s
    }

    /// After magazine `kind` went in holding `total` rounds, `front` of them in the half that feeds (all of them,
    /// for a magazine that isn't coupled).
    pub fn inserted(&self, kind: usize, total: i32, front: i32) -> GunState {
        let coupled = crate::guns::MAGAZINES[kind].coupled;
        // A coupled one goes in with its fuller half in the well.
        let front = if coupled { front.max(total - front) } else { total };
        let mut s = self.loaded(kind, front);
        s.other = if coupled { (total - front).max(0) } else { 0 };
        s.flipped = false;
        s
    }

    /// The magazine in the gun as it comes out: its rounds in all, and in the half that fed. `None` with none in.
    pub fn removed(&self) -> Option<(i32, i32)> {
        let n = self.mag?;
        Some((n + if crate::guns::MAGAZINES[self.kind].coupled { self.other } else { 0 }, n))
    }

    /// A coupled magazine flipped over: the other half feeds (and chambers a round if the chamber was empty), the
    /// half that fed goes to the side.
    pub fn flipped_over(&self) -> GunState {
        let was = self.mag.unwrap_or(0);
        let mut s = self.loaded(self.kind, self.other);
        s.other = was;
        s.flipped = !self.flipped;
        s
    }

    /// The coupled magazine in the gun could be flipped to a fuller half.
    pub fn can_flip(&self) -> bool {
        self.mag.is_some() && crate::guns::MAGAZINES[self.kind].coupled && self.other > self.mag.unwrap_or(0)
    }
}

/// The rounds in a gun loaded straight in (a revolver, a break action, a fixed or tube magazine), the chambered one
/// with them.
pub fn internal_rounds(gun: &crate::guns::Gun, s: GunState) -> i32 {
    s.mag.unwrap_or(0).max(0) + (gun.action.chambers() && s.chamber) as i32
}

/// What such a gun holds full: a fixed magazine's rounds and one in the chamber.
pub fn internal_capacity(gun: &crate::guns::Gun) -> i32 {
    gun.cylinder + gun.action.chambers() as i32
}

/// That gun holding `rounds`: loading, the first goes into an empty chamber (the bolt closes on it); unloading, the
/// magazine gives its rounds first and the chamber its last. A revolver or a break action has no chamber apart.
pub fn with_internal_rounds(gun: &crate::guns::Gun, s: GunState, rounds: i32) -> GunState {
    let n = rounds.max(0);
    if !gun.action.chambers() {
        return GunState { mag: Some(n), chamber: false, locked: false, ..s };
    }
    // A spent case left in the chamber goes out with the first round loaded.
    GunState { mag: Some((n - 1).max(0)), chamber: n > 0, locked: false, ..s }
}

/// What one magazine of `kind` feeds the gun before it is changed or flipped: a coupled one, half its rounds.
pub fn feed_capacity(kind: usize) -> i32 {
    let m = crate::guns::MAGAZINES[kind];
    if m.coupled { m.capacity / 2 } else { m.capacity }
}

/// The rounds in the half of a coupled magazine that feeds (all of them for any other): `front` as kept on the
/// stack, or the first half filled first, always within what each half can hold.
pub fn mag_front(stack: &ItemStack, kind: usize) -> i32 {
    let m = crate::guns::MAGAZINES[kind];
    let total = mag_total(stack, m.capacity);
    if !m.coupled {
        return total;
    }
    let half = m.capacity / 2;
    let kept = custom_data(stack).and_then(|c| int(&c, "front")).unwrap_or(half);
    kept.clamp((total - half).max(0), total.min(half))
}

/// What a magazine would feed once in the gun: a coupled one its fuller half (it goes in that way round).
pub fn mag_feeds(stack: &ItemStack, kind: usize) -> i32 {
    let m = crate::guns::MAGAZINES[kind];
    let total = mag_total(stack, m.capacity);
    if !m.coupled {
        return total;
    }
    let front = mag_front(stack, kind);
    front.max(total - front)
}

/// What a magazine's item model shows: its top round (`loaded`), none (`empty`); a coupled one the top round on each
/// half that still has rounds (`front`, `back`, both `loaded`), so half full never looks empty.
pub fn mag_look(coupled: bool, total: i32, front: i32) -> &'static str {
    if !coupled {
        return if total > 0 { "loaded" } else { "empty" };
    }
    match (front > 0, total - front > 0) {
        (true, true) => "loaded",
        (true, false) => "front",
        (false, true) => "back",
        (false, false) => "empty",
    }
}

/// A coupled magazine's stack with `front` of its rounds in the half that feeds.
pub fn with_mag_front(stack: &ItemStack, front: i32) -> ItemStack {
    let mut c = custom_data(stack).unwrap_or_default();
    c.insert(key("front"), Tag::Int(front.max(0)));
    with_custom_data(stack, c)
}

/// The state after a pull of `gun`'s trigger, or `None` when nothing fires: a pistol fires the round in its chamber
/// (the next comes up from the magazine); a revolver the next of the rounds in its cylinder (kept as `mag`).
pub fn shot(gun: &crate::guns::Gun, s: GunState) -> Option<GunState> {
    use crate::guns::Action;
    match gun.action {
        Action::Autoloader => s.chamber.then(|| s.fired()),
        // Worked by hand: the chamber holds the spent case until the bolt (the pump) is worked.
        Action::Bolt | Action::Pump => s.chamber.then_some(GunState { chamber: false, ..s }),
        Action::Revolver | Action::Break => match s.mag {
            Some(n) if n > 0 => Some(GunState { mag: Some(n - 1), ..s }),
            _ => None,
        },
    }
}

/// The rounds in a revolver's cylinder.
pub fn cylinder_rounds(s: GunState) -> i32 {
    s.mag.unwrap_or(0).max(0)
}

pub(crate) fn key(s: &str) -> JavaString {
    JavaString::from(s)
}

pub(crate) fn custom_data(stack: &ItemStack) -> Option<Compound> {
    match stack.components()?.as_nbt().get(&key("minecraft:custom_data")) {
        Some(Tag::Compound(c)) => Some(c.clone()),
        _ => None,
    }
}

pub(crate) fn with_custom_data(stack: &ItemStack, data: Compound) -> ItemStack {
    let mut out = stack.clone();
    let mut patch: Compound = out.components().map(Compound::from).unwrap_or_default();
    patch.insert(key("minecraft:custom_data"), Tag::Compound(data));
    let _ = out.set_components(patch);
    out
}

pub(crate) fn int(c: &Compound, name: &str) -> Option<i32> {
    match c.get(&key(name)) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Byte(v)) => Some(*v as i32),
        _ => None,
    }
}

pub fn gun_state(stack: &ItemStack) -> GunState {
    let Some(c) = custom_data(stack) else {
        return GunState::default();
    };
    let mag = int(&c, "mag").unwrap_or(-1);
    let kind = int(&c, "mag_kind").unwrap_or(0);
    GunState {
        mag: (mag >= 0).then_some(mag),
        kind: usize::try_from(kind).ok().filter(|k| *k < crate::guns::MAGAZINES.len()).unwrap_or(0),
        chamber: int(&c, "chamber").unwrap_or(0) > 0,
        locked: int(&c, "locked").unwrap_or(0) > 0,
        other: int(&c, "mag_other").unwrap_or(0).max(0),
        flipped: int(&c, "mag_flip").unwrap_or(0) > 0,
    }
}

pub fn with_gun_state(stack: &ItemStack, s: GunState) -> ItemStack {
    let mut c = custom_data(stack).unwrap_or_default();
    c.insert(key("mag"), Tag::Int(s.mag.unwrap_or(-1)));
    c.insert(key("mag_kind"), Tag::Int(if s.mag.is_some() { s.kind as i32 } else { 0 }));
    c.insert(key("chamber"), Tag::Int(s.chamber as i32));
    c.insert(key("locked"), Tag::Int(s.locked as i32));
    let coupled = s.mag.is_some() && crate::guns::MAGAZINES[s.kind].coupled;
    if coupled {
        c.insert(key("mag_other"), Tag::Int(s.other));
        c.insert(key("mag_flip"), Tag::Int(s.flipped as i32));
    } else {
        c.remove(&key("mag_other"));
        c.remove(&key("mag_flip"));
    }
    with_custom_data(stack, c)
}

/// What is fitted to a gun: an optic (one more than its place in `guns::OPTICS`; 0 is none, and 1 the red dot every
/// gun had before there were others), a suppressor on the muzzle, a laser on the rail.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kit {
    pub optic: u8,
    pub muzzle: bool,
    pub laser: bool,
}

pub fn kit(stack: &ItemStack) -> Kit {
    let Some(c) = custom_data(stack) else {
        return Kit::default();
    };
    Kit {
        optic: int(&c, "optic").unwrap_or(0).clamp(0, crate::guns::OPTICS.len() as i32) as u8,
        muzzle: int(&c, "muzzle").unwrap_or(0) > 0,
        laser: int(&c, "rail").unwrap_or(0) > 0,
    }
}

/// A copy of the stack marked to be drawn as its full 3D model in the GUI (`gunworks:view` = "big"): the weapon
/// panel's large picture. Slots draw the flat icons `riflegen/guiicons.py` makes, as 3D guns there are slow.
pub fn drawn_big(stack: &ItemStack) -> ItemStack {
    let mut c = custom_data(stack).unwrap_or_default();
    c.insert(key("big"), Tag::Int(1));
    with_custom_data(stack, c)
}

/// Whether the stack is marked by `drawn_big`.
pub fn is_drawn_big(stack: &ItemStack) -> bool {
    custom_data(stack).is_some_and(|c| int(&c, "big") == Some(1))
}

pub fn with_kit(stack: &ItemStack, k: Kit) -> ItemStack {
    let mut c = custom_data(stack).unwrap_or_default();
    c.insert(key("optic"), Tag::Int(k.optic as i32));
    c.insert(key("muzzle"), Tag::Int(k.muzzle as i32));
    c.insert(key("rail"), Tag::Int(k.laser as i32));
    with_custom_data(stack, c)
}

impl Kit {
    /// The optic fitted, if any.
    pub fn optic(&self) -> Option<&'static crate::guns::Optic> {
        self.optic_index().map(|i| &crate::guns::OPTICS[i])
    }

    /// Its place in `guns::OPTICS`.
    pub fn optic_index(&self) -> Option<usize> {
        // A retired optic (the BUIS, the carry handle: mounted on nothing) a gun saved with counts as none.
        (self.optic > 0)
            .then(|| self.optic as usize - 1)
            .filter(|i| *i < crate::guns::OPTICS.len() && crate::guns::OPTICS[*i].mount != crate::guns::Mount::None)
    }

    pub fn has_optic(&self) -> bool {
        self.optic_index().is_some()
    }
}

/// Where a gun's fire selector is (a gun without one is always on semi).
pub fn fire_mode(stack: &ItemStack, gun: &crate::guns::Gun) -> crate::guns::FireMode {
    let c = custom_data(stack);
    crate::guns::fire_mode(gun, c.as_ref().and_then(|c| int(c, "mode")), c.as_ref().and_then(|c| int(c, "auto")))
}

pub fn with_fire_mode(stack: &ItemStack, mode: crate::guns::FireMode) -> ItemStack {
    let mut c = custom_data(stack).unwrap_or_default();
    c.insert(key("mode"), Tag::Int(mode as i32));
    // What came before bursts read only this.
    c.insert(key("auto"), Tag::Int((mode == crate::guns::FireMode::Auto) as i32));
    with_custom_data(stack, c)
}

/// The zero set on a gun (metres), if one was.
pub fn stored_zero(stack: &ItemStack) -> Option<i32> {
    custom_data(stack).and_then(|c| int(&c, "zero"))
}

/// The zero the gun shoots at, with what is fitted to it now.
pub fn zero(stack: &ItemStack, gun: &crate::guns::Gun) -> f64 {
    crate::guns::zero_for(gun, kit(stack).optic(), stored_zero(stack))
}

pub fn with_zero(stack: &ItemStack, metres: i32) -> ItemStack {
    let mut c = custom_data(stack).unwrap_or_default();
    c.insert(key("zero"), Tag::Int(metres));
    with_custom_data(stack, c)
}

pub fn mag_rounds(stack: &ItemStack) -> i32 {
    custom_data(stack).and_then(|c| int(&c, "rounds")).unwrap_or(0).max(0)
}

pub fn with_mag_rounds(stack: &ItemStack, rounds: i32) -> ItemStack {
    let mut c = custom_data(stack).unwrap_or_default();
    c.insert(key("rounds"), Tag::Int(rounds.max(0)));
    with_custom_data(stack, c)
}

/// Rounds dropped on a magazine in the inventory, still to be pressed in one by one.
pub fn mag_pending(stack: &ItemStack) -> i32 {
    custom_data(stack).and_then(|c| int(&c, "pending")).unwrap_or(0).max(0)
}

pub fn with_mag_pending(stack: &ItemStack, pending: i32) -> ItemStack {
    let mut c = custom_data(stack).unwrap_or_default();
    c.insert(key("pending"), Tag::Int(pending.max(0)));
    with_custom_data(stack, c)
}

/// What a magazine holds once its rounds still to go in are in (as a gun takes it: they go in with it).
pub fn mag_total(stack: &ItemStack, capacity: i32) -> i32 {
    (mag_rounds(stack) + mag_pending(stack)).min(capacity)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_revolver_fires_until_its_cylinder_is_empty() {
        let g = &crate::guns::PYTHON;
        let mut s = GunState { mag: Some(2), ..Default::default() };
        s = shot(g, s).unwrap();
        s = shot(g, s).unwrap();
        assert_eq!(cylinder_rounds(s), 0);
        assert!(shot(g, s).is_none());
        let pistol = GunState { mag: Some(5), chamber: false, ..Default::default() };
        assert!(shot(&crate::guns::GLOCK19, pistol).is_none());
    }

    #[test]
    fn a_coupled_magazine_feeds_one_half_and_flips_to_the_other() {
        let coupled = crate::guns::MAGAZINES.iter().position(|m| m.coupled).unwrap();
        let empty = GunState { mag: None, chamber: false, ..Default::default() };
        let s = empty.inserted(coupled, 60, 30);
        assert_eq!((s.mag, s.chamber, s.other), (Some(29), true, 30));
        let mut s = s;
        for _ in 0..30 {
            s = s.fired();
        }
        assert!(s.locked && !s.chamber && s.mag == Some(0) && s.can_flip());
        let f = s.flipped_over();
        assert_eq!((f.mag, f.chamber, f.other, f.flipped, f.locked), (Some(29), true, 0, true, false));
        assert!(!f.can_flip());
        assert_eq!(f.removed(), Some((29, 29)));
        assert_eq!(feed_capacity(coupled), 30);
        // A used one, its fed half empty and the other full, goes back in the full way round.
        let back_in = empty.inserted(coupled, 30, 0);
        assert_eq!((back_in.mag, back_in.chamber, back_in.other), (Some(29), true, 0));
    }

    #[test]
    fn a_coupled_magazine_half_used_shows_its_full_half() {
        // Fired through its first half and taken out: 0 in front, 30 behind.
        let coupled = crate::guns::MAGAZINES.iter().position(|m| m.coupled).unwrap();
        let mut s = GunState { mag: None, chamber: false, ..Default::default() }.inserted(coupled, 60, 30);
        while let Some(after) = shot(&crate::guns::M4A1, s) {
            s = after;
        }
        assert!(s.locked && s.can_flip(), "{s:?}");
        let (total, front) = s.removed().unwrap();
        assert_eq!((total, front), (30, 0));
        assert_eq!(mag_look(true, total, front), "back");
        assert_eq!(mag_look(true, 60, 30), "loaded");
        assert_eq!(mag_look(true, 12, 12), "front");
        assert_eq!(mag_look(true, 0, 0), "empty");
        assert_eq!(mag_look(false, 5, 5), "loaded");
        // Flipped over, the full half feeds and the empty one hangs beside.
        let f = s.flipped_over();
        assert_eq!((f.mag, f.chamber, f.other), (Some(29), true, 0));
    }

    #[test]
    fn a_bolt_action_fires_once_then_is_worked() {
        let g = &crate::guns::M4A1;
        let bolt = crate::guns::Gun { action: crate::guns::Action::Bolt, ..crate::guns::M4A1 };
        let s = GunState { mag: Some(4), chamber: true, ..Default::default() };
        let after = shot(&bolt, s).unwrap();
        // The case stays in the chamber, the magazine's rounds stay where they are; a second pull does nothing.
        assert_eq!((after.chamber, after.mag, after.locked), (false, Some(4), false));
        assert!(shot(&bolt, after).is_none());
        // An autoloader feeds the next at once.
        assert_eq!(shot(g, s).unwrap().mag, Some(3));
    }

    #[test]
    fn a_fixed_magazine_fills_the_chamber_first_and_empties_it_last() {
        let g = crate::guns::Gun { action: crate::guns::Action::Bolt, cylinder: 5, magazines: &[], ..crate::guns::M4A1 };
        let empty = GunState { mag: None, chamber: false, ..Default::default() };
        let one = with_internal_rounds(&g, empty, 1);
        assert_eq!((one.chamber, one.mag), (true, Some(0)));
        let full = with_internal_rounds(&g, one, 6);
        assert_eq!((full.chamber, full.mag, internal_rounds(&g, full)), (true, Some(5), 6));
        // Fired: the case stays in; the rounds left are those in the magazine.
        let fired = shot(&g, full).unwrap();
        assert_eq!(internal_rounds(&g, fired), 5);
        // A revolver's rounds are only its chambers.
        let rev = crate::guns::PYTHON;
        let r = with_internal_rounds(&rev, empty, 6);
        assert_eq!((r.chamber, internal_rounds(&rev, r)), (false, 6));
    }

    #[test]
    fn a_double_barrel_fires_each_barrel_once() {
        let g = crate::guns::Gun { action: crate::guns::Action::Break, cylinder: 2, ..crate::guns::M4A1 };
        let mut s = GunState { mag: Some(2), ..Default::default() };
        s = shot(&g, s).unwrap();
        s = shot(&g, s).unwrap();
        assert_eq!(cylinder_rounds(s), 0);
        assert!(shot(&g, s).is_none());
    }

    #[test]
    fn the_last_round_locks_the_slide() {
        let s = GunState { mag: Some(0), chamber: true, ..Default::default() };
        let after = s.fired();
        assert!(!after.chamber && after.locked && after.mag == Some(0));
    }

    #[test]
    fn a_shot_feeds_the_chamber() {
        let s = GunState { mag: Some(3), chamber: true, kind: 2, locked: false, ..Default::default() };
        assert_eq!(s.fired(), GunState { mag: Some(2), chamber: true, kind: 2, locked: false, ..Default::default() });
    }

    #[test]
    fn a_new_magazine_chambers_a_round_only_into_an_empty_chamber() {
        let empty = GunState { mag: Some(0), chamber: false, kind: 0, locked: true, ..Default::default() };
        assert_eq!(empty.loaded(2, 50), GunState { mag: Some(49), chamber: true, kind: 2, locked: false, ..Default::default() });
        let ready = GunState { mag: Some(4), chamber: true, kind: 2, locked: false, ..Default::default() };
        assert_eq!(ready.loaded(1, 19), GunState { mag: Some(19), chamber: true, kind: 1, locked: false, ..Default::default() });
    }
}
