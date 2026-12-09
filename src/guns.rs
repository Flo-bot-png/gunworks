//! The guns, their magazines and rounds: one entry each, so a new gun is a new entry (and its model), and so is a
//! new magazine.

/// A kind of round as it is drawn: a loose one and its spent case (their models), how long each is and how thick
/// (model texels), so either is drawn about its middle.
pub struct Cartridge {
    pub round: &'static str,
    pub casing: &'static str,
    pub length: f32,
    pub case_length: f32,
    pub width: f32,
    /// How much smaller its models are kept (a part's shrink, about texel 8): the .50 BMG would reach past a model's
    /// bounds.
    pub shrink: f32,
}

/// The pistols' rounds, drawn as a 9mm's (the .45s and the .50 too).
pub const PISTOL_ROUND: Cartridge =
    Cartridge { round: "round_9mm", casing: "casing_9mm", length: 7.25, case_length: 5.0, width: 2.5, shrink: 1.0 };
/// 5.56x45mm NATO: 57 mm long, its case 45 (drawn for the other intermediate and full-power rifle rounds too).
pub const RIFLE_ROUND: Cartridge =
    Cartridge { round: "round_556", casing: "casing_556", length: 14.35, case_length: 11.175, width: 2.4, shrink: 1.0 };
/// 7.62x54mmR: 77 mm, its rimmed case 54.
pub const ROUND_54R: Cartridge =
    Cartridge { round: "round_54r", casing: "casing_54r", length: 19.425, case_length: 13.336, width: 3.0, shrink: 1.0 };
/// .338 Lapua Magnum: 93.5 mm, its case 69.
pub const ROUND_338: Cartridge =
    Cartridge { round: "round_338", casing: "casing_338", length: 23.539, case_length: 17.185, width: 3.6, shrink: 1.0 };
/// .50 BMG: 138 mm, its case 99.
pub const ROUND_50BMG: Cartridge =
    Cartridge { round: "round_50bmg", casing: "casing_50bmg", length: 34.742, case_length: 24.585, width: 5.0, shrink: 2.0 };
/// A 12-gauge shell: 62 mm crimped, 70 mm fired open.
pub const SHELL_12GA: Cartridge =
    Cartridge { round: "round_12ga", casing: "casing_12ga", length: 15.397, case_length: 17.383, width: 5.0, shrink: 1.0 };

/// A magazine: its item, its rounds and how many it holds, its name and look.
pub struct Magazine {
    pub item: &'static str,
    pub ammo: &'static str,
    pub capacity: i32,
    pub name: &'static str,
    /// Its first-person model (`models/gun/`), and what a gun's item model shows with it in (`gunworks:state`; a
    /// drum also draws the gun smaller, to fit a slot).
    pub model: &'static str,
    pub look: &'static str,
    /// How much further below the grip its base is than a Glock 19's standard one (model texels, along the grip):
    /// where the left hand takes it.
    pub reach: f32,
    /// Ticks to load one round into it by hand, and to take one out.
    pub load_ticks: u64,
    pub unload_ticks: u64,
    /// How much smaller its model is kept about the block's middle (texel 8), to stay inside the -16..32 a model's
    /// elements may reach (1: as it is, 2: half size); it is drawn that much larger.
    pub shrink: f32,
    /// The round on top of it (its model), drawn while it has rounds; the rounds in it.
    pub top_round: &'static str,
    pub cartridge: &'static Cartridge,
    /// A rifle's, straight into the magazine well (a pistol's goes up the grip).
    pub rifle: bool,
    /// Two magazines clamped side by side: `capacity` is both together, each half holds half of it and feeds on
    /// its own; the gun takes the front half, and holding R flips the pair to the other.
    pub coupled: bool,
    /// Where a hand takes it (the middle of its base) and its middle, in its gun's texels as it sits in the well,
    /// measured from its model; `None`: as the M4A1's (or a pistol's) are, `reach` further down.
    pub shape: Option<([f32; 3], [f32; 3])>,
    /// Its top round's middle, in its gun's texels, where the lips hold it; `None`: as the M4A1's (or a pistol's).
    pub lips: Option<[f32; 3]>,
}

pub const MAG_15: Magazine = Magazine {
    item: "gunworks:glock19_magazine",
    ammo: "gunworks:ammo_9mm",
    capacity: 15,
    name: "item.gunworks.glock19_magazine",
    model: "glock19_mag",
    look: "ready",
    reach: 0.0,
    load_ticks: 10,
    unload_ticks: 6,
    shrink: 1.0,
    top_round: "glock19_mag_round",
    cartridge: &PISTOL_ROUND,
    rifle: false,
    coupled: false,
    shape: None,
    lips: None,
};

/// A Glock 17's body with a +2 extension: 19.
pub const MAG_19: Magazine = Magazine {
    item: "gunworks:glock19_magazine_19",
    capacity: 19,
    name: "item.gunworks.glock19_magazine_19",
    model: "glock19_mag19",
    look: "extended",
    reach: 4.5,
    shrink: 2.0,
    ..MAG_15
};

/// A 50-round drum.
pub const DRUM_50: Magazine = Magazine {
    item: "gunworks:glock19_drum",
    capacity: 50,
    name: "item.gunworks.glock19_drum",
    model: "glock19_drum",
    look: "drum",
    reach: 6.0,
    shrink: 2.0,
    ..MAG_15
};

/// The Glock 17's own: flush with its longer grip, out of a Glock 19's by two rounds' worth.
pub const MAG_17: Magazine = Magazine {
    item: "gunworks:glock17_magazine",
    capacity: 17,
    name: "item.gunworks.glock17_magazine",
    model: "glock17_mag",
    look: "g17",
    reach: 4.0,
    shrink: 2.0,
    ..MAG_15
};

pub const P320_MAG: Magazine = Magazine {
    item: "gunworks:p320_magazine",
    capacity: 17,
    name: "item.gunworks.p320_magazine",
    model: "p320_mag",
    look: "ready",
    reach: 4.0,
    shrink: 2.0,
    ..MAG_15
};

/// A single stack of seven .45s.
pub const M1911_MAG: Magazine = Magazine {
    item: "gunworks:m1911_magazine",
    ammo: "gunworks:ammo_45acp",
    capacity: 7,
    name: "item.gunworks.m1911_magazine",
    model: "m1911_mag",
    look: "ready",
    reach: 0.0,
    load_ticks: 11,
    unload_ticks: 6,
    shrink: 2.0,
    top_round: "glock19_mag_round",
    cartridge: &PISTOL_ROUND,
    rifle: false,
    coupled: false,
    shape: None,
    lips: None,
};

pub const FNX45_MAG: Magazine = Magazine {
    item: "gunworks:fnx45_magazine",
    ammo: "gunworks:ammo_45acp",
    capacity: 15,
    name: "item.gunworks.fnx45_magazine",
    model: "fnx45_mag",
    look: "ready",
    reach: 3.5,
    load_ticks: 11,
    unload_ticks: 6,
    shrink: 2.0,
    top_round: "glock19_mag_round",
    cartridge: &PISTOL_ROUND,
    rifle: false,
    coupled: false,
    shape: None,
    lips: None,
};

/// Seven .50 AE, the big rounds stiff to press in.
pub const DEAGLE_MAG: Magazine = Magazine {
    item: "gunworks:deagle_magazine",
    ammo: "gunworks:ammo_50ae",
    capacity: 7,
    name: "item.gunworks.deagle_magazine",
    model: "deagle_mag",
    look: "ready",
    reach: 1.0,
    load_ticks: 13,
    unload_ticks: 7,
    shrink: 2.0,
    top_round: "glock19_mag_round",
    cartridge: &PISTOL_ROUND,
    rifle: false,
    coupled: false,
    shape: None,
    lips: None,
};

/// The M4A1's: thirty 5.56 in a curved polymer body (a STANAG magazine, as every AR's).
pub const M4_MAG: Magazine = Magazine {
    item: "gunworks:m4a1_magazine",
    ammo: "gunworks:ammo_556",
    capacity: 30,
    name: "item.gunworks.m4a1_magazine",
    model: "m4a1_mag",
    look: "ready",
    reach: 0.0,
    load_ticks: 9,
    unload_ticks: 5,
    shrink: 2.0,
    top_round: "m4a1_mag_round",
    cartridge: &RIFLE_ROUND,
    rifle: true,
    coupled: false,
    shape: None,
    lips: None,
};

/// The others the M4A1 takes, as in DayZ. Polymer PMAGs (DayZ's "Mag-C") of 10, 20 and 40 rounds, black and OD
/// green, beside the 30 (its base where the left hand takes it higher or lower: `reach`, in texels down the well).
pub const PMAG_10: Magazine = Magazine {
    item: "gunworks:pmag_10",
    capacity: 10,
    name: "item.gunworks.pmag_10",
    model: "pmag_10",
    look: "pmag10",
    reach: -20.0,
    shrink: 4.0,
    ..M4_MAG
};
pub const PMAG_20: Magazine =
    Magazine { item: "gunworks:pmag_20", capacity: 20, name: "item.gunworks.pmag_20", model: "pmag_20", look: "pmag20", reach: -12.0, ..PMAG_10 };
pub const PMAG_40: Magazine =
    Magazine { item: "gunworks:pmag_40", capacity: 40, name: "item.gunworks.pmag_40", model: "pmag_40", look: "pmag40", reach: 11.5, ..PMAG_10 };
pub const PMAG_10_GREEN: Magazine = Magazine {
    item: "gunworks:pmag_10_green",
    name: "item.gunworks.pmag_10_green",
    model: "pmag_10_green",
    look: "pmag10g",
    ..PMAG_10
};
pub const PMAG_20_GREEN: Magazine = Magazine {
    item: "gunworks:pmag_20_green",
    name: "item.gunworks.pmag_20_green",
    model: "pmag_20_green",
    look: "pmag20g",
    ..PMAG_20
};
pub const PMAG_30_GREEN: Magazine = Magazine {
    item: "gunworks:pmag_30_green",
    capacity: 30,
    name: "item.gunworks.pmag_30_green",
    model: "pmag_30_green",
    look: "pmag30g",
    reach: 0.0,
    ..PMAG_10
};
pub const PMAG_40_GREEN: Magazine = Magazine {
    item: "gunworks:pmag_40_green",
    name: "item.gunworks.pmag_40_green",
    model: "pmag_40_green",
    look: "pmag40g",
    ..PMAG_40
};
/// The aluminium G.I. STANAG (DayZ's "Standardized"), thirty rounds.
pub const STANAG_30: Magazine = Magazine {
    item: "gunworks:stanag_magazine",
    capacity: 30,
    name: "item.gunworks.stanag_magazine",
    model: "stanag_mag",
    look: "stanag",
    reach: -2.5,
    ..PMAG_10
};
/// Two STANAGs clamped side by side, thirty each: the gun feeds from the front one, and holding R flips the pair
/// over to the other.
pub const STANAG_COUPLED: Magazine = Magazine {
    item: "gunworks:stanag_coupled",
    capacity: 60,
    coupled: true,
    name: "item.gunworks.stanag_coupled",
    model: "stanag_coupled",
    look: "coupled",
    ..STANAG_30
};
/// A 60-round four-column magazine (DayZ's "60rd Standardized"), stiff to load.
pub const QUAD_60: Magazine = Magazine {
    item: "gunworks:quad_magazine",
    capacity: 60,
    name: "item.gunworks.quad_magazine",
    model: "quad_mag",
    look: "quad",
    reach: 7.25,
    load_ticks: 10,
    ..PMAG_10
};

/// Every magazine; a gun names the ones it takes by their place here, and a gun's state the one in it.
pub const MAGAZINES: [&Magazine; 39] = [&MAG_15, &MAG_19, &DRUM_50, &MAG_17, &P320_MAG, &M1911_MAG, &FNX45_MAG, &DEAGLE_MAG, &M4_MAG, &PMAG_10, &PMAG_20, &PMAG_40, &PMAG_10_GREEN, &PMAG_20_GREEN, &PMAG_30_GREEN, &PMAG_40_GREEN, &STANAG_30, &STANAG_COUPLED, &QUAD_60, &AK_MAG_30, &AK_DRUM_75, &AK74_MAG_30, &AK101_MAG_30, &SCARH_MAG_20, &FAL_MAG_20, &AUG_MAG_30, &AUG_MAG_42, &AWM_MAG_5, &CZ527_MAG_5, &G36_MAG_30, &M14_MAG_20, &M82_MAG_10, &MP5_MAG_30, &PM12_MAG_32, &SAIGA_MAG_5, &SVD_MAG_10, &UMP45_MAG_25, &AWM_MAG_10, &AK74_MAG_45];

/// How a gun works: an autoloader, its slide (or a rifle's bolt) chambering each round; a bolt action or a pump,
/// worked by hand after each shot (the player does it at once, as in DayZ); a revolver, its rounds in a cylinder
/// that turns one on with each pull; a break action, a round in each barrel, loaded with the gun broken open.
/// What feeds them is apart from this: a magazine, or (`Gun::cylinder` > 0) rounds loaded straight into the gun.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Autoloader,
    Revolver,
    Bolt,
    Pump,
    Break,
}

impl Action {
    /// A round goes from the magazine into a chamber that is fired from (a revolver's and a break action's rounds
    /// are fired where they sit).
    pub fn chambers(self) -> bool {
        matches!(self, Action::Autoloader | Action::Bolt | Action::Pump)
    }

    /// Worked by hand after each shot: the bolt or the pump, its spent case thrown out then.
    pub fn manual(self) -> bool {
        matches!(self, Action::Bolt | Action::Pump)
    }
}

/// Ticks a revolver's chamber takes to load by hand (a round pushed straight in), and to empty.
pub const CYLINDER_LOAD_TICKS: u64 = 8;
pub const CYLINDER_UNLOAD_TICKS: u64 = 4;

/// Which attachments a gun takes: a red dot (an optics-ready slide or a rail), a suppressor (a threaded barrel), a
/// laser (a rail under the barrel).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fits {
    pub optic: bool,
    pub muzzle: bool,
    pub rail: bool,
}

pub const ALL: Fits = Fits { optic: true, muzzle: true, rail: true };

/// What an optic is mounted on: a pistol's optics-cut slide, any rifle's rail, or the M4A1's own (its BUIS and carry
/// handle, as in DayZ, fit nothing else).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mount {
    None,
    Pistol,
    Rail,
    M4,
    /// A hunting rifle's scope mount: the hunting scope alone (it fits no Picatinny rail).
    Hunting,
}

/// What looking through an optic shows: its own glass (a red dot, iron sights), or a magnified scope's view (the
/// screen black round its glass, its reticle drawn over it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    None,
    Chevron,
    Duplex,
    Night,
}

/// An optic: its item, the item model's case for it, its name; its first-person model (and its glowing reticle,
/// if any), kept `shrink` times smaller; the point held on the eye's line, from the gun's optic point (texels); its
/// magnifications (none: the gun's own aiming zoom; several: a variable scope, the mouse wheel turns it); what
/// aiming through it shows; what it mounts on, and whether it rides the gun's riser.
pub struct Optic {
    pub item: &'static str,
    pub look: &'static str,
    pub name: &'static str,
    pub model: &'static str,
    pub lit: &'static str,
    pub shrink: f32,
    pub eye: [f32; 3],
    pub zoom: &'static [f32],
    pub scope: Scope,
    pub mount: Mount,
    pub riser: bool,
}

mod optics {
    include!("optics_gen.rs");
}
pub use optics::*;

/// Whether gun `gun` takes optic `optic` (a place in `OPTICS`): a pistol's red dot on an optics-cut slide; a rifle's
/// on any rail; the M4A1's own on the M4A1 alone.
pub fn takes_optic(gun: usize, optic: usize) -> bool {
    let (g, o) = (GUNS[gun], &OPTICS[optic]);
    g.fits.optic
        && matches!((o.mount, g.mount), (Mount::Pistol, Mount::Pistol) | (Mount::Rail, Mount::Rail | Mount::M4) | (Mount::M4, Mount::M4) | (Mount::Hunting, Mount::Hunting))
}
pub const NONE: Fits = Fits { optic: false, muzzle: false, rail: false };

/// Where things are on a gun's first-person model (model texels: +x to the muzzle, +y up, +z to the right).
#[derive(Clone, Copy, Debug)]
pub struct Points {
    /// The rear sight's notch: what is held on the eye's line, without a red dot.
    pub sight: [f32; 3],
    /// Where the red dot and the laser sit, as offsets from where they sit on a Glock 19; whether the red dot rides
    /// the slide (or a fixed rail).
    pub optic: [f32; 3],
    pub optic_on_slide: bool,
    pub laser: [f32; 3],
    /// The muzzle, where a suppressor screws on, and how large a suppressor it takes (against a 9mm's); the ejection
    /// port; where the left hand takes the slide.
    pub muzzle: [f32; 3],
    pub muzzle_scale: f32,
    pub port: [f32; 3],
    pub slide_hold: [f32; 3],
    pub trigger_pivot: [f32; 3],
    /// How far the slide runs back, and how far the barrel goes with it (none, for a fixed barrel).
    pub slide_travel: f32,
    pub barrel_travel: f32,
    /// A revolver's cylinder: a point on its axis, its crane's hinge, and the hammer's pivot.
    pub cylinder: [f32; 3],
    pub crane: [f32; 3],
    pub hammer: [f32; 3],
    /// Where the hands are: the right on the grip, the left holding the gun up (under a pistol's trigger guard, on a
    /// rifle's handguard).
    pub grip: [f32; 3],
    pub support: [f32; 3],
    /// Where the left hand takes the magazine by its base, and the way out of the magazine well (a unit vector: up a
    /// pistol's grip it leans back 22.5 degrees).
    pub mag_base: [f32; 3],
    pub mag_down: [f32; 3],
    /// How far ahead of the muzzle the flash is (a rifle's birdcage), and how large.
    pub flash_ahead: f32,
    pub flash_scale: f32,
    /// A rifle's charging handle: where the hand takes it, and how far it is drawn back; its bolt catch (the left
    /// hand lets the bolt go there); the hinge its rear sight folds down on, under a red dot.
    pub charge_hold: [f32; 3],
    pub charge_travel: f32,
    pub bolt_catch: [f32; 3],
    pub rear_hinge: [f32; 3],
    /// The charging handle rides on the bolt carrier (an AK's, a SCAR's): it goes back with every shot.
    pub charge_reciprocates: bool,
}

pub const GLOCK_POINTS: Points = Points {
    sight: [-12.5, 15.5, 0.0],
    optic: [0.0; 3],
    optic_on_slide: true,
    laser: [0.0; 3],
    muzzle: [30.0, 9.0, 0.0],
    muzzle_scale: 1.0,
    port: [16.0, 13.0, 3.25],
    slide_hold: [-11.0, 11.5, -5.0],
    trigger_pivot: [5.75, 3.5, 0.0],
    slide_travel: 5.0,
    barrel_travel: 1.0,
    cylinder: [0.0; 3],
    crane: [0.0; 3],
    hammer: [0.0; 3],
    grip: [-10.0, 0.5, 0.0],
    support: [-9.0, -3.5, -3.5],
    mag_base: [-15.1, -13.0, 0.0],
    mag_down: [-0.382_683_43, -0.923_879_5, 0.0],
    flash_ahead: 0.0,
    flash_scale: 2.0,
    charge_hold: [0.0; 3],
    charge_travel: 0.0,
    bolt_catch: [0.0; 3],
    rear_hinge: [0.0; 3],
    charge_reciprocates: false,
};

/// The M4A1's, its parts laid out at 4 mm a texel as the pistols' are (its models kept at a quarter size).
pub const M4_POINTS: Points = Points {
    sight: [-31.25, 25.5, 0.0],
    optic: [-6.0, 7.25, 0.0],
    optic_on_slide: false,
    laser: [32.0, -1.5, 0.0],
    muzzle: [93.25, 9.0, 0.0],
    muzzle_scale: 1.25,
    port: [-6.5, 9.5, 3.125],
    slide_hold: [0.0; 3],
    trigger_pivot: [-18.25, -0.5, 0.0],
    slide_travel: 14.0,
    barrel_travel: 0.0,
    cylinder: [0.0; 3],
    crane: [0.0; 3],
    hammer: [0.0; 3],
    grip: [-26.5, -6.5, 0.0],
    support: [34.5, 2.5, -2.5],
    mag_base: [2.0, -36.5, 0.0],
    mag_down: [0.0, -1.0, 0.0],
    flash_ahead: 10.0,
    flash_scale: 2.6,
    charge_hold: [-36.5, 13.0, 3.5],
    charge_travel: 13.0,
    bolt_catch: [-13.0, 3.0, -3.5],
    rear_hinge: [-31.25, 17.625, 0.0],
    charge_reciprocates: false,
};

/// A gun: its items, its magazine and how it shoots.
pub struct Gun {
    /// The gun's item (`gunworks:glock19`), the magazines it takes (places in `MAGAZINES`, its own first) and its
    /// rounds'. Guns may share magazines and rounds.
    pub item: &'static str,
    pub magazines: &'static [usize],
    pub ammo: &'static str,
    /// Its name's language key, its rounds' name, and its first-person models' name (`models/gun/<model>_frame`, and
    /// `_slide`, `_barrel`, `_trigger`; a revolver's `_cylinder`, `_hammer`, `_round`).
    pub name: &'static str,
    pub caliber: &'static str,
    pub model: &'static str,
    pub action: Action,
    /// Rounds loaded straight into the gun, one by one: a revolver's chambers, a break action's barrels, a fixed or
    /// tube magazine's rounds (beside the one in the chamber). 0: it takes detachable magazines.
    pub cylinder: i32,
    pub fits: Fits,
    /// What its optic place is made for (with `fits.optic`).
    pub mount: Mount,
    pub points: Points,
    /// The shot's sound (its sound events, plain and suppressed), its pitch, and how far it carries (against a
    /// 9mm's).
    pub shot_sound: &'static str,
    pub shot_sound_suppressed: &'static str,
    pub shot_pitch: f32,
    pub shot_volume: f32,
    /// How much smaller its parts' models are kept (as a magazine's may be: a long gun reaches past a model's
    /// bounds); a rifle (shouldered, held by its handguard, its own moves in the hands).
    pub shrink: f32,
    pub rifle: bool,
    /// The rounds it throws out, as they are drawn.
    pub cartridge: &'static Cartridge,
    /// The least ticks between shots; and with a fire selector, between the shots of automatic fire (a fraction
    /// keeps its rhythm: 1.5 is 800 a minute), 0 for none.
    pub interval: u64,
    pub auto_interval: f32,
    /// The fire selector's settings, in the order `X` steps through them (one: no selector). Burst and automatic
    /// fire at `auto_interval`.
    pub modes: &'static [FireMode],
    /// Damage at the muzzle; it falls with the bullet's energy (its speed squared).
    pub damage: f32,
    /// Headshot multiplier.
    pub headshot: f32,
    /// A shotgun's pellets a shot (1 for a bullet), each with `damage`, spread over a cone `pellet_spread`
    /// degrees across.
    pub pellets: u32,
    pub pellet_spread: f32,
    /// The farthest zero (metres) with a magnified scope (0: the usual 600/1000 m); iron sights stay within 300 m and
    /// this.
    pub zero_max: i32,
    /// What iron sights can be zeroed for (metres): (0, 0) for the usual 50 to 300 m; an AK's tangent leaf reaches
    /// 1000.
    pub iron_zero: (i32, i32),
    /// No Picatinny rail of its own (the AKs): its rail place holds the side-rail adapter, and optics go on only
    /// over that.
    pub adapter: bool,
    /// An eastern muzzle thread: it takes the PBS suppressor, not the western rifle suppressor.
    pub eastern: bool,
    /// The optic a new one comes with (its item, `""` none): fitted the first time it is held, as an AWM is never
    /// sold without its scope. Taken off, it stays off.
    pub default_optic: &'static str,
    /// The bullet: muzzle speed (blocks a tick: 360 m/s), gravity (blocks a tick, each tick: 9.81 m/s²), life
    /// (ticks).
    pub speed: f64,
    pub gravity: f64,
    pub life: u32,
    /// Air drag: the distance (blocks) over which the speed through the air falls to 1/e. 490 m for a 9mm ball
    /// round (360 m/s at the muzzle, about 300 at 100 m).
    pub drag_length: f64,
    /// How far the bore sits below the sights (blocks), and below a red dot; the distance the sights are zeroed for
    /// (blocks): the bullet climbs through the line of sight, meets it again at the zero and falls below it beyond.
    pub sight_height: f64,
    pub optic_height: f64,
    pub zero: f64,
    /// Spread (degrees, at most): from the hip, aimed, added while moving; and the gun and round's own
    /// dispersion, there even from a rest.
    pub hip_spread: f32,
    pub ads_spread: f32,
    pub move_spread: f32,
    pub dispersion: f32,
    /// The view's kick a shot (degrees): up, and sideways at most.
    pub kick_up: f32,
    pub kick_side: f32,
    /// The field of view aimed, as a fraction.
    pub zoom: f32,
    /// Reloads (ticks): with a round still chambered, and empty (the slide dropped after).
    pub reload_tactical: u64,
    pub reload_empty: u64,
    /// Racking the slide (tap R), and loading one round into an empty chamber: how long each takes and when the
    /// gun's state changes (ticks).
    pub rack: u64,
    pub rack_done: u64,
    pub single: u64,
    pub single_done: u64,
    /// When a reload's sounds play (ticks in): the magazine out, in, the slide.
    pub sound_mag_out: u64,
    pub sound_mag_in: u64,
    pub sound_slide: u64,
    /// The shove a hit gives (blocks a tick): a bullet barely moves a body.
    pub knockback: f64,
}

pub const GLOCK19: Gun = Gun {
    item: "gunworks:glock19",
    magazines: &[0, 3, 1, 2],
    ammo: "gunworks:ammo_9mm",
    name: "item.gunworks.glock19",
    caliber: "9mm",
    model: "glock19",
    action: Action::Autoloader,
    cylinder: 0,
    fits: ALL,
    mount: Mount::Pistol,
    points: GLOCK_POINTS,
    shot_sound: "gunworks:glock_shot",
    shot_sound_suppressed: "gunworks:glock_shot_suppressed",
    shot_pitch: 1.0,
    shot_volume: 1.0,
    shrink: 1.0,
    rifle: false,
    cartridge: &PISTOL_ROUND,
    interval: 2,
    auto_interval: 0.0,
    modes: &[FireMode::Semi],
    damage: 5.0,
    headshot: 4.0,
    pellets: 1,
    pellet_spread: 0.0,
    zero_max: 0,
    iron_zero: (0, 0),
    adapter: false,
    eastern: false,
    default_optic: "",
    speed: 18.0,
    gravity: 0.0245,
    life: 24,
    drag_length: 490.0,
    sight_height: 0.03,
    optic_height: 0.05,
    zero: 25.0,
    hip_spread: 1.6,
    ads_spread: 0.22,
    move_spread: 1.4,
    dispersion: 0.07,
    kick_up: 1.5,
    kick_side: 0.45,
    zoom: 0.88,
    reload_tactical: 30,
    reload_empty: 34,
    rack: 16,
    rack_done: 9,
    single: 30,
    single_done: 24,
    sound_mag_out: 5,
    sound_mag_in: 17,
    sound_slide: 23,
    knockback: 0.02,
};

/// The same Glock 19 in desert colours: its own item, the same magazines, rounds and handling.
pub const GLOCK19_DESERT: Gun =
    Gun { item: "gunworks:glock19_desert", name: "item.gunworks.glock19_desert", model: "glock19_desert", ..GLOCK19 };

/// The full-size Glock: a longer slide and grip, a little more speed and a little less flip; it takes the 17s, the
/// 19s and the drum (a Glock 19's 15 sits too short in its grip).
pub const GLOCK17: Gun = Gun {
    item: "gunworks:glock17",
    magazines: &[3, 1, 2],
    name: "item.gunworks.glock17",
    model: "glock17",
    points: Points { muzzle: [33.5, 9.0, 0.0], ..GLOCK_POINTS },
    speed: 18.6,
    dispersion: 0.06,
    kick_up: 1.4,
    kick_side: 0.4,
    shrink: 2.0,
    ..GLOCK19
};

/// The SIG Sauer P320, full size: 9mm, 17 rounds, a heavier slide that sits lower in the hand.
pub const P320: Gun = Gun {
    item: "gunworks:p320",
    magazines: &[4],
    name: "item.gunworks.p320",
    model: "p320",
    points: Points { muzzle: [34.0, 9.0, 0.0], port: [17.0, 12.5, 3.3], ..GLOCK_POINTS },
    speed: 18.6,
    dispersion: 0.06,
    kick_up: 1.35,
    kick_side: 0.38,
    shrink: 2.0,
    ..GLOCK19
};

/// The Colt 1911, Government: seven .45 ACP, heavy and slow. Iron sights only (no rail, no optic cut, no thread).
pub const M1911: Gun = Gun {
    item: "gunworks:m1911",
    magazines: &[5],
    ammo: "gunworks:ammo_45acp",
    name: "item.gunworks.m1911",
    caliber: ".45 ACP",
    model: "m1911",
    fits: NONE,
    points: Points {
        sight: [-12.5, 14.75, 0.0],
        muzzle: [36.5, 9.0, 0.0],
        port: [18.0, 12.5, 2.6],
        slide_hold: [-11.0, 11.0, -4.4],
        trigger_pivot: [6.25, 3.75, 0.0],
        ..GLOCK_POINTS
    },
    shot_pitch: 0.84,
    shot_volume: 1.15,
    damage: 6.0,
    speed: 12.6,
    drag_length: 700.0,
    life: 30,
    sight_height: 0.025,
    dispersion: 0.06,
    kick_up: 2.2,
    kick_side: 0.5,
    reload_tactical: 32,
    reload_empty: 36,
    shrink: 2.0,
    ..GLOCK19
};

/// The FN FNX-45 Tactical: fifteen .45 ACP, a threaded barrel, an optics plate on the slide, tall sights to see
/// over a suppressor.
pub const FNX45: Gun = Gun {
    item: "gunworks:fnx45",
    magazines: &[6],
    ammo: "gunworks:ammo_45acp",
    name: "item.gunworks.fnx45",
    caliber: ".45 ACP",
    model: "fnx45",
    points: Points {
        sight: [-13.0, 17.0, 0.0],
        optic: [0.0, 0.75, 0.0],
        muzzle: [38.5, 9.0, 0.0],
        port: [17.5, 13.0, 3.4],
        slide_hold: [-11.5, 11.5, -5.2],
        slide_travel: 5.5,
        ..GLOCK_POINTS
    },
    shot_pitch: 0.86,
    shot_volume: 1.15,
    damage: 6.0,
    speed: 13.0,
    drag_length: 700.0,
    life: 30,
    sight_height: 0.034,
    kick_up: 2.0,
    kick_side: 0.45,
    reload_tactical: 32,
    reload_empty: 36,
    shrink: 2.0,
    ..GLOCK19
};

/// The Colt Python, six inches: six .357 Magnum in the cylinder, a double-action pull for every shot.
pub const PYTHON: Gun = Gun {
    item: "gunworks:python",
    magazines: &[],
    ammo: "gunworks:ammo_357",
    name: "item.gunworks.python",
    caliber: ".357 Magnum",
    model: "python",
    action: Action::Revolver,
    cylinder: 6,
    fits: NONE,
    points: Points {
        sight: [-6.0, 15.3, 0.0],
        muzzle: [40.0, 11.35, 0.0],
        port: [0.0, 11.35, 0.0],
        slide_hold: [-9.0, 11.0, -4.0],
        trigger_pivot: [0.75, 3.5, 0.0],
        slide_travel: 0.0,
        barrel_travel: 0.0,
        cylinder: [0.0, 8.75, 0.0],
        crane: [0.0, 5.0, -3.0],
        hammer: [-10.5, 9.0, 0.0],
        ..GLOCK_POINTS
    },
    shot_pitch: 0.78,
    shot_volume: 1.5,
    interval: 4,
    damage: 8.5,
    speed: 22.0,
    drag_length: 520.0,
    life: 28,
    sight_height: 0.018,
    dispersion: 0.05,
    hip_spread: 1.8,
    kick_up: 3.2,
    kick_side: 0.8,
    zoom: 0.86,
    knockback: 0.04,
    shrink: 2.0,
    ..GLOCK19
};

/// The Desert Eagle, Mark XIX: seven .50 AE, gas-operated with a fixed barrel and a rail on top for a red dot.
pub const DEAGLE: Gun = Gun {
    item: "gunworks:deagle",
    magazines: &[7],
    ammo: "gunworks:ammo_50ae",
    name: "item.gunworks.deagle",
    caliber: ".50 AE",
    model: "deagle",
    fits: Fits { optic: true, muzzle: true, rail: false },
    points: Points {
        sight: [-14.0, 18.5, 0.0],
        optic: [31.5, 3.5, 0.0],
        optic_on_slide: false,
        muzzle: [48.0, 12.5, 0.0],
        muzzle_scale: 1.3,
        port: [11.0, 13.5, 3.7],
        slide_hold: [-12.0, 11.0, -5.2],
        slide_travel: 6.0,
        barrel_travel: 0.0,
        ..GLOCK_POINTS
    },
    shot_pitch: 0.7,
    shot_volume: 1.7,
    interval: 5,
    damage: 11.0,
    speed: 23.5,
    drag_length: 600.0,
    life: 28,
    sight_height: 0.028,
    dispersion: 0.06,
    hip_spread: 2.1,
    ads_spread: 0.25,
    kick_up: 5.0,
    kick_side: 1.2,
    zoom: 0.86,
    reload_tactical: 34,
    reload_empty: 38,
    knockback: 0.06,
    shrink: 2.0,
    ..GLOCK19
};

/// The M4A1 carbine: 5.56 NATO from a 14.5 inch barrel, semi-automatic or automatic (about 800 a minute), iron
/// sights on a flat-top (a red dot goes on a riser, level with them), a quad rail for the laser, a suppressor over
/// the birdcage. It takes every magazine it takes in DayZ: PMAGs, STANAGs, coupled STANAGs, the 60-round one.
pub const M4A1: Gun = Gun {
    item: "gunworks:m4a1",
    magazines: &[8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18],
    ammo: "gunworks:ammo_556",
    name: "item.gunworks.m4a1",
    caliber: "5.56 NATO",
    model: "m4a1",
    action: Action::Autoloader,
    cylinder: 0,
    fits: ALL,
    mount: Mount::M4,
    points: M4_POINTS,
    shot_sound: "gunworks:m4_shot",
    shot_sound_suppressed: "gunworks:m4_shot_suppressed",
    shot_pitch: 1.0,
    shot_volume: 1.4,
    shrink: 4.0,
    rifle: true,
    cartridge: &RIFLE_ROUND,
    interval: 2,
    auto_interval: 1.5,
    modes: &[FireMode::Semi, FireMode::Auto],
    damage: 11.0,
    headshot: 4.0,
    pellets: 1,
    pellet_spread: 0.0,
    zero_max: 0,
    iron_zero: (0, 0),
    adapter: false,
    eastern: false,
    default_optic: "",
    // 900 m/s, slowing to about 650 at 300 m.
    speed: 45.0,
    gravity: 0.0245,
    // Long enough to reach the farthest zero (1000 m: about 40 ticks, still near 300 m/s).
    life: 44,
    drag_length: 950.0,
    // Its sights 66 mm over the bore, zeroed at 50 m (and so again near 200).
    sight_height: 0.066,
    optic_height: 0.066,
    zero: 50.0,
    hip_spread: 2.4,
    ads_spread: 0.15,
    move_spread: 1.8,
    dispersion: 0.035,
    kick_up: 0.6,
    kick_side: 0.3,
    zoom: 0.8,
    reload_tactical: 34,
    reload_empty: 42,
    rack: 16,
    rack_done: 9,
    single: 30,
    single_done: 24,
    sound_mag_out: 5,
    sound_mag_in: 19,
    sound_slide: 25,
    knockback: 0.03,
};

/// Every gun.
pub const GUNS: [&Gun; 36] = [&GLOCK19, &GLOCK19_DESERT, &GLOCK17, &P320, &M1911, &FNX45, &PYTHON, &DEAGLE, &M4A1, &AKM, &AK74, &AK101, &M16A2, &SCAR_L, &SCAR_H, &FAL, &AUG_A1, &AUG_A3, &AWM, &BBF95, &CZ527, &CZ550, &G36, &M14, &M70, &M82, &MOSIN, &MP133, &MP18, &MP43, &MP5K, &PM12, &SAIGA12K, &SKS, &SVD, &UMP45];

/// Damage from a bullet flying at `speed`: what it carries of the muzzle energy.
/// What a body takes out of a round going through it (in damage, which goes with the round's energy): a man-sized
/// one (0.6 blocks wide) 12, a wider one more, a small one less.
pub const BODY_STOPS: f32 = 12.0;

/// A round at `speed` that struck a body `width` blocks wide: its speed coming out the other side, or None if it
/// stays in. Damage goes with energy (the square of the speed), so what is left is the energy less the body's
/// share. A pistol or 5.56 round stays in a zombie; a 7.62x51 comes out spent; a .338 with half its energy, enough
/// for a second; a .50 BMG goes through two. Shotgun pellets never come out.
pub fn passes_through(gun: &Gun, speed: f64, width: f64) -> Option<f64> {
    if gun.pellets > 1 {
        return None;
    }
    let energy = damage_at(gun, speed);
    let cost = BODY_STOPS * (width as f32 / 0.6).clamp(0.5, 3.0);
    let left = energy - cost;
    // Out with less than a sixth of a man's share it has no more to do.
    (left > BODY_STOPS / 6.0).then(|| gun.speed * ((left / gun.damage) as f64).sqrt())
}

pub fn damage_at(gun: &Gun, speed: f64) -> f32 {
    let k = (speed / gun.speed).clamp(0.0, 1.0);
    gun.damage * (k * k) as f32
}

/// A fire selector's setting: one round a pull, a burst of `BURST` while the trigger stays held, or automatic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FireMode {
    Semi = 0,
    Burst = 1,
    Auto = 2,
}

/// The rounds of a burst (the M16A2's three).
pub const BURST: u32 = 3;

impl FireMode {
    pub fn from_code(code: i32) -> Option<FireMode> {
        [FireMode::Semi, FireMode::Burst, FireMode::Auto].get(usize::try_from(code).ok()?).copied()
    }

    /// Faster than a finger: burst and automatic, at the gun's cadence.
    pub fn cycles(self) -> bool {
        self != FireMode::Semi
    }
}

/// The setting `gun`'s selector is on, from what its stack keeps (`mode`; from before there were bursts, `auto`): one
/// the gun does not have is its first.
pub fn fire_mode(gun: &Gun, mode: Option<i32>, legacy_auto: Option<i32>) -> FireMode {
    let stored = mode
        .and_then(FireMode::from_code)
        .or_else(|| legacy_auto.map(|a| if a > 0 { FireMode::Auto } else { FireMode::Semi }));
    stored.filter(|m| gun.modes.contains(m)).unwrap_or(gun.modes[0])
}

/// The selector's next setting after `now`.
pub fn next_mode(gun: &Gun, now: FireMode) -> FireMode {
    let i = gun.modes.iter().position(|m| *m == now).map_or(0, |i| i + 1);
    gun.modes[i % gun.modes.len()]
}

/// The steps of the zeroing (blocks: metres), as in DayZ.
pub const ZERO_STEP: i32 = 50;

/// What a gun's sights can be zeroed for (metres, in `ZERO_STEP`s), with `optic` on it; `None` for a pistol, whose
/// zero stays where it is. Iron sights and red dots 50 to 300 m; a scope from 100 m, to 600 m up to 4x and to 1000 m
/// past that.
pub fn zero_range(gun: &Gun, optic: Option<&Optic>) -> Option<(i32, i32)> {
    // A shotgun's pattern isn't zeroed.
    if !gun.rifle || gun.pellets > 1 {
        return None;
    }
    let most = optic.and_then(|o| o.zoom.iter().copied().reduce(f32::max));
    let (lo, hi) = match most {
        None if gun.iron_zero != (0, 0) => gun.iron_zero,
        None => (50, 300),
        Some(m) if m <= 4.0 => (100, 600),
        Some(_) => (100, 1000),
    };
    // A gun's own limit: a submachine gun's is short; a .338 or .50 with a scope reaches further.
    Some(match gun.zero_max {
        0 => (lo, hi),
        z if most.is_some() && z > hi => (lo, z),
        z => (lo.min(z), hi.min(z)),
    })
}

/// The zero the gun shoots at (metres): what was set (`stored`), else its own, kept in range and on a step.
pub fn zero_for(gun: &Gun, optic: Option<&Optic>, stored: Option<i32>) -> f64 {
    match zero_range(gun, optic) {
        None => gun.zero,
        Some((lo, hi)) => {
            let z = stored.unwrap_or(gun.zero.round() as i32);
            let stepped = (z as f64 / ZERO_STEP as f64).round() as i32 * ZERO_STEP;
            stepped.clamp(lo, hi) as f64
        }
    }
}

/// The zero one step up (`up`) or down from `now`, in range.
pub fn zero_step(gun: &Gun, optic: Option<&Optic>, now: f64, up: bool) -> Option<i32> {
    let (lo, hi) = zero_range(gun, optic)?;
    let z = now.round() as i32 + if up { ZERO_STEP } else { -ZERO_STEP };
    Some(z.clamp(lo, hi))
}

/// One tick of a bullet's flight in still air, as the server flies it: on along its velocity (falling half a tick's
/// gravity on the way), then gravity, then the air's drag on its speed. Position and velocity in the plane of the
/// shot (forward, up).
pub fn fly(gun: &Gun, pos: [f64; 2], vel: [f64; 2]) -> ([f64; 2], [f64; 2]) {
    let pos = [pos[0] + vel[0], pos[1] + vel[1] - 0.5 * gun.gravity];
    let vel = [vel[0], vel[1] - gun.gravity];
    let keep = (-(vel[0].hypot(vel[1])) / gun.drag_length).exp();
    (pos, [vel[0] * keep, vel[1] * keep])
}

/// Where a bullet fired `angle` (radians) above a level line of sight, from `height` below it, is against that line
/// when it has come `distance` forward (blocks; up is above it). `None` if it never gets there in its life.
pub fn height_at(gun: &Gun, height: f64, angle: f64, distance: f64) -> Option<f64> {
    let (mut pos, mut vel) = ([0.0, -height], [gun.speed * angle.cos(), gun.speed * angle.sin()]);
    for _ in 0..gun.life.max(1) * 2 {
        let (p, v) = fly(gun, pos, vel);
        if p[0] >= distance {
            let k = (distance - pos[0]) / (p[0] - pos[0]);
            return Some(pos[1] + (p[1] - pos[1]) * k);
        }
        (pos, vel) = (p, v);
    }
    None
}

/// How far above the line of sight the bore points (radians), so the bullet meets that line at `zero` (blocks): it
/// starts `height` below it (the sights' height over the bore) and drops on the way, slowed by the air, as the
/// server flies it.
pub fn zero_angle(gun: &Gun, height: f64, zero: f64) -> f64 {
    // Without the air first, then the secant on the real flight.
    let t = zero / gun.speed;
    let mut a0 = (height + 0.5 * gun.gravity * t * t) / zero;
    let mut a1 = a0 * 1.2;
    let at = |a: f64| height_at(gun, height, a, zero).unwrap_or(-1e3);
    let (mut h0, mut h1) = (at(a0), at(a1));
    for _ in 0..30 {
        if h1.abs() < 1e-5 || (h1 - h0).abs() < 1e-12 {
            break;
        }
        let a2 = a1 - h1 * (a1 - a0) / (h1 - h0);
        (a0, h0) = (a1, h1);
        a1 = a2;
        h1 = at(a1);
    }
    a1
}

/// The unit vector a yaw and pitch (degrees, Minecraft's) look along.
pub fn direction(yaw: f32, pitch: f32) -> [f64; 3] {
    let (y, p) = ((yaw as f64).to_radians(), (pitch as f64).to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

#[cfg(test)]
mod tests {
    #[test]
    fn big_rounds_go_through_a_body_into_the_next_small_ones_stay_in() {
        let through = |g: &Gun| passes_through(g, g.speed, 0.6);
        assert!(through(&GLOCK19).is_none(), "a 9mm stays in");
        assert!(through(&M4A1).is_none(), "a 5.56 stays in");
        let awm = through(&AWM).expect("a .338 comes out");
        let left = damage_at(&AWM, awm);
        assert!(left > 8.0 && left < AWM.damage, "the .338 hits the second for {left}");
        // Out of the second zombie: spent.
        assert!(passes_through(&AWM, awm, 0.6).is_none());
        // The .50 goes through two.
        let m82 = through(&M82).expect("a .50 comes out");
        assert!(passes_through(&M82, m82, 0.6).is_some(), "a .50 goes through a second");
        // A cow (0.9 wide) takes more out of it than a zombie.
        let cow = passes_through(&AWM, AWM.speed, 0.9).map_or(0.0, |v| v);
        assert!(cow < awm);
    }

    use super::*;

    #[test]
    fn every_gun_has_its_own_sounds() {
        for g in GUNS {
            assert!(gun_sounds(g.model).is_some(), "{}: not in soundgen.py's GUNS", g.model);
        }
    }

    #[test]
    fn damage_falls_with_the_speed() {
        assert_eq!(damage_at(&GLOCK19, 18.0), 5.0);
        let at_100m = damage_at(&GLOCK19, 18.0 * (-100.0f64 / 490.0).exp());
        assert!(at_100m > 3.0 && at_100m < 3.7, "{at_100m}");
    }

    #[test]
    fn the_zero_is_a_tenth_of_a_degree() {
        let a = zero_angle(&GLOCK19, GLOCK19.sight_height, GLOCK19.zero).to_degrees();
        assert!(a > 0.08 && a < 0.2, "{a}");
    }

    #[test]
    fn the_desert_glock_shoots_as_the_black_one() {
        let (a, b) = (&GLOCK19, &GLOCK19_DESERT);
        assert_ne!(a.item, b.item);
        assert_eq!((a.magazines, a.ammo, a.damage), (b.magazines, b.ammo, b.damage));
        assert_eq!(b.model, "glock19_desert");
    }

    #[test]
    fn the_glocks_share_their_magazines() {
        let caps = |g: &Gun| -> Vec<i32> { g.magazines.iter().map(|&m| MAGAZINES[m].capacity).collect() };
        assert_eq!(caps(&GLOCK19), [15, 17, 19, 50]);
        assert_eq!(caps(&GLOCK17), [17, 19, 50]);
    }

    #[test]
    fn every_gun_takes_only_magazines_of_its_own_rounds() {
        for g in GUNS {
            assert!(g.magazines.iter().all(|&m| MAGAZINES[m].ammo == g.ammo), "{}", g.item);
            // Fed from magazines, or loaded round by round: never both, never neither.
            assert_eq!(g.magazines.is_empty(), g.cylinder > 0, "{}", g.item);
            // A revolver and a break action are always loaded straight in.
            assert!(!matches!(g.action, Action::Revolver | Action::Break) || g.cylinder > 0, "{}", g.item);
        }
    }

    #[test]
    fn items_are_named_once() {
        let mut ids: Vec<&str> = GUNS.iter().map(|g| g.item).chain(MAGAZINES.iter().map(|m| m.item)).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n);
    }

    #[test]
    fn a_50_ae_hits_harder_than_a_9mm() {
        assert!(damage_at(&DEAGLE, DEAGLE.speed) > 2.0 * damage_at(&GLOCK19, GLOCK19.speed));
        assert!(zero_angle(&DEAGLE, DEAGLE.sight_height, DEAGLE.zero) > 0.0);
    }

    #[test]
    fn a_45_hits_harder_than_a_9mm_and_softer_than_a_357() {
        for gun in [&M1911, &FNX45] {
            assert!(gun.damage > GLOCK19.damage && gun.damage < PYTHON.damage);
        }
    }

    #[test]
    fn the_desert_eagle_takes_a_larger_suppressor() {
        assert!(DEAGLE.fits.muzzle && DEAGLE.points.muzzle_scale > 1.0);
    }

    #[test]
    fn the_m4_fires_5_56_from_its_own_magazine_automatically_too() {
        let caps: Vec<i32> = M4A1.magazines.iter().map(|&m| MAGAZINES[m].capacity).collect();
        assert_eq!(caps, [30, 10, 20, 40, 10, 20, 30, 40, 30, 60, 60]);
        assert!(M4A1.magazines.iter().all(|&m| MAGAZINES[m].rifle) && M4A1.rifle);
        // Every one of them looks its own way on the gun.
        let mut looks: Vec<&str> = M4A1.magazines.iter().map(|&m| MAGAZINES[m].look).collect();
        looks.sort();
        looks.dedup();
        assert_eq!(looks.len(), M4A1.magazines.len());
        // 800 rounds a minute, semi-automatic no faster than a finger.
        let rpm = 1200.0 / M4A1.auto_interval;
        assert!((750.0..=950.0).contains(&rpm), "{rpm}");
        assert!(M4A1.auto_interval < M4A1.interval as f32);
        assert!(GUNS.iter().filter(|g| !g.rifle).all(|g| g.auto_interval == 0.0));
    }

    #[test]
    fn a_5_56_outranges_a_9mm() {
        // Faster, and keeping its speed: still more than the 9mm's muzzle damage at 100 m.
        assert!(M4A1.speed > 2.0 * GLOCK19.speed);
        let at_100m = damage_at(&M4A1, M4A1.speed * (-100.0f64 / M4A1.drag_length).exp());
        assert!(at_100m > GLOCK19.damage, "{at_100m}");
        // The rifle's zero is a tenth of a degree too: it crosses the sights again near 200 m.
        let a = zero_angle(&M4A1, M4A1.sight_height, M4A1.zero);
        assert!(a.to_degrees() > 0.05 && a.to_degrees() < 0.15, "{}", a.to_degrees());
    }

    #[test]
    fn default_optics_fit_and_the_hunting_scope_only_hunting_mounts() {
        let hunting = OPTICS.iter().position(|o| o.item == "gunworks:hunting_scope").unwrap();
        for (i, g) in GUNS.iter().enumerate() {
            if !g.default_optic.is_empty() {
                let o = OPTICS.iter().position(|o| o.item == g.default_optic).unwrap();
                assert!(takes_optic(i, o), "{}: its default optic does not fit", g.item);
            }
            assert_eq!(takes_optic(i, hunting), g.mount == Mount::Hunting, "{}", g.item);
        }
    }

    #[test]
    fn shrunk_models_are_drawn_back_to_size() {
        for g in GUNS {
            assert!([1.0, 2.0, 4.0, 8.0, 16.0].contains(&g.shrink), "{}", g.item);
        }
        for m in MAGAZINES {
            assert!([1.0, 2.0, 4.0, 8.0].contains(&m.shrink), "{}", m.item);
            // A pistol's magazine (up the grip) holds pistol rounds.
            assert!(m.rifle || m.cartridge.round == PISTOL_ROUND.round, "{}", m.item);
        }
    }

    #[test]
    fn a_magazine_comes_out_of_its_well_along_a_unit_vector() {
        for g in GUNS {
            let d = g.points.mag_down;
            assert!(((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() - 1.0).abs() < 1e-4, "{}", g.item);
        }
    }

    #[test]
    fn every_zero_puts_the_bullet_on_the_line_of_sight_there() {
        for g in GUNS.iter().filter(|g| g.rifle) {
            for optic in [None, Some(&OPTICS[0])].into_iter().chain(OPTICS.iter().filter(|o| !o.zoom.is_empty()).map(Some)) {
                // (A shotgun is not zeroed.)
                let Some((lo, hi)) = zero_range(g, optic) else { continue };
                for z in (lo..=hi).step_by(ZERO_STEP as usize) {
                    let a = zero_angle(g, g.optic_height, z as f64);
                    let h = height_at(g, g.optic_height, a, z as f64).unwrap_or(f64::NAN);
                    assert!(h.abs() < 0.05, "{} at {z} m: {h}", g.item);
                }
            }
        }
        // A pistol's own zero too.
        let a = zero_angle(&GLOCK19, GLOCK19.sight_height, 25.0);
        assert!(height_at(&GLOCK19, GLOCK19.sight_height, a, 25.0).unwrap().abs() < 0.01);
    }

    #[test]
    fn the_bullet_drops_more_the_farther_it_goes() {
        // Zeroed at 100 m: below the line beyond, and ever more.
        let a = zero_angle(&M4A1, M4A1.sight_height, 100.0);
        let drops: Vec<f64> = [200.0, 300.0, 400.0, 600.0].iter().map(|d| height_at(&M4A1, M4A1.sight_height, a, *d).unwrap()).collect();
        assert!(drops.windows(2).all(|w| w[1] < w[0]) && drops[0] < 0.0, "{drops:?}");
        // About 1.1 m below at 400 m for a 5.56 zeroed at 100: within reason of real tables (0.9 to 1.6 m).
        assert!((-1.6..-0.6).contains(&drops[2]), "{}", drops[2]);
        // A higher zero shoots higher at range, and reaching 1000 m needs a steeper bore.
        assert!(zero_angle(&M4A1, M4A1.sight_height, 1000.0) > zero_angle(&M4A1, M4A1.sight_height, 300.0));
    }

    #[test]
    fn rifle_bullets_live_to_the_farthest_zero() {
        for g in GUNS.iter().filter(|g| g.rifle) {
            // Its farthest zero with any optic it might carry.
            let far = OPTICS.iter().map(Some).chain([None]).filter_map(|o| zero_range(g, o)).map(|r| r.1).max();
            let Some(far) = far else { continue };
            let far = far as f64;
            let a = zero_angle(g, g.optic_height, far);
            assert!(height_at(g, g.optic_height, a, far).is_some_and(|h| h.abs() < 0.05), "{}", g.item);
            let mut flown = 0.0;
            let (mut p, mut v) = ([0.0, 0.0], [g.speed, 0.0]);
            for _ in 0..g.life {
                (p, v) = fly(g, p, v);
                flown = p[0];
            }
            assert!(flown >= far, "{} reaches only {flown:.0} m of {far} m", g.item);
        }
    }

    #[test]
    fn muzzle_speeds_are_those_of_their_calibers() {
        // m/s: a block a tick is 20 m/s.
        for g in GUNS {
            let ms = g.speed * 20.0;
            let (lo, hi) = match g.caliber {
                "9mm" => (330.0, 400.0),
                ".45 ACP" => (230.0, 290.0),
                ".357 Magnum" => (400.0, 490.0),
                ".50 AE" => (420.0, 500.0),
                "5.56 NATO" | "5.45x39mm" => (850.0, 990.0),
                "7.62x39mm" => (690.0, 740.0),
                "7.62x51mm NATO" | ".308 Win" => (780.0, 860.0),
                "7.62x54mmR" => (780.0, 880.0),
                ".338 Lapua Magnum" => (850.0, 950.0),
                ".50 BMG" => (820.0, 900.0),
                // Buckshot, 9 mm pellets.
                "12 Gauge" => (370.0, 430.0),
                other => panic!("{}: no speeds known for {other}", g.item),
            };
            assert!((lo..=hi).contains(&ms), "{} ({}): {ms} m/s", g.item, g.caliber);
        }
    }

    #[test]
    fn the_m16a2_fires_semi_and_bursts_the_m4_full_auto() {
        assert_eq!(M16A2.modes, [FireMode::Semi, FireMode::Burst]);
        assert_eq!(M4A1.modes, [FireMode::Semi, FireMode::Auto]);
        assert!(GUNS.iter().filter(|g| !g.rifle).all(|g| g.modes == [FireMode::Semi]));
        // An M16 left on automatic from before is on semi; an M4 so left stays automatic.
        assert_eq!(fire_mode(&M16A2, None, Some(1)), FireMode::Semi);
        assert_eq!(fire_mode(&M4A1, None, Some(1)), FireMode::Auto);
        assert_eq!(fire_mode(&M16A2, Some(1), None), FireMode::Burst);
        assert_eq!(next_mode(&M16A2, FireMode::Burst), FireMode::Semi);
        assert_eq!(next_mode(&M16A2, FireMode::Semi), FireMode::Burst);
        assert_eq!(next_mode(&GLOCK19, FireMode::Semi), FireMode::Semi);
    }

    #[test]
    fn the_zero_keeps_to_its_range_in_steps_of_50() {
        assert_eq!(zero_range(&GLOCK19, None), None);
        assert_eq!(zero_for(&GLOCK19, None, Some(300)), 25.0);
        assert_eq!(zero_range(&M4A1, None), Some((50, 300)));
        assert_eq!(zero_for(&M4A1, None, None), 50.0);
        assert_eq!(zero_step(&M4A1, None, 50.0, true), Some(100));
        assert_eq!(zero_step(&M4A1, None, 50.0, false), Some(50));
        assert_eq!(zero_step(&M4A1, None, 300.0, true), Some(300));
        let variable = OPTICS.iter().find(|o| o.zoom.len() > 1).unwrap();
        assert_eq!(zero_range(&M4A1, Some(variable)), Some((100, 1000)));
        // Off a scope that went to 800, back on iron sights: 300.
        assert_eq!(zero_for(&M4A1, None, Some(800)), 300.0);
        assert_eq!(zero_for(&M4A1, Some(variable), None), 100.0);
        let four = OPTICS.iter().find(|o| o.zoom == [4.0]).unwrap();
        assert_eq!(zero_range(&M4A1, Some(four)), Some((100, 600)));
    }

    #[test]
    fn an_aks_iron_sights_zero_from_100_to_1000_m_and_others_to_300() {
        assert_eq!(zero_range(&AK101, None), Some((100, 1000)));
        assert_eq!(zero_range(&M4A1, None), Some((50, 300)));
        assert!(AK101.adapter && AK101.eastern && !M4A1.adapter);
    }

    #[test]
    fn a_rifles_sight_height_is_its_models_line_of_sight() {
        // The rifles' models are 4.4 mm a texel with the bore at texel 9: the sights' point over it is the height the
        // bullet starts below the line of sight (the AKs once said 205 mm for their 46).
        for g in GUNS.iter().filter(|g| g.rifle) {
            let mm = (g.points.sight[1] - 9.0) * 4.4;
            // (Within 10 mm: the hand-made M4A1's model has them at 72.6 mm, its real 66 mm are kept.)
            assert!((mm - g.sight_height as f32 * 1000.0).abs() < 10.0, "{}: sights {mm:.1} mm, sight_height {}", g.item, g.sight_height);
        }
    }

    #[test]
    fn every_gun_has_a_fire_mode_and_a_cadence_for_its_fast_ones() {
        for g in GUNS {
            assert!(!g.modes.is_empty(), "{}", g.item);
            assert!(g.interval > 0, "{}", g.item);
            if g.modes.iter().any(|m| m.cycles()) {
                assert!(g.auto_interval > 0.0, "{}: burst or auto with no cadence", g.item);
            }
        }
    }

    #[test]
    fn looking_south_is_plus_z() {
        let d = direction(0.0, 0.0);
        assert!((d[2] - 1.0).abs() < 1e-9 && d[0].abs() < 1e-9);
    }
}

/// Each gun's own sounds (claude-tools/riflegen/soundgen.py synthesizes them from the real gun's round, barrel,
/// muzzle device and action).
mod sounds {
    include!("sounds_gen.rs");
}
pub use sounds::{gun_sounds, GunSounds};

/// The shot a gun makes, plain and suppressed: its own, or the gun's table entry for one without.
pub fn shot_sounds(g: &Gun) -> (&'static str, &'static str) {
    gun_sounds(g.model).map_or((g.shot_sound, g.shot_sound_suppressed), |s| (s.shot, s.shot_suppressed))
}

/// The rifles beside the M4A1, generated from their specs. (Their measured points can come out near a constant such
/// as 1/pi: they are data, not that constant.)
#[allow(clippy::approx_constant)]
mod rifles {
    include!("rifles_gen.rs");
}
pub use rifles::*;
