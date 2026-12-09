//! The first-person view: the gun in both hands, built from its parts (frame, slide, barrel, trigger, magazine) so
//! each can move, the arms reaching for it, the flash, the casings; and a magazine held up to be loaded.
//!
//! Everything is drawn in the hand pass (`render_hand`), in its view space (blocks: +x right, +y up, -z ahead),
//! from standalone models baked with the resources (`models/gun/*.json`).
use std::sync::Mutex;

use mod_api::*;

use crate::anim::{self, M4, add3, lerp, lerp3, smooth};
use crate::client::{Casing, Client, LoadAnim, LoadEnd, Shot, What, client};
use crate::data::{self, GunState, Kit};
use crate::guns::{Action, GUNS, MAGAZINES, Points};
use crate::server::ReloadKind;

/// How far a break action's barrels tip down, broken open (degrees).
const BREAK_ANGLE: f32 = 35.0;

/// How far apart a coupled magazine's two halves are (model texels across, before its shrink): a flip slides the
/// pair over by that much.
const COUPLED_SHIFT: f32 = 1.72;

/// The models every gun shares (the 9mm round: a revolver's in the hand).
const SHARED: [&str; 9] =
    ["round_9mm", "arm", "flash", "red_dot", "red_dot_reticle", "suppressor", "laser", "laser_glow", "laser_dot"];

/// A gun's own parts, by file: a pistol's frame, slide, barrel and trigger; a rifle's frame, bolt carrier (its
/// slide), charging handle, trigger, rear sight and the riser a red dot sits on; a revolver's frame, cylinder, hammer,
/// trigger, and a round as it sits in a chamber.
fn parts(gun: usize) -> Vec<String> {
    let g = GUNS[gun];
    let names: &[&str] = match g.action {
        Action::Autoloader | Action::Bolt | Action::Pump if g.rifle => &["frame", "slide", "charge", "trigger", "rear", "riser"],
        Action::Autoloader | Action::Bolt | Action::Pump => &["frame", "slide", "barrel", "trigger"],
        Action::Revolver => &["frame", "cylinder", "hammer", "trigger", "round"],
        // A break action's barrels tip down about their hinge.
        Action::Break => &["frame", "slide", "charge", "trigger", "rear", "riser", "barrel"],
    };
    names.iter().map(|n| format!("{}_{n}", g.model)).collect()
}

/// The standalone models, by file: every gun's parts and rounds, every magazine and its top round, and the shared
/// ones.
pub fn model_files() -> Vec<String> {
    let mut all: Vec<String> = (0..GUNS.len()).flat_map(parts).collect();
    all.extend(GUNS.iter().flat_map(|g| [g.cartridge.round, g.cartridge.casing].map(str::to_owned)));
    all.extend(MAGAZINES.iter().flat_map(|m| [m.model, m.top_round, m.cartridge.round].map(str::to_owned)));
    // (Only the generated magazines have their own loose round.)
    all.extend(crate::guns::LOOSE_ROUND_MAGS.iter().map(|m| format!("{m}_loose")));
    all.extend(crate::guns::AMMO_MODELS.iter().flat_map(|a| [format!("{a}_loose"), format!("{a}_case")]));
    all.extend(SHARED.iter().map(|s| (*s).to_owned()));
    all.extend(crate::guns::OPTICS.iter().flat_map(|o| [o.model, o.lit]).filter(|n| !n.is_empty()).map(str::to_owned));
    all.push("rifle_suppressor".to_owned());
    all.push("east_suppressor".to_owned());
    let mut seen = Vec::new();
    all.retain(|n| {
        let new = !seen.contains(n);
        if new {
            seen.push(n.clone());
        }
        new
    });
    all
}

/// One gun's parts: the slide and barrel a pistol's, a rifle's slide (its bolt carrier), charging handle, rear sight
/// and riser, the cylinder, hammer and chambered round a revolver's; and the round and spent case it throws out.
#[derive(Clone, Copy)]
struct GunModels {
    frame: ModelRef,
    trigger: ModelRef,
    slide: Option<ModelRef>,
    barrel: Option<ModelRef>,
    charge: Option<ModelRef>,
    rear: Option<ModelRef>,
    riser: Option<ModelRef>,
    cylinder: Option<ModelRef>,
    hammer: Option<ModelRef>,
    chambered: Option<ModelRef>,
    /// A break action's barrels, turned about `Points::crane` (their hinge) when it is broken open.
    broken: Option<ModelRef>,
    round: ModelRef,
    casing: ModelRef,
    /// Its ammo's own loose round and spent case (generated, their middle at the origin), where they exist: the
    /// cartridge's generic ones were another round's size and colour.
    own_round: Option<(ModelRef, ModelRef)>,
}

#[derive(Clone)]
pub struct Models {
    guns: Vec<GunModels>,
    /// In `guns::MAGAZINES` order: each magazine, its top round, and a round of its as the hand loads it.
    mags: Vec<ModelRef>,
    mag_rounds: Vec<ModelRef>,
    /// The round the hand loads into each magazine: its own (`true`: generated from its cartridge, its middle at
    /// the origin), or its cartridge's generic round.
    mag_loose: Vec<(ModelRef, bool)>,
    /// The 9mm: a revolver's round in the hand.
    round: ModelRef,
    arm: ModelRef,
    flash: ModelRef,
    suppressor: ModelRef,
    /// In `guns::OPTICS` order: each optic, and its glowing reticle if it has one; the rifles' suppressor.
    optics: Vec<(ModelRef, Option<ModelRef>)>,
    rifle_suppressor: ModelRef,
    east_suppressor: ModelRef,
    laser: ModelRef,
    laser_glow: ModelRef,
    laser_dot: ModelRef,
}

static MODELS: Mutex<Option<Models>> = Mutex::new(None);

/// After a resource load: the models, looked up once. A gun or magazine whose own model is missing is drawn as the
/// Glock 19's rather than not at all.
pub fn load(host: &dyn ClientHost) {
    let assets = host.render_assets();
    let get = |name: &str| -> Option<ModelRef> {
        let id = Identifier::parse(&format!("gunworks:gun/{name}")).ok()?;
        assets.model(&id).ok()
    };
    let models = (|| {
        let (frame, slide, barrel, trigger) =
            (get("glock19_frame")?, get("glock19_slide")?, get("glock19_barrel")?, get("glock19_trigger")?);
        let (mag, mag_round) = (get("glock19_mag")?, get("glock19_mag_round")?);
        let (round, casing) = (get("round_9mm")?, get("casing_9mm")?);
        let guns = GUNS
            .iter()
            .map(|g| {
                let part = |n: &str| get(&format!("{}_{n}", g.model));
                let revolver = g.action == Action::Revolver;
                let rifle = g.rifle && !revolver;
                GunModels {
                    frame: part("frame").unwrap_or(frame),
                    trigger: part("trigger").unwrap_or(trigger),
                    slide: if revolver { None } else { Some(part("slide").unwrap_or(slide)) },
                    barrel: if revolver || rifle { None } else { Some(part("barrel").unwrap_or(barrel)) },
                    charge: if rifle { part("charge") } else { None },
                    rear: if rifle { part("rear") } else { None },
                    riser: if rifle { part("riser") } else { None },
                    cylinder: if revolver { part("cylinder") } else { None },
                    hammer: if revolver { part("hammer") } else { None },
                    chambered: if revolver { part("round") } else { None },
                    broken: if g.action == Action::Break { part("barrel") } else { None },
                    round: get(g.cartridge.round).unwrap_or(round),
                    casing: get(g.cartridge.casing).unwrap_or(casing),
                    own_round: {
                        let ammo = g.ammo.trim_start_matches("gunworks:");
                        crate::guns::AMMO_MODELS
                            .contains(&ammo)
                            .then(|| Some((get(&format!("{ammo}_loose"))?, get(&format!("{ammo}_case"))?)))
                            .flatten()
                    },
                }
            })
            .collect();
        Some(Models {
            guns,
            mags: MAGAZINES.iter().map(|m| get(m.model).unwrap_or(mag)).collect(),
            mag_rounds: MAGAZINES.iter().map(|m| get(m.top_round).unwrap_or(mag_round)).collect(),
            mag_loose: MAGAZINES
                .iter()
                .map(|m| match get(&format!("{}_loose", m.model)) {
                    Some(own) => (own, true),
                    None => (get(m.cartridge.round).unwrap_or(round), false),
                })
                .collect(),
            round,
            arm: get("arm")?,
            flash: get("flash")?,
            suppressor: get("suppressor")?,
            optics: {
                let (dot, reticle) = (get("red_dot")?, get("red_dot_reticle")?);
                crate::guns::OPTICS
                    .iter()
                    .map(|o| (get(o.model).unwrap_or(dot), if o.lit.is_empty() { None } else { get(o.lit).or(Some(reticle)) }))
                    .collect()
            },
            rifle_suppressor: get("rifle_suppressor").unwrap_or(get("suppressor")?),
            east_suppressor: get("east_suppressor").or(get("rifle_suppressor")).unwrap_or(get("suppressor")?),
            laser: get("laser")?,
            laser_glow: get("laser_glow")?,
            laser_dot: get("laser_dot")?,
        })
    })();
    *MODELS.lock().unwrap_or_else(|e| e.into_inner()) = models;
}

fn models() -> Option<Models> {
    MODELS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

impl Models {
    /// The model of magazine `kind` (its place in `guns::MAGAZINES`).
    fn magazine(&self, kind: usize) -> ModelRef {
        self.mags[kind]
    }
}

/// Where the left hand takes magazine `kind` by its base (gun texels): further down the grip for a longer one.
fn mag_base(p: &Points, kind: usize) -> [f32; 3] {
    match MAGAZINES[kind].shape {
        Some((base, _)) => base,
        None => add3(p.mag_base, anim::scale3(p.mag_down, MAGAZINES[kind].reach)),
    }
}

/// From a round's (or a case's) middle to its model's corner: it lies along +x from there.
/// A gun's round (`live`) or spent case, its middle at the frame's origin: its ammo's own model, or the cartridge's.
fn draw_round(rig: &mut Rig<'_>, gm: GunModels, cartridge: &crate::guns::Cartridge, live: bool) {
    match (gm.own_round, live) {
        (Some((round, _)), true) => rig.model(round),
        (Some((_, case)), false) => rig.model(case),
        (None, true) => {
            rig.translate(texels(centred(cartridge, cartridge.length)));
            rig.part(gm.round, cartridge.shrink);
        }
        (None, false) => {
            rig.translate(texels(centred(cartridge, cartridge.case_length)));
            rig.part(gm.casing, cartridge.shrink);
        }
    }
}

/// From a round's (or a case's) model origin to its middle: the 9 mm's models start at their corner, every other
/// (generated, rifle and shotgun) round's on its axis. (Shifted as if at a corner, a rifle round loaded into a
/// magazine sat half its width off to the side of the lips.)
fn centred(c: &crate::guns::Cartridge, length: f32) -> [f32; 3] {
    if c.round == "round_9mm" { [-length / 2.0, -c.width / 2.0, -c.width / 2.0] } else { [-length / 2.0, 0.0, 0.0] }
}

fn dist3(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = sub(a, b);
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// `hand`, moved along the line to `toward` (both on the gun) just far enough to be within `reach` of `shoulder`.
fn within_reach(hand: [f32; 3], toward: [f32; 3], shoulder: [f32; 3], reach: f32) -> [f32; 3] {
    if dist3(hand, shoulder) <= reach {
        return hand;
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..16 {
        let mid = (lo + hi) / 2.0;
        if dist3(lerp3(hand, toward, mid), shoulder) > reach { lo = mid } else { hi = mid }
    }
    lerp3(hand, toward, hi.min(0.7))
}

// ------------------------------------------------------------------------------------------------ the rig

/// Model texels to view blocks: the gun drawn a little over life size, as shooters do.
const K: f32 = 0.088;
/// The arms' model texels to view blocks.
const ARM_K: f32 = 0.28;
/// The gloved arm's length (model texels, before `ARM_K`): a skinned arm is drawn as long.
const ARM_TEXELS: f32 = 22.0;
/// Where the shoulders are, behind and below the eyes (view space).
const R_SHOULDER: [f32; 3] = [0.32, -0.40, 0.10];
const L_SHOULDER: [f32; 3] = [-0.26, -0.44, 0.06];
/// Where the right arm comes from while it loads a magazine held up in the left hand (the elbow low at the side).
const LOAD_SHOULDER: [f32; 3] = [0.62, -0.38, -0.04];

/// Points every gun has in the same place, in model texels (each gun's own are its `guns::Points`): on a Glock 19,
/// with a red dot on, its window's middle (what is held on the eye's line; other guns' red dots sit where their
/// `points.optic` moves it), and the ejection port the loose round's path (`anim::single_hand`) was laid out for.
const OPTIC_DOT: [f32; 3] = [-5.0, 18.25, 0.0];
const GLOCK_PORT: [f32; 3] = [16.0, 13.0, 3.25];
/// Down a pistol's grip (it leans back 22.5°).
const GRIP_DOWN: [f32; 3] = [-0.382_683_43, -0.923_879_5, 0.0];

const Y: [f32; 3] = [0.0, 1.0, 0.0];
const X: [f32; 3] = [1.0, 0.0, 0.0];
const Z: [f32; 3] = [0.0, 0.0, 1.0];

/// Full light, for the flash (16 times sky light in the low byte, 16 times block light above it).
const FULL_BRIGHT: u32 = 0xF0F0;

fn texels(p: [f32; 3]) -> [f32; 3] {
    [p[0] / 16.0, p[1] / 16.0, p[2] / 16.0]
}

/// The draw context's pose stack, with the same matrix kept here to know where points land.
struct Rig<'a> {
    d: &'a mut dyn BlockEntityDrawContext,
    m: M4,
    saved: Vec<M4>,
}

impl<'a> Rig<'a> {
    fn push(&mut self) {
        self.d.push();
        self.saved.push(self.m);
    }

    fn pop(&mut self) {
        self.d.pop();
        self.m = self.saved.pop().unwrap_or(M4::IDENTITY);
    }

    fn translate(&mut self, v: [f32; 3]) {
        self.d.translate(v);
        self.m = self.m.mul(&M4::translation(v));
    }

    fn rotate(&mut self, axis: [f32; 3], degrees: f32) {
        if degrees == 0.0 {
            return;
        }
        self.d.rotate_about(axis, degrees, [0.0; 3]);
        self.m = self.m.mul(&M4::rotation(axis, degrees));
    }

    fn rotate_about(&mut self, axis: [f32; 3], degrees: f32, pivot: [f32; 3]) {
        if degrees == 0.0 {
            return;
        }
        self.d.rotate_about(axis, degrees, pivot);
        self.m = self
            .m
            .mul(&M4::translation(pivot))
            .mul(&M4::rotation(axis, degrees))
            .mul(&M4::translation([-pivot[0], -pivot[1], -pivot[2]]));
    }

    fn scale(&mut self, k: f32) {
        self.d.scale([k; 3]);
        self.m = self.m.mul(&M4::scaling([k; 3]));
    }

    fn scale3(&mut self, k: [f32; 3]) {
        self.d.scale(k);
        self.m = self.m.mul(&M4::scaling(k));
    }

    fn model(&mut self, m: ModelRef) {
        let _ = self.d.model(m, 0xFFFF_FFFF);
    }

    /// A gun's part or a magazine: kept `shrink` times smaller about texel 8 (for one too long for a model's
    /// bounds) and drawn that much larger, or drawn as it is.
    fn part(&mut self, m: ModelRef, shrink: f32) {
        if shrink == 1.0 {
            self.model(m);
            return;
        }
        self.push();
        self.translate(texels([8.0; 3]));
        self.scale(shrink);
        self.translate(texels([-8.0; 3]));
        self.model(m);
        self.pop();
    }

    /// Magazine `kind`'s top round (a long one's model is stored smaller: `ROUND_SHRINK`).
    fn top_round(&mut self, models: &Models, kind: usize) {
        let m = MAGAZINES[kind].model;
        let shrink = crate::guns::ROUND_SHRINK.iter().find(|(id, _)| *id == m).map_or(1.0, |(_, s)| *s);
        self.part(models.mag_rounds[kind], shrink);
    }

    /// Magazine `kind`.
    fn magazine(&mut self, models: &Models, kind: usize) {
        self.part(models.magazine(kind), MAGAZINES[kind].shrink);
    }

    /// Magazine `kind`, a coupled one shifted across when flipped over (its other half in the well).
    fn magazine_as(&mut self, models: &Models, kind: usize, flipped: bool) {
        if flipped && MAGAZINES[kind].coupled {
            self.push();
            self.translate(texels([0.0, 0.0, COUPLED_SHIFT * MAGAZINES[kind].shrink]));
            self.magazine(models, kind);
            self.pop();
        } else {
            self.magazine(models, kind);
        }
    }

    /// The top round of a coupled magazine's half beside the well: across from the one that feeds (the second half
    /// sits `COUPLED_SHIFT` to -z of the first; flipped over, the first is to +z of it).
    fn other_half_round(&mut self, models: &Models, kind: usize, flipped: bool) {
        let across = if flipped { COUPLED_SHIFT } else { -COUPLED_SHIFT } * MAGAZINES[kind].shrink;
        self.push();
        self.translate(texels([0.0, 0.0, across]));
        self.top_round(models, kind);
        self.pop();
    }

    /// A model point (texels) in view space, under the pose as it is now.
    fn at(&self, p: [f32; 3]) -> [f32; 3] {
        self.m.point(texels(p))
    }

    /// An arm from the shoulder to `hand`: the player's own (their skin on vanilla's arm and sleeve) once it is
    /// loaded, or the gloved one.
    fn arm(&mut self, models: &Models, hand: [f32; 3], shoulder: [f32; 3]) {
        let right = shoulder[0] > 0.0;
        let d = [shoulder[0] - hand[0], shoulder[1] - hand[1], shoulder[2] - hand[2]];
        let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-6);
        let (yaw, tilt) = anim::aim_y_along(d);
        self.push();
        self.translate([hand[0] - d[0] / n * 0.02, hand[1] - d[1] / n * 0.02, hand[2] - d[2] / n * 0.02]);
        self.rotate(Y, yaw);
        self.rotate(X, tilt);
        self.scale(ARM_K);
        self.arm_body(models, right);
        // A hand far out: the arm goes on to its shoulder (out of the view) instead of ending in the air, a second,
        // a hair thinner length starting inside the first (its hand hidden there).
        let reach = (n + 0.02) / (ARM_TEXELS * ARM_K / 16.0);
        if reach > 1.0 {
            self.translate(texels([0.0, ARM_TEXELS * 0.5, 0.0]));
            self.scale3([0.97, reach - 0.5, 0.97]);
            self.arm_body(models, right);
        }
        self.pop();
    }

    /// The arm itself, its hand here and its shoulder `ARM_TEXELS` up +y (arm model texels).
    fn arm_body(&mut self, models: &Models, right: bool) {
        self.push();
        match crate::skin::arms() {
            Some(arms) => {
                // Vanilla's arm hangs from its shoulder (texel 0) down to its hand (12 lower, +y in a model's own
                // frame): turned end over end so the hand is here and the shoulder up the rig's +y, stretched to
                // the gloved arm's 22 texels, and centred across as the glove is.
                let (part, across) = match (right, arms.slim) {
                    (true, false) => (&arms.right, 1.0),
                    (true, true) => (&arms.right, 0.5),
                    (false, false) => (&arms.left, -1.0),
                    (false, true) => (&arms.left, -0.5),
                };
                self.scale3([1.0, ARM_TEXELS / 12.0, 1.0]);
                self.rotate(X, 180.0);
                self.translate(texels([across, -10.0, 0.0]));
                let _ = self.d.model_part(part, crate::skin::TEXTURE, 0xFF_FFFF);
                // The sleeves and gloves worn (gear), on the arm part at its pivot.
                self.push();
                self.translate(texels([part.x, part.y, part.z]));
                crate::gear_render::first_person_arm(&mut *self.d, right, arms.slim);
                self.pop();
            }
            None => self.model(models.arm),
        }
        self.pop();
    }
}

// ------------------------------------------------------------------------------------------------ the gun

/// What a frame needs of the client's state.
struct View {
    /// The body's effect on the gun (as a track's offset).
    motion: [f32; 6],
    /// Put away (0 held, 1 gone below the view): the game lowering the gun after a switch to another item.
    lower: f32,
    now: f32,
    partial: f32,
    gun: usize,
    state: GunState,
    /// The magazine a reload puts in, and whether it goes in flipped over (a coupled one's other half in the well).
    new_mag: usize,
    new_flipped: bool,
    aim: f32,
    sprint: f32,
    trigger: f32,
    equip_at: f32,
    shots: Vec<Shot>,
    reload: Option<(ReloadKind, f32)>,
    inspect: Option<f32>,
    /// When the fire selector was last worked.
    selector: Option<f32>,
    /// Something put on or taken off in the inventory: where, on or off, since when, the magazine that was in.
    attach: Option<(crate::Place, bool, f32, usize)>,
    check: Option<f32>,
    casings: Vec<Casing>,
    kit: Kit,
    /// The laser on, and how far its dot is; the world's field of view.
    laser_on: bool,
    laser_dist: Option<f32>,
    fov: f32,
    /// A revolver's cylinder swung out, 0 (shut) to 1 (out); its turn (degrees); the left hand loading it.
    cylinder_out: f32,
    cyl_turn: f32,
    cyl_load: Option<LoadAnim>,
    cyl_end: Option<LoadEnd>,
}

pub fn render_hand(_host: &dyn ClientHost, event: &mut RenderHandEvent<'_, '_>) -> Flow {
    let Some(models) = models() else { return Flow::Continue };
    let partial = event.render.partial;
    let main = event.render.hand == Hand::Main;
    // Rounds going into a magazine from the inventory: the hands load it, whatever they held put away meanwhile.
    let inventory = client(|c| {
        c.inv_load.map(|l| MagView {
            now: c.tick as f32 + partial,
            mag: l.mag,
            rounds: l.rounds,
            // Loading fills a coupled magazine's front half first.
            front: l.rounds.min(data::feed_capacity(l.mag)),
            bump: l.bump,
            // The magazine comes up into the hands, unless it is the one already in them.
            equip: if c.held.as_ref().is_some_and(|h| h.slot == l.slot) { c.equip_at } else { l.since },
            anim: Some(l.anim),
            end: None,
        })
    });
    if let Some(view) = inventory {
        if main {
            draw_magazine(event.draw, &models, &view);
        }
        event.cancelled = true;
        return Flow::Cancel;
    }
    let held = client(|c| c.held.as_ref().map(|h| h.what.clone()));
    match held {
        // Just switched away: the game still lowers the old stack for a moment; a gun's or a magazine's item model
        // there is only its flat inventory picture (a small sprite by the crosshair). Not drawn: the new item rises.
        // Just switched away: the game lowers the old stack before the new one rises. A gun goes down out of the
        // view (drawn as it was held); a magazine's item model there would only be its flat picture: not drawn.
        None if event.render.stack.is_some_and(|s| crate::gun_index(s).is_some() || crate::magazine_index(s).is_some()) => {
            if main
                && let Some(stack) = event.render.stack
                && let Some(gun) = crate::gun_index(stack)
            {
                let lower = smooth(event.render.equip.clamp(0.0, 1.0));
                let view = gun_view(gun, data::gun_state(stack), data::kit(stack), partial, lower);
                let _ = draw_gun(event.draw, &models, &view);
            }
            event.cancelled = true;
            Flow::Cancel
        }
        None => Flow::Continue,
        // The off hand is busy with the gun (or the magazine).
        Some(_) if !main => {
            event.cancelled = true;
            Flow::Cancel
        }
        // At a scope's eyepiece the screen is the scope's view: no gun in the way.
        Some(What::Gun(..)) if client(|c| c.scoped().is_some()) => {
            event.cancelled = true;
            Flow::Cancel
        }
        Some(What::Gun(gun, state)) => {
            let kit = client(|c| c.held.as_ref().map(|h| data::kit(&h.stack)).unwrap_or_default());
            let view = gun_view(gun, state, kit, partial, 0.0);
            let placed = draw_gun(event.draw, &models, &view);
            if !placed.is_empty() {
                client(|c| {
                    for (at, from) in placed {
                        if let Some(cs) = c.casings.iter_mut().find(|cs| cs.at == at && cs.from.is_none()) {
                            cs.from = Some(from);
                        }
                    }
                });
            }
            event.cancelled = true;
            Flow::Cancel
        }
        Some(What::Mag(mag, rounds)) => {
            let view = client(|c| MagView {
                now: c.tick as f32 + partial,
                mag,
                rounds,
                front: c.held.as_ref().map_or(rounds, |h| data::mag_front(&h.stack, mag)),
                bump: c.load_bump,
                equip: c.equip_at,
                anim: c.load_anim,
                end: c.load_end,
            });
            draw_magazine(event.draw, &models, &view);
            event.cancelled = true;
            Flow::Cancel
        }
    }
}

/// What a frame needs to draw gun `gun` in the hand (`lower`: how far it is put away).
fn gun_view(gun: usize, state: GunState, kit: data::Kit, partial: f32, lower: f32) -> View {
    client(|c| View {
                lower,
                kit,
                laser_on: !c.laser_off,
                laser_dist: c.laser_dist,
                fov: c.fov,
                now: c.tick as f32 + partial,
                partial,
                gun,
                state,
                new_mag: c.reload_mag.or(c.next_mag).unwrap_or(state.kind),
                new_flipped: c.reload_flip && !state.flipped,
                aim: smooth(lerp(c.aim_prev, c.aim, partial)),
                sprint: smooth(lerp(c.sprint_prev, c.sprint, partial)),
                trigger: lerp(c.trigger_prev, c.trigger, partial),
                equip_at: c.equip_at,
                shots: c.shots.clone(),
                reload: c.reload,
                inspect: c.inspect,
                selector: c.mode_note.map(|(at, _)| at),
                attach: c.attach,
                check: c.check,
                casings: c.casings.clone(),
                cylinder_out: c.cylinder_out(partial),
                cyl_turn: c.cylinder_turn(partial),
                cyl_load: c.cyl_load,
                cyl_end: c.cyl_end,
                motion: anim::motion_offset(&c.motion_prev, &c.motion, partial, smooth(lerp(c.aim_prev, c.aim, partial)), smooth(lerp(c.sprint_prev, c.sprint, partial)), if crate::client::view_bob() { 0.3 } else { 1.0 }),
            })
}

/// Draws the gun and returns the casings it placed (their shot's time, where and how fast they leave).
fn draw_gun(d: &mut dyn BlockEntityDrawContext, models: &Models, v: &View) -> Vec<(f32, ([f32; 3], [f32; 3]))> {
    let now = v.now;
    let _ = v.partial;
    let g = GUNS[v.gun];
    let p = g.points;
    let pose = pose_of(v.gun);
    let gm = models.guns[v.gun];
    let revolver = g.action == Action::Revolver;
    // A bullpup's magazine is behind its grip.
    let bullpup = g.rifle && g.points.mag_base[0] < g.points.grip[0];
    let ads = if v.kit.has_optic() { pose.ads_optic_pos } else { pose.ads_pos };
    let mut pos = lerp3(pose.hip_pos, ads, v.aim);
    let mut rot = lerp3(pose.hip_rot, pose.ads_rot, v.aim);
    pos = add3(pos, anim::scale3(pose.sprint_pos, v.sprint));
    rot = add3(rot, anim::scale3(pose.sprint_rot, v.sprint));
    // Put away: down out of the view, the muzzle dipping as it goes.
    if v.lower > 0.0 {
        pos = add3(pos, [0.04 * v.lower, -0.42 * v.lower, 0.06 * v.lower]);
        rot = add3(rot, [0.0, -28.0 * v.lower, 10.0 * v.lower]);
    }
    // Breathing, less when aimed.
    let calm = 1.0 - 0.75 * v.aim;
    pos[1] += (now * 0.075).sin() * 0.0018 * calm;
    pos[0] += (now * 0.037).sin() * 0.0010 * calm;
    rot[2] += (now * 0.045).sin() * 0.5 * calm;

    // Raised to the eye (or lowered from it) the gun comes up in a small arc, dipping and canting on the way.
    let arc = 4.0 * v.aim * (1.0 - v.aim);
    pos[1] -= 0.007 * arc;
    rot[2] -= 3.5 * arc;
    rot[1] -= 1.2 * arc;
    let mut offset = |k: [f32; 6]| {
        pos = add3(pos, [k[0], k[1], k[2]]);
        rot = add3(rot, [k[3], k[4], k[5]]);
    };
    // The body: the stride, the lag behind the look, a lean, a jump.
    offset(v.motion);
    let since_equip = now - v.equip_at;
    if since_equip < 8.0 {
        offset(anim::track(since_equip, pose.equip));
    }
    // A round put into the chamber by hand in the inventory is pressed in as a loose one is; one taken out, the
    // slide racked back.
    let attach_any = v.attach.map(|(place, on, at, kind)| (place, on, now - at, kind));
    let by_hand = match attach_any {
        Some((crate::Place::Chamber, on, t, _)) => {
            let kind = if on { ReloadKind::Single } else { ReloadKind::Rack };
            (t < kind.length(g) as f32).then_some((kind, t))
        }
        _ => None,
    };
    let attach = attach_any.filter(|a| a.2 < anim::ATTACH_LENGTH);
    let reload = v.reload.map(|(kind, start)| (kind, now - start)).or(by_hand);
    if let Some((kind, t)) = reload {
        let keys = match kind {
            ReloadKind::Tactical => pose.reload_tactical,
            ReloadKind::Empty => pose.reload_empty,
            ReloadKind::Rack => pose.rack,
            ReloadKind::Single => pose.single,
        };
        let k = anim::track(t, keys);
        offset(k);
        if bullpup && matches!(kind, ReloadKind::Tactical | ReloadKind::Empty) {
            offset(anim::bullpup_lift(k));
        }
    }
    if let Some(start) = v.inspect {
        offset(anim::track(now - start, pose.inspect));
    }
    // Brought out where it can be seen behind the inventory (a round pressed in for as long as that takes).
    if let Some((_, _, t, _)) = attach_any.filter(|a| a.0 != crate::Place::Chamber || by_hand.is_some()) {
        let len = by_hand.map_or(anim::ATTACH_LENGTH, |(k, _)| k.length(g) as f32);
        let t = if t > len - 6.0 { anim::ATTACH_LENGTH - (len - t) } else { t.min(17.0) };
        offset(anim::track(t, anim::ATTACH));
    }
    if let Some(t) = v.selector.map(|at| now - at).filter(|t| (0.0..anim::SELECTOR_LENGTH).contains(t)) {
        offset(anim::track(t, anim::SELECTOR));
    }
    // (A break action is checked by breaking it open to look into its chambers: no magazine to tip toward the eye,
    // and its hand stays on the forend.)
    let check = v.check.map(|start| now - start).filter(|_| g.action != Action::Break);
    if let Some(t) = check {
        let k = anim::track(t, pose.check);
        offset(k);
        if bullpup {
            offset(anim::bullpup_lift(k));
        }
    }
    // A revolver being loaded is tipped up and rolled over, its cylinder out to the left, toward the eye; a break
    // action is held a little up, its open breech toward the eye.
    if v.cylinder_out > 0.0 {
        let k = smooth(v.cylinder_out);
        let o: [f32; 6] = match g.action {
            // A break action: lowered and held out, rolled a little, the open chambers below the eye.
            Action::Break => [0.0, -0.015, -0.07, -6.0, 6.0, 14.0],
            Action::Revolver => [-0.02, 0.03, 0.05, -6.0, 16.0, 28.0],
            // A tube magazine: canted over, its loading port under the receiver turned to the left hand.
            // A tube: canted over, its loading port under the receiver turned to the left hand; the first shell into
            // an empty one goes in at the ejection port, the gun turned a little to show its right side (and eased
            // back over as the next shell comes).
            Action::Pump => {
                let tube = [0.05, 0.035, -0.05, 0.0, 14.0, -32.0];
                let port = [0.04, 0.03, -0.05, 0.0, 6.0, -6.0];
                let w = port_weight(g, v);
                std::array::from_fn(|i| tube[i] + (port[i] - tube[i]) * w)
            }
            // A fixed magazine loaded through the top of the open action: rolled to show it, muzzle up a little.
            _ => [0.0, 0.025, -0.04, -6.0, 10.0, 24.0],
        };
        offset(o.map(|x| x * k));
    }

    // The shots: kick, slide (a rifle's bolt), flash.
    let mut slide: f32 = if v.state.locked { 1.0 } else { 0.0 };
    let mut flash: Option<f32> = None;
    // Aimed, the shoulder takes it; a heavier round kicks harder and the gun comes back a little slower.
    let power = anim::kick_of(g.rifle, g.damage, g.pellets);
    let kick = if v.aim > 0.5 { 0.55 } else { 1.0 } * power;
    let slow = 0.85 + 0.15 * power;
    let [back, up, flip] = pose.recoil;
    for s in &v.shots {
        let dt = now - s.at;
        let k = anim::recoil(dt / slow) * kick;
        pos[2] += back * k;
        pos[1] += up * k;
        rot[1] += flip * k;
        rot[0] += s.yaw * k;
        rot[2] += s.roll * k;
        // (A bolt or pump gun's bolt stays shut through the shot: it is worked by hand after.)
        if !g.action.manual() {
            slide = slide.max(anim::slide_cycle(dt, s.locks));
        }
        if (0.0..1.0).contains(&dt) {
            flash = Some(s.roll * 47.0);
        }
    }
    match reload {
        Some((ReloadKind::Empty, t)) => slide = anim::slide_empty_reload(t, pose.slide_drop),
        Some((ReloadKind::Rack, t)) => slide = slide.max(anim::slide_pulled(t, anim::RACK_RELEASE)),
        Some((ReloadKind::Single, t)) => slide = slide.max(anim::slide_single(t)),
        _ => {}
    }
    // A rifle's charging handle, drawn back by hand to rack it (the bolt with it), or to lock the bolt back for a
    // single round (the handle goes home, the bolt stays).
    let mut charge = match reload {
        // (A bolt action's handle is its bolt: loading one round it stays back until the round is in.)
        Some((ReloadKind::Single, t)) if gm.charge.is_some() && g.action == Action::Bolt => {
            anim::slide_pulled(t, anim::SINGLE_RELEASE)
        }
        Some((ReloadKind::Rack | ReloadKind::Single, t)) if gm.charge.is_some() => {
            anim::slide_pulled(t, anim::RACK_RELEASE)
        }
        _ => 0.0,
    };
    // An empty pump gun's first shell goes in through the ejection port, straight into the chamber: the action is
    // opened (forend and bolt back) while the hand lays it in, and snaps shut on it.
    let port_first = port_loading(g, v);
    if let Some(t) = port_first {
        let open = smooth((t / 0.22).min(1.0));
        slide = slide.max(open);
        charge = charge.max(open);
    }
    // A handle on the bolt carrier goes back with it, shot by shot.
    if p.charge_reciprocates && p.charge_travel > 0.0 {
        charge = charge.max((slide * p.slide_travel / p.charge_travel).min(1.0));
    }

    // A revolver's and a break action's have none; a bolt stays shut through the shot, until it is worked.
    if revolver || g.action == Action::Break {
        slide = 0.0;
    }
    // With a red dot, it is its window that is held on the eye's line.
    // A rifle sold with its scope and no iron sights (the AWM), without it, is looked along where the scope's eye
    // line would be: over the rail, not from behind the stock.
    let bare_eye = (v.kit.optic().is_none() && !g.default_optic.is_empty())
        .then(|| crate::guns::OPTICS.iter().find(|o| o.item == g.default_optic))
        .flatten()
        .map(|o| add3(o.eye, p.optic));
    let mut anchor = match (v.kit.optic(), bare_eye) {
        (Some(o), _) => add3(o.eye, p.optic),
        (None, Some(eye)) => eye,
        (None, None) => p.sight,
    };
    // Every gun is held by its grip, as the one its poses were made with: one whose sight sits further forward
    // (an AK's rear sight, a hunting rifle's on its barrel) goes out further, instead of its stock into the head.
    anchor[0] -= hold_shift(v.gun, v.kit.optic().is_some() || bare_eye.is_some());
    let _ = OPTIC_DOT;
    let mut rig = Rig { d, m: M4::IDENTITY, saved: Vec::new() };
    rig.push();
    gun_frame(&mut rig, pos, rot, anchor);

    rig.part(gm.frame, g.shrink);
    // A part going on or coming off: how far from home it is, and so whether to draw one the kit no longer has.
    let moving = |place: crate::Place| attach.filter(|a| a.0 == place).map(|(_, on, t, _)| (on, anim::attach_away(t, on)));
    let shown = |place: crate::Place, has: bool| has || moving(place).is_some_and(|(on, d)| !on && d < 1.0);
    let away = |place: crate::Place| moving(place).map_or(0.0, |(_, d)| d);
    // Where the left hand goes for it (the part as it moves).
    let mut hand_to: Option<[f32; 3]> = None;
    // An AK's rail place: its side-rail adapter (the gun's riser model), slid on from the left.
    if g.adapter && shown(crate::Place::Rail, v.kit.laser) && let Some(riser) = gm.riser {
        rig.push();
        let d = away(crate::Place::Rail);
        rig.translate(texels([0.0, 0.0, -6.0 * d]));
        if moving(crate::Place::Rail).is_some() {
            hand_to = Some(rig.at(add3(p.optic, [0.0, -2.0, -4.0])));
        }
        rig.part(riser, g.shrink);
        rig.pop();
    } else if !g.adapter && shown(crate::Place::Rail, v.kit.laser) {
        rig.push();
        let d = away(crate::Place::Rail);
        rig.translate(texels(add3(p.laser, [0.0, -5.0 * d, 0.0])));
        if moving(crate::Place::Rail).is_some() {
            hand_to = Some(rig.at([0.0; 3]));
        }
        rig.model(models.laser);
        if v.laser_on {
            lit(&mut rig, models.laser_glow);
        }
        rig.pop();
    }
    // The optic drawn: the one fitted, or the one coming off.
    let optic_drawn: Option<usize> = v.kit.optic_index().or(match attach {
        Some((crate::Place::Optic, false, _, k)) if k > 0 => Some(k - 1),
        _ => None,
    });
    // An optic on a fixed rail (not the slide) stays put when the slide runs; on a rifle a red dot or a scope sits on
    // its riser, level with the iron sights (the M4A1's own BUIS and carry handle on its rail), and the rear sight is
    // folded flat under it.
    // A break action's scope bases and rear sight sit on its barrels: they tip down with them.
    rig.push();
    if gm.broken.is_some() {
        rig.rotate_about(Z, -BREAK_ANGLE * smooth(v.cylinder_out), texels(p.crane));
    }
    if let Some(i) = optic_drawn.filter(|_| !p.optic_on_slide) {
        let o = &crate::guns::OPTICS[i];
        if o.riser && !g.adapter && let Some(riser) = gm.riser {
            rig.part(riser, g.shrink);
        }
        rig.push();
        let d = away(crate::Place::Optic);
        rig.translate(texels(add3(p.optic, [0.0, 6.0 * d, 0.0])));
        if moving(crate::Place::Optic).is_some() {
            hand_to = Some(rig.at(add3(o.eye, [0.0, -4.0, 0.0])));
        }
        draw_optic(&mut rig, models, i);
        rig.pop();
    }
    if let Some(rear) = gm.rear {
        rig.push();
        if v.kit.has_optic() {
            rig.rotate_about(Z, -90.0, texels(p.rear_hinge));
        }
        rig.part(rear, g.shrink);
        rig.pop();
    }
    rig.pop();
    rig.push();
    rig.rotate_about(Z, -14.0 * v.trigger, texels(p.trigger_pivot));
    rig.part(gm.trigger, g.shrink);
    rig.pop();
    rig.push();
    rig.translate(texels([-(slide * p.slide_travel).min(1.0) * p.barrel_travel, 0.0, 0.0]));
    if let Some(barrel) = gm.barrel {
        rig.part(barrel, g.shrink);
    }
    if shown(crate::Place::Muzzle, v.kit.muzzle) {
        rig.push();
        // Screwed on (or off): it comes along the bore, turning.
        let d = away(crate::Place::Muzzle);
        rig.translate(texels(add3(p.muzzle, [7.0 * d, 0.0, 0.0])));
        rig.rotate(X, -540.0 * d);
        if moving(crate::Place::Muzzle).is_some() {
            hand_to = Some(rig.at([3.0, 0.0, 0.0]));
        }
        if g.rifle {
            // The rifles' own, a little larger on a 7.62 (its muzzle_scale against the M4A1's 1.25).
            rig.scale(p.muzzle_scale / 1.25);
            let model = if g.eastern { models.east_suppressor } else { models.rifle_suppressor };
            rig.part(model, crate::guns::RIFLE_SUPPRESSOR_SHRINK);
        } else {
            rig.scale(p.muzzle_scale);
            rig.model(models.suppressor);
        }
        rig.pop();
    }
    rig.pop();
    if let Some(slide_model) = gm.slide {
        rig.push();
        rig.translate(texels([-p.slide_travel * slide, 0.0, 0.0]));
        rig.part(slide_model, g.shrink);
        if let Some(i) = optic_drawn.filter(|_| p.optic_on_slide) {
            let d = away(crate::Place::Optic);
            rig.translate(texels(add3(p.optic, [0.0, 6.0 * d, 0.0])));
            if moving(crate::Place::Optic).is_some() {
                hand_to = Some(rig.at([0.0, 2.0, 0.0]));
            }
            draw_optic(&mut rig, models, i);
        }
        rig.pop();
    }
    if let Some(handle) = gm.charge {
        rig.push();
        rig.translate(texels([-p.charge_travel * charge, 0.0, 0.0]));
        rig.part(handle, g.shrink);
        rig.pop();
    }
    if let Some(barrels) = gm.broken {
        // Broken open: the barrels turn down about the hinge, muzzles first, their breech rising out of the action.
        rig.push();
        rig.rotate_about(Z, -BREAK_ANGLE * smooth(v.cylinder_out), texels(p.crane));
        rig.part(barrels, g.shrink);
        // Open, the rounds loaded show in their chambers, their bases flush with the breech.
        if v.cylinder_out > 0.02 {
            for k in 0..data::internal_rounds(g, v.state).min(g.cylinder.max(1)) {
                rig.push();
                rig.translate(texels(break_seat(g, k)));
                draw_round(&mut rig, gm, &g.cartridge, true);
                rig.pop();
            }
        }
        rig.pop();
    }
    if revolver {
        // A round being taken out is in the hand, no longer in its chamber.
        let pulling = v.cyl_load.is_some_and(|a| {
            a.unload && now - a.origin >= 0.3 * Client::cylinder_load_length(true)
        });
        draw_cylinder(&mut rig, &gm, g, v, pulling);
    }

    // The magazines: the one in the gun, or on a reload the old one falling and the new one coming.
    let support = rig.at(p.support);
    let grip = rig.at(p.grip);
    let on_slide = rig.at([p.slide_hold[0] - p.slide_travel * slide, p.slide_hold[1], p.slide_hold[2]]);
    let on_handle = rig.at([p.charge_hold[0] - p.charge_travel * charge, p.charge_hold[1], p.charge_hold[2]]);
    let catch = rig.at(p.bolt_catch);
    let mut left = support;
    let mut right = grip;
    // (A revolver's rounds are in its cylinder: it has no magazine to draw.)
    // (Nor has a gun loaded straight in: a fixed magazine, a break action's barrels.)
    let mag_in = v.state.mag.filter(|_| g.cylinder == 0);
    let loaded = mag_in.is_some_and(|n| n > 0);
    let magazine_change =
        reload.filter(|(k, _)| matches!(k, ReloadKind::Tactical | ReloadKind::Empty) && g.cylinder == 0);
    // Racking, a pistol's left hand works the slide (a rifle's right hand its charging handle); loading one round,
    // the left hand fetches the round and presses it in, and lets the slide (or the bolt) go.
    let mut loose_round = None;
    // The loose round's path was laid out for the Glock 19's port: moved to this gun's.
    let to_port = sub(p.port, GLOCK_PORT);
    match reload {
        Some((ReloadKind::Rack, t)) if pose.rack_right => {
            right = anim::rack_hand(t, anim::RACK_RELEASE, grip, on_handle);
        }
        Some((ReloadKind::Rack, t)) => left = anim::rack_hand(t, anim::RACK_RELEASE, support, on_slide),
        Some((ReloadKind::Single, t)) => {
            // A bolt action: the right hand draws the bolt back and holds it there while the left lays the round
            // in, then runs it home (no bolt catch for the left to press).
            let bolt = g.action == Action::Bolt;
            let (pull, release) = if bolt {
                (None, support)
            } else if pose.rack_right {
                (None, catch)
            } else {
                (Some(on_slide), on_slide)
            };
            // (A pump's handle is its forend: the right hand stays on the grip.)
            if pose.rack_right && g.action != Action::Pump {
                let let_go = if bolt { anim::SINGLE_RELEASE } else { anim::RACK_RELEASE };
                right = anim::rack_hand(t, let_go, grip, on_handle);
            }
            let m = rig.m;
            let (hand, round) =
                anim::single_hand(t, support, pull, release, |q| m.point(texels(add3(q, to_port))));
            left = hand;
            loose_round = round;
        }
        _ => {}
    }
    match magazine_change {
        Some((kind, t)) => {
            if mag_in.is_some()
                && let Some(drop) = anim::old_mag_drop(t, pose)
            {
                rig.push();
                rig.translate(texels(anim::scale3(p.mag_down, drop)));
                rig.magazine_as(models, v.state.kind, v.state.flipped);
                rig.pop();
            }
            let mut base = None;
            if let Some([down, side]) = anim::new_mag(t, pose) {
                rig.push();
                rig.translate(texels(add3(anim::scale3(p.mag_down, down), [0.0, 0.0, side])));
                rig.magazine_as(models, v.new_mag, v.new_flipped);
                rig.top_round(models, v.new_mag);
                base = Some(rig.at(mag_base(&p, v.new_mag)));
                rig.pop();
            }
            // The hand fetches the new magazine from a pouch, or (a rifle's) from where it first shows, below.
            let pouch = pose.pouch.unwrap_or_else(|| {
                let [down, side] = anim::new_mag_start(pose);
                rig.at(add3(mag_base(&p, v.new_mag), add3(anim::scale3(p.mag_down, down), [0.0, 0.0, side])))
            });
            left = anim::left_hand(t, pose, kind == ReloadKind::Empty, support, pouch, base, catch);
        }
        None => {
            // A magazine put in or taken out by hand in the inventory: pushed up into the well, or drawn out of it.
            let by_hand_mag = attach.filter(|a| a.0 == crate::Place::Magazine).map(|(_, on, t, kind)| (on, anim::attach_away(t, on), kind));
            if let Some((false, d, kind)) = by_hand_mag.filter(|(on, d, _)| !on && *d < 1.0) {
                rig.push();
                rig.translate(texels(anim::scale3(p.mag_down, 10.0 * d)));
                rig.magazine_as(models, kind, false);
                left = lerp3(support, rig.at(mag_base(&p, kind)), anim::attach_hand(attach.map_or(0.0, |a| a.2)));
                rig.pop();
            }
            if mag_in.is_some() {
                // On a check the magazine is eased out and back, the left hand under it.
                let mut out = check.map(|t| anim::check_mag(t, pose)).unwrap_or(0.0);
                if let Some((true, d, _)) = by_hand_mag {
                    out += 10.0 * d;
                }
                rig.push();
                rig.translate(texels(anim::scale3(p.mag_down, out)));
                rig.magazine_as(models, v.state.kind, v.state.flipped);
                if loaded {
                    rig.top_round(models, v.state.kind);
                }
                if MAGAZINES[v.state.kind].coupled && v.state.other > 0 {
                    rig.other_half_round(models, v.state.kind, v.state.flipped);
                }
                let base = rig.at(mag_base(&p, v.state.kind));
                rig.pop();
                if let Some(t) = check {
                    left = anim::check_hand(t, support, base);
                } else if let Some((true, _, _)) = by_hand_mag {
                    left = lerp3(support, base, anim::attach_hand(attach.map_or(0.0, |a| a.2)));
                }
            } else if let Some(t) = check {
                left = anim::check_hand(t, support, rig.at(p.mag_base));
            }
        }
    }

    // A pump's left hand holds its forend, and works it (the right stays on the grip).
    if g.action == Action::Pump && reload.is_none_or(|(k, _)| k == ReloadKind::Rack) {
        left = on_handle;
        if reload.is_some() {
            right = grip;
        }
    }

    // A revolver being loaded: the left hand fetches each round and pushes it into the chamber at the top of the
    // swung-out cylinder (unloading, it pulls the top round out and lets it drop).
    let mut cyl_round: Moving = None;
    if revolver {
        rig.push();
        rig.rotate_about(X, -95.0 * smooth(v.cylinder_out), texels(p.crane));
        let cm = rig.m;
        rig.pop();
        let view = move |q: [f32; 3]| cm.point(texels(q));
        let top = [p.cylinder[0] + CYL_REAR, p.muzzle[1], p.cylinder[2]];
        if let Some(a) = v.cyl_load {
            let len = Client::cylinder_load_length(a.unload);
            let t = (now - a.origin).clamp(0.0, len);
            (left, cyl_round) = cylinder_cycle(t, len, a.first, a.unload, support, top, [-CYL_BEHIND, 0.0, 0.0], &view, anim::POUCH);
        } else if let Some(e) = v.cyl_end
            && now - e.at < 5.0
        {
            let len = Client::cylinder_load_length(e.unload);
            let (from, r) = cylinder_cycle(e.phase, len, e.first, e.unload, support, top, [-CYL_BEHIND, 0.0, 0.0], &view, anim::POUCH);
            left = lerp3(from, support, smooth((now - e.at) / 4.0));
            // A round on its way in goes back with the hand.
            if !e.unload {
                cyl_round = r.map(|(c, off)| (c, add3(off, sub(left, from))));
            }
        }
    }

    // A break action, a tube or a fixed magazine loaded round by round: the left hand fetches each round and pushes
    // it in where it goes (a break action's next empty chamber, under the receiver into the tube, down into the open
    // action), as a revolver's.
    let mut fed: Moving = None;
    let mut fed_broken = false;
    if !revolver && g.cylinder > 0 {
        let inside = data::internal_rounds(g, v.state);
        let (top, approach) = match g.action {
            // A break action: pushed all the way into the next empty chamber, from behind and above it.
            Action::Break => (break_seat(g, inside), [-(g.cartridge.length + 3.0), 6.0, 0.0]),
            // The first into an empty pump gun: in sideways through the open ejection port (from the right).
            Action::Pump if port_first.is_some() || v.cyl_end.is_some_and(|e| e.first && !e.unload && v.state.chamber && inside == 1) => {
                ([p.port[0] + 1.0, p.port[1], 0.0], [0.0, 2.0, 9.0])
            }
            Action::Pump => ([p.port[0] + 4.0, p.mag_base[1] - 3.0, 0.0], [-4.0, -8.0, 0.0]),
            _ => ([p.port[0], p.port[1] - 2.0, 0.0], [0.0, 8.0, 0.0]),
        };
        fed_broken = g.action == Action::Break;
        rig.push();
        if fed_broken {
            rig.rotate_about(Z, -BREAK_ANGLE * smooth(v.cylinder_out), texels(p.crane));
        }
        let fm = rig.m;
        rig.pop();
        let view = move |q: [f32; 3]| fm.point(texels(q));
        // A pump gun's shells come from close by (a belt or a side saddle just under the gun), quickly, one after
        // another: the hand doesn't go all the way down to a pouch for each.
        let pouch = if g.action == Action::Pump { add3(view(top), [0.03, -0.13, 0.07]) } else { anim::POUCH };
        if let Some(a) = v.cyl_load {
            let len = Client::cylinder_load_length(a.unload);
            let t = (now - a.origin).clamp(0.0, len);
            (left, fed) = cylinder_cycle(t, len, a.first, a.unload, support, top, approach, &view, pouch);
        } else if let Some(e) = v.cyl_end
            && now - e.at < 5.0
        {
            let len = Client::cylinder_load_length(e.unload);
            let (from, r) = cylinder_cycle(e.phase, len, e.first, e.unload, support, top, approach, &view, pouch);
            left = lerp3(from, support, smooth((now - e.at) / 4.0));
            if !e.unload {
                fed = r.map(|(c, off)| (c, add3(off, sub(left, from))));
            }
        }
    }

    // The flash (past a rifle's birdcage): turned a little differently each shot, lit by itself. A suppressor
    // keeps it in.
    let port = rig.at(p.port);
    let port_ahead = rig.at([p.port[0], p.port[1], p.port[2] + 4.0]);
    let port_up = rig.at([p.port[0], p.port[1] + 4.0, p.port[2]]);
    if let Some(turn) = flash.filter(|_| !v.kit.muzzle) {
        let light = rig.d.light();
        rig.push();
        rig.translate(texels(add3(p.muzzle, [p.flash_ahead, 0.0, 0.0])));
        rig.rotate(X, turn);
        rig.scale(p.flash_scale);
        rig.d.set_light(FULL_BRIGHT);
        rig.model(models.flash);
        rig.d.set_light(light);
        rig.pop();
    }
    rig.pop();

    // The loose round, where the gun's frame has it, carried by the hand's offset.
    let cartridge = g.cartridge;
    if let Some((at, off)) = loose_round {
        rig.push();
        rig.translate(off);
        gun_frame(&mut rig, pos, rot, anchor);
        rig.translate(texels(add3(at, to_port)));
        draw_round(&mut rig, gm, &cartridge, true);
        rig.pop();
    }

    // The round (or shell) the left hand feeds in, in the gun's frame (a break action's, in its broken barrels').
    if let Some((c, off)) = fed {
        rig.push();
        rig.translate(off);
        gun_frame(&mut rig, pos, rot, anchor);
        if fed_broken {
            rig.rotate_about(Z, -BREAK_ANGLE * smooth(v.cylinder_out), texels(p.crane));
        }
        rig.translate(texels(c));
        draw_round(&mut rig, gm, &cartridge, true);
        rig.pop();
    }

    // The revolver's round in the left hand, in the swung-out cylinder's frame.
    if let Some((c, off)) = cyl_round {
        rig.push();
        rig.translate(off);
        gun_frame(&mut rig, pos, rot, anchor);
        rig.rotate_about(X, -95.0 * smooth(v.cylinder_out), texels(p.crane));
        rig.translate(texels(c));
        rig.scale3(REVOLVER_ROUND);
        rig.translate(texels([0.0, -1.25, -1.25]));
        rig.model(models.round);
        rig.pop();
    }

    if let (Some(to), Some((_, _, t, _))) = (hand_to, attach) {
        left = lerp3(left, to, anim::attach_hand(t));
    }
    // Inspecting a long gun turns it far round: the left hand, on the handguard, slides back along it towards the
    // grip rather than the arm growing past an arm's length.
    // It slides there as the gun turns, and back as it comes home, not in one frame.
    if let Some(start) = v.inspect
        && dist3(left, support) < 1e-3
    {
        let t = now - start;
        let w = smooth((t / 8.0).min((anim::INSPECT_LEN - t) / 8.0).clamp(0.0, 1.0));
        left = lerp3(left, within_reach(left, grip, L_SHOULDER, ARM_TEXELS * ARM_K / 16.0 * 1.25), w);
    }
    rig.arm(models, right, R_SHOULDER);
    rig.arm(models, left, L_SHOULDER);

    // The laser's dot, where it falls: drawn here, in the hand's own view, at the screen point and the size it has
    // in the world (the hand pass has a field of view of its own), two blocks out, past the gun. It follows the
    // gun's kick; while the gun is busy (reloading, looking at it, running) it is off the target and not drawn.
    let steady = reload.is_none() && v.inspect.is_none() && check.is_none() && v.sprint < 0.2 && since_equip > 8.0;
    if let Some(dist) = v.laser_dist.filter(|_| v.kit.laser && !g.adapter && v.laser_on && steady) {
        let (mut yaw, mut pitch) = (0.0f32, 0.0f32);
        for s in &v.shots {
            let k = anim::recoil((now - s.at) / slow) * kick;
            yaw += s.yaw * k;
            pitch += flip * k;
        }
        let world = if v.fov > 1.0 { v.fov } else { 70.0 };
        let k = (HAND_FOV.to_radians() * 0.5).tan() / (world.to_radians() * 0.5).tan();
        let out = 2.0;
        let radius = ((0.012 + 0.0012 * dist) / dist.max(0.5)).max(0.0016) * k * out;
        rig.push();
        rig.translate([-yaw.to_radians().tan() * k * out, pitch.to_radians().tan() * k * out, -out]);
        rig.scale(radius * 2.0 * 16.0);
        lit(&mut rig, models.laser_dot);
        rig.pop();
    }

    // Casings: out of the port to the right and up, falling, turning.
    let mut placed = Vec::new();
    let to_right = norm(sub(port_ahead, port));
    let to_up = norm(sub(port_up, port));
    let [er, eu, eb] = pose.eject;
    for c in &v.casings {
        let dt = now - c.at;
        if dt < 0.0 {
            continue;
        }
        let (from, vel) = match c.from {
            Some(f) => f,
            None => {
                let vel = add3(anim::scale3(to_right, er), add3(anim::scale3(to_up, eu), [0.0, 0.0, eb]));
                placed.push((c.at, (port, vel)));
                (port, vel)
            }
        };
        let p = [from[0] + vel[0] * dt, from[1] + vel[1] * dt - 0.006 * dt * dt, from[2] + vel[2] * dt];
        rig.push();
        rig.translate(p);
        rig.rotate(Y, c.spin[1] * dt);
        rig.rotate(X, c.spin[0] * dt);
        rig.rotate(Z, c.spin[2] * dt);
        rig.scale(K);
        draw_round(&mut rig, gm, &cartridge, c.live);
        rig.pop();
    }
    placed
}

/// How much further forward than the gun its pose was made with (the M4A1, a pistol the Glock 19) gun `gun`'s sight
/// is from its grip, in its texels.
/// With an optic it is the optic's place that counts, so its eyepiece is as far from the eye on every gun.
fn hold_shift(gun: usize, optic: bool) -> f32 {
    let g = GUNS[gun];
    let base = if g.rifle { crate::guns::M4A1.points } else { crate::guns::GLOCK19.points };
    let at = |p: &crate::guns::Points| if optic { p.optic[0] } else { p.sight[0] };
    (at(&g.points) - g.points.grip[0]) - (at(&base) - base.grip[0])
}

/// How gun `gun` is held: as a pistol or as a rifle.
fn pose_of(gun: usize) -> &'static anim::Pose {
    if GUNS[gun].rifle { &anim::RIFLE } else { &anim::PISTOL }
}

/// The gun's frame: its sight (`anchor`: the rear sight, or the red dot's window) at `pos` (view space), turned by
/// `rot` (yaw, pitch, roll), in texels.
fn gun_frame(rig: &mut Rig<'_>, pos: [f32; 3], rot: [f32; 3], anchor: [f32; 3]) {
    rig.translate(pos);
    rig.rotate(Y, rot[0]);
    rig.rotate(X, rot[1]);
    rig.rotate(Z, rot[2]);
    rig.rotate(Y, 90.0);
    rig.scale(K);
    rig.translate(texels([-anchor[0], -anchor[1], -anchor[2]]));
}

/// A revolver's cylinder, hammer and the rounds in its chambers. The cylinder turns a sixth with each shot (counter
/// clockwise seen from the muzzle, as a Colt's); swung out on its crane to the left while it is loaded, its chambers
/// show, the rounds in them.
fn draw_cylinder(rig: &mut Rig<'_>, gm: &GunModels, g: &crate::guns::Gun, v: &View, hide_top: bool) {
    let p = g.points;
    let chambers = g.cylinder.max(1);
    let rounds = data::cylinder_rounds(v.state).min(chambers);
    let step = 360.0 / chambers as f32;
    // Fired (or still empty) chambers since a full load: the cylinder has turned on that many (as the client shows
    // it turning, and spun by hand).
    let spent = chambers - rounds;
    // The hammer: drawn back by the double-action pull, and down.
    if let Some(hammer) = gm.hammer {
        rig.push();
        rig.rotate_about(Z, 32.0 * v.trigger, texels(p.hammer));
        rig.part(hammer, g.shrink);
        rig.pop();
    }
    let Some(cylinder) = gm.cylinder else { return };
    rig.push();
    rig.rotate_about(X, -95.0 * smooth(v.cylinder_out), texels(p.crane));
    rig.rotate_about(X, v.cyl_turn, texels(p.cylinder));
    rig.part(cylinder, g.shrink);
    // The live rounds: from the chamber under the hammer, on round in the order they come up (the top one left out
    // while the hand takes it).
    if let Some(round) = gm.chambered {
        for t in (hide_top as i32)..rounds {
            let j = (chambers - ((spent + t) % chambers)) % chambers;
            rig.push();
            rig.rotate_about(X, step * j as f32, texels(p.cylinder));
            rig.part(round, g.shrink);
            rig.pop();
        }
    }
    rig.pop();
}

/// Where a break action's `k`th round sits loaded (its middle, gun texels): its base at the breech face (just behind
/// `port`), on the bore; a side-by-side's first in the right barrel, the second in the left (one barrel: on the bore);
/// an over-and-under's (its port point halfway down to the lower bore) the first in the upper, the second in the lower.
fn break_seat(g: &crate::guns::Gun, k: i32) -> [f32; 3] {
    let p = g.points;
    let drop = p.muzzle[1] - p.port[1];
    if g.cylinder >= 2 && drop > 1.0 {
        let y = if k % 2 == 0 { p.muzzle[1] } else { p.muzzle[1] - 2.0 * drop };
        return [p.port[0] - 3.0 + g.cartridge.length / 2.0, y, 0.0];
    }
    let z = if g.cylinder >= 2 { if k % 2 == 0 { 3.1 } else { -3.1 } } else { 0.0 };
    // (On the bores' line: the muzzle's height, not the port's.)
    // (Its head where it shows in the chamber's mouth: the side-by-side's chamber mouths lie further back than its
    // port point (closer in, the heads hid in their dark mouths); the single barrel's at it.)
    let back = if g.cylinder >= 2 { 3.0 } else { 0.65 };
    [p.port[0] - back + g.cartridge.length / 2.0, p.muzzle[1], z]
}

/// Behind a round's rear, where the left hand's thumb pushes it (view space).
const LEFT_BY_ROUND: [f32; 3] = [-0.012, -0.022, 0.03];
/// A revolver's chambers' rear face, from the cylinder's middle (texels), and how far behind it a round is brought
/// before it is pushed in.
const CYL_REAR: f32 = -5.35;
const CYL_BEHIND: f32 = 10.0;
/// A revolver's round in the hand: the 9mm's model drawn longer and slimmer, as a .357.
const REVOLVER_ROUND: [f32; 3] = [1.4, 0.75, 0.75];

/// The left hand and the round, `p` ticks into a cycle of `len` loading a round by hand where it goes (`top`: a
/// revolver's top chamber's mouth in the swung-out cylinder's frame, a break action's chamber, a tube's loading port,
/// a fixed magazine's mouth in the open action), coming in from `approach` off it: to the rounds carried, one taken,
/// brought to its way in and pushed home (the server's round goes in as the cycle ends). Unloading: the round drawn
/// back out that way and let drop. `view` takes that frame to view space.
#[allow(clippy::too_many_arguments)]
fn cylinder_cycle(
    p: f32,
    len: f32,
    first: bool,
    unload: bool,
    support: [f32; 3],
    top: [f32; 3],
    approach: [f32; 3],
    view: &dyn Fn([f32; 3]) -> [f32; 3],
    pouch: [f32; 3],
) -> ([f32; 3], Moving) {
    let by = |c: [f32; 3]| add3(view(c), LEFT_BY_ROUND);
    let behind = add3(top, approach);
    if !unload {
        let (back, take, carry) = (0.3 * len, 0.42 * len, 0.75 * len);
        if p < back {
            let from = if first { support } else { by(top) };
            (lerp3(from, pouch, smooth(p / back)), None)
        } else if p < take {
            let dip = (std::f32::consts::PI * (p - back) / (take - back)).sin();
            (add3(pouch, [0.0, -0.025 * dip, 0.01 * dip]), None)
        } else if p < carry {
            let k = smooth((p - take) / (carry - take));
            let to = view(behind);
            let at = lerp3(sub(pouch, LEFT_BY_ROUND), to, k);
            (add3(at, LEFT_BY_ROUND), Some((behind, sub(at, to))))
        } else {
            let c = lerp3(behind, top, smooth((p - carry) / (len - carry)));
            (by(c), Some((c, [0.0; 3])))
        }
    } else {
        let (grab, pulled) = (0.3 * len, 0.7 * len);
        if p < grab {
            let from = if first { support } else { by(behind) };
            (lerp3(from, by(top), smooth(p / grab)), None)
        } else if p < pulled {
            let c = lerp3(top, behind, smooth((p - grab) / (pulled - grab)));
            (by(c), Some((c, [0.0; 3])))
        } else {
            let q = ((p - pulled) / (len - pulled)).min(1.0);
            (by(behind), (q < 1.0).then_some((behind, [0.0, -0.12 * q * q, 0.02 * q])))
        }
    }
}

/// While the first shell of a hold goes into an empty pump gun (through the port): how far through the hand's cycle
/// (0 to 1).
fn port_loading(g: &crate::guns::Gun, v: &View) -> Option<f32> {
    if g.action != Action::Pump || v.state.chamber {
        return None;
    }
    let a = v.cyl_load.filter(|a| a.first && !a.unload)?;
    let len = Client::cylinder_load_length(false);
    Some(((v.now - a.origin) / len).clamp(0.0, 1.0))
}

/// How far a pump gun is turned to its ejection port (1 while the first shell goes in there, easing to 0 over the
/// start of the next shell's cycle).
fn port_weight(g: &crate::guns::Gun, v: &View) -> f32 {
    if let Some(t) = port_loading(g, v) {
        return smooth((t / 0.2).min(1.0));
    }
    let Some(a) = v.cyl_load.filter(|a| !a.unload && !a.first && g.action == Action::Pump) else { return 0.0 };
    let tube = v.state.mag.unwrap_or(0);
    if v.state.chamber && tube == 0 {
        1.0 - smooth(((v.now - a.origin) / 5.0).min(1.0))
    } else {
        0.0
    }
}

/// The hand pass's own field of view (degrees).
const HAND_FOV: f32 = 70.0;

/// A model lit by itself (a reticle, a laser), at full brightness.
/// Optic `i` (in `guns::OPTICS`) where the rig stands: its model at its shrink, its reticle glowing.
fn draw_optic(rig: &mut Rig<'_>, models: &Models, i: usize) {
    let o = &crate::guns::OPTICS[i];
    let (model, glow) = models.optics[i];
    rig.part(model, o.shrink);
    if let Some(g) = glow {
        rig.push();
        rig.translate(texels([8.0; 3]));
        rig.scale(o.shrink);
        rig.translate(texels([-8.0; 3]));
        lit(rig, g);
        rig.pop();
    }
}

fn lit(rig: &mut Rig<'_>, model: ModelRef) {
    let light = rig.d.light();
    rig.d.set_light(FULL_BRIGHT);
    rig.model(model);
    rig.d.set_light(light);
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn norm(a: [f32; 3]) -> [f32; 3] {
    let n = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-6);
    [a[0] / n, a[1] / n, a[2] / n]
}

// ------------------------------------------------------------------------------------------------ a magazine

/// A pistol's magazine, held up to be loaded: its middle and where the left hand holds it (its base), in the gun's
/// texels (it sits as in the grip).
const MAG_CENTER: [f32; 3] = [-11.5, -4.3, 0.0];
const MAG_HELD: [f32; 3] = [-15.5, -15.0, 0.0];
/// Held up in the left hand, its lips turned to the eye.
const MAG_POS: [f32; 3] = [-0.03, -0.05, -0.32];
const MAG_ROT: [f32; 3] = [-20.0, 65.0, -8.0];
/// The right hand at rest, down by the rounds it carries (view space), and where it is beside a round it holds:
/// carrying one (the round in its fingertips), and pressing one in or pushing one out (its thumb on it).
const RIGHT_REST: [f32; 3] = [0.11, -0.17, -0.30];
const HAND_CARRY: [f32; 3] = [0.025, -0.02, 0.015];
const HAND_BY_ROUND: [f32; 3] = [0.05, -0.025, -0.01];
/// The magazine's own frame turns with the grip about this point (gun texels); in it, rounds lie along +x.
const GRIP_ORIGIN: [f32; 3] = [-8.0, 3.5, 0.0];
const GRIP_ANGLE: f32 = -22.5;
/// In the magazine's frame: the top round's middle; a new round started over the lips and pressed home; a round
/// pushed forward out of the lips; and from a round's middle to its rear, where the thumb pushes.
const TOP: [f32; 3] = [-8.5, 4.5, 0.0];
const OUT: [f32; 3] = [-1.0, 4.7, 0.0];
const THUMB: [f32; 3] = [-3.0, 1.3, 0.0];

/// A magazine held up to be loaded, as above: its middle, where the left hand holds it and the way down its well
/// (further for a longer one), its own frame (a pistol's turned with the grip; in it rounds lie along +x), the
/// round's places (top, over, seated, pushed out) and the thumb's on it, how it is held up, and how fast a round
/// pushed out flies on (texels a tick). `follow`: how much of a longer (or shorter) one's reach moves its middle,
/// to keep it framed in the hand.
struct MagGeom {
    center: [f32; 3],
    follow: f32,
    held: [f32; 3],
    down: [f32; 3],
    origin: [f32; 3],
    angle: f32,
    top: [f32; 3],
    out: [f32; 3],
    thumb: [f32; 3],
    pos: [f32; 3],
    rot: [f32; 3],
    fly: f32,
}

const PISTOL_MAG: MagGeom = MagGeom {
    center: MAG_CENTER,
    follow: 0.0,
    held: MAG_HELD,
    down: GRIP_DOWN,
    origin: GRIP_ORIGIN,
    angle: GRIP_ANGLE,
    top: TOP,
    out: OUT,
    thumb: THUMB,
    pos: MAG_POS,
    rot: MAG_ROT,
    fly: 3.0,
};

/// The M4A1's: upright in its well, its 5.56 rounds twice a 9mm's length; held lower and further out.
const RIFLE_MAG: MagGeom = MagGeom {
    center: [0.25, -14.75, 0.0],
    follow: 0.5,
    held: [0.25, -32.25, 0.0],
    down: [0.0, -1.0, 0.0],
    origin: [0.0; 3],
    angle: 0.0,
    top: [-2.33, 6.63, 0.0],
    out: [8.0, 7.2, 0.0],
    thumb: [-6.6, 1.3, 0.0],
    pos: [-0.03, -0.068, -0.46],
    rot: [-10.0, 32.0, 2.0],
    fly: 6.0,
};

fn geom(mag: usize) -> &'static MagGeom {
    if MAGAZINES[mag].rifle { &RIFLE_MAG } else { &PISTOL_MAG }
}

/// The magazine's frame, in texels as it sits in the gun.
fn mag_frame(rig: &mut Rig<'_>, pos: [f32; 3], rot: [f32; 3], center: [f32; 3]) {
    rig.translate(pos);
    rig.rotate(Y, rot[0]);
    rig.rotate(X, rot[1]);
    rig.rotate(Z, rot[2]);
    rig.rotate(Y, 90.0);
    rig.scale(K);
    rig.translate(texels([-center[0], -center[1], -center[2]]));
}

/// A round the hand moves: its middle in the magazine's own frame, and a view-space offset (while it is carried).
type Moving = Option<([f32; 3], [f32; 3])>;

/// The right hand and the round, `p` ticks into a loading cycle of `len`, as a magazine is really loaded: the hand
/// back to the rounds carried, one taken, brought over the lips, its base pressed down at the front of the lips
/// (pushing the stack down against the spring), then slid back under them, home (the server's round goes in as the
/// cycle ends). Unloading: the thumb on the top round's rear, pushing it forward out of the lips, the round dropping
/// away. `top` is this magazine's top round's middle, `length` a round's (its frame's texels); `view` takes the
/// magazine's frame to view space. Also how far the stack is pushed down (0 to 1).
#[allow(clippy::too_many_arguments)]
fn load_cycle(
    p: f32,
    len: f32,
    first: bool,
    unload: bool,
    g: &MagGeom,
    top: [f32; 3],
    length: f32,
    view: &dyn Fn([f32; 3]) -> [f32; 3],
) -> ([f32; 3], Moving, f32) {
    let by = |c: [f32; 3]| add3(view(c), HAND_BY_ROUND);
    // Over the lips, a little forward; pressed down at their front (the round's base on the one below); home.
    let over = add3(top, [0.32 * length, 3.0, 0.0]);
    let front = add3(top, [0.3 * length, 0.35, 0.0]);
    if !unload {
        let (back, take, carry, press) = (0.25 * len, 0.4 * len, 0.66 * len, 0.82 * len);
        if p < back {
            let hand = if first { RIGHT_REST } else { lerp3(by(top), RIGHT_REST, smooth(p / back)) };
            (hand, None, 0.0)
        } else if p < take {
            let dip = (std::f32::consts::PI * (p - back) / (take - back)).sin();
            (add3(RIGHT_REST, [0.0, -0.03 * dip, 0.015 * dip]), None, 0.0)
        } else if p < carry {
            let k = smooth((p - take) / (carry - take));
            let o = view(over);
            let at = lerp3(sub(RIGHT_REST, HAND_CARRY), o, k);
            (add3(at, lerp3(HAND_CARRY, HAND_BY_ROUND, k)), Some((over, sub(at, o))), 0.0)
        } else if p < press {
            let k = smooth((p - carry) / (press - carry));
            let c = lerp3(over, front, k);
            (by(c), Some((c, [0.0; 3])), k)
        } else {
            let k = smooth((p - press) / (len - press));
            let c = lerp3(front, top, k);
            (by(c), Some((c, [0.0; 3])), 1.0 - k)
        }
    } else {
        let (grab, pushed) = (0.3 * len, 0.85 * len);
        let out = add3(top, sub(g.out, g.top));
        let thumb = |c: [f32; 3]| by(add3(c, g.thumb));
        if p < grab {
            let hand = if first { lerp3(RIGHT_REST, thumb(top), smooth(p / grab)) } else { thumb(top) };
            (hand, None, 0.0)
        } else if p < pushed {
            let c = lerp3(top, out, smooth((p - grab) / (pushed - grab)));
            (thumb(c), Some((c, [0.0; 3])), 0.0)
        } else {
            let q = ((p - pushed) / (len - pushed)).min(1.0);
            let round = (q < 1.0).then_some((add3(out, [g.fly * q, -9.0 * q * q, 0.0]), [0.0; 3]));
            (thumb(out), round, 0.0)
        }
    }
}

/// What a frame needs to draw the magazine.
struct MagView {
    now: f32,
    /// Which magazine (its place in `guns::MAGAZINES`).
    mag: usize,
    rounds: i32,
    /// Of them, those in a coupled magazine's front half (all of them for any other).
    front: i32,
    bump: f32,
    equip: f32,
    anim: Option<LoadAnim>,
    end: Option<LoadEnd>,
}

/// A magazine held up in the left hand; the right hand loading or unloading it round by round, as in DayZ.
fn draw_magazine(d: &mut dyn BlockEntityDrawContext, models: &Models, v: &MagView) {
    let now = v.now;
    let g = geom(v.mag);
    let mut pos = g.pos;
    let mut rot = g.rot;
    // The AK drum is held as the other magazines are (its round faces look forward and back, its lips on top), but
    // lower and tipped further toward the eye: it is big, and its neck and lips, where the rounds go in, should be
    // in the middle of the view, not at its edge.
    if MAGAZINES[v.mag].rifle && MAGAZINES[v.mag].model.contains("drum") {
        rot = add3(rot, [6.0, 14.0, 0.0]);
        pos = add3(pos, [0.012, -0.045, 0.02]);
    }
    let since_equip = now - v.equip;
    if since_equip < 8.0 {
        let k = anim::track(since_equip, anim::EQUIP);
        pos = add3(pos, [k[0], k[1], k[2]]);
        rot = add3(rot, [k[3], k[4], k[5]]);
    }
    pos[1] += (now * 0.075).sin() * 0.0015;
    // A round just went in (or out): the magazine gives a little under the thumb.
    let push = {
        let s = now - v.bump;
        if (0.0..4.0).contains(&s) { (1.0 - s / 4.0) * (s / 0.8).min(1.0) } else { 0.0 }
    };
    pos[1] -= 0.003 * push;

    let mut rig = Rig { d, m: M4::IDENTITY, saved: Vec::new() };
    let reach = MAGAZINES[v.mag].reach;
    // A measured one is framed by its own middle and held at its own base.
    let (center, held) = match MAGAZINES[v.mag].shape {
        Some((base, middle)) => ([middle[0], lerp(g.center[1], middle[1], g.follow), middle[2]], base),
        None => (add3(g.center, anim::scale3(g.down, reach * g.follow)), add3(g.held, anim::scale3(g.down, reach))),
    };
    // Where the magazine's own frame lands, to place the hand and the round.
    rig.push();
    mag_frame(&mut rig, pos, rot, center);
    let left = rig.at(held);
    rig.rotate_about(Z, g.angle, texels(g.origin));
    let m = rig.m;
    rig.pop();
    let view = move |p: [f32; 3]| m.point(texels(p));

    // The right hand and the round it moves.
    let (mut right, mut round, mut hide_top, mut pressed) = (RIGHT_REST, None, false, 0.0);
    // This magazine's own top round (a generated one's measured), and a round's length.
    let top = MAGAZINES[v.mag].lips.unwrap_or(g.top);
    let length = MAGAZINES[v.mag].cartridge.length;
    if let Some(a) = v.anim {
        let len = Client::load_length(v.mag, a.unload);
        let p = (now - a.origin).clamp(0.0, len);
        (right, round, pressed) = load_cycle(p, len, a.first, a.unload, g, top, length, &view);
        hide_top = a.unload && p >= 0.3 * len;
    } else if let Some(e) = v.end
        && now - e.at < 5.0
    {
        let len = Client::load_length(v.mag, e.unload);
        let (from, r, _) = load_cycle(e.phase, len, e.first, e.unload, g, top, length, &view);
        right = lerp3(from, RIGHT_REST, smooth((now - e.at) / 4.0));
        // A round on its way in goes back with the hand; one being pushed out goes back in.
        if !e.unload {
            round = r.map(|(c, off)| (c, add3(off, sub(right, from))));
        }
    }

    rig.push();
    mag_frame(&mut rig, pos, rot, center);
    rig.magazine(models, v.mag);
    let (front, back) = if MAGAZINES[v.mag].coupled { (v.front, v.rounds - v.front) } else { (v.rounds, 0) };
    if front > 0 && !hide_top {
        // The stack gives under the round pressed onto it, and springs back up.
        rig.push();
        rig.translate(texels(anim::scale3(g.down, 1.2 * pressed)));
        rig.top_round(models, v.mag);
        rig.pop();
    }
    // A coupled magazine's other half shows its own top round.
    if back > 0 {
        rig.other_half_round(models, v.mag, false);
    }
    rig.pop();
    if let Some((c, off)) = round {
        let cartridge = MAGAZINES[v.mag].cartridge;
        rig.push();
        rig.translate(off);
        mag_frame(&mut rig, pos, rot, center);
        rig.rotate_about(Z, g.angle, texels(g.origin));
        rig.translate(texels(c));
        match models.mag_loose[v.mag] {
            (own, true) => rig.model(own),
            (round, false) => {
                rig.translate(texels(centred(&cartridge, cartridge.length)));
                rig.part(round, cartridge.shrink);
            }
        }
        rig.pop();
    }
    rig.arm(models, left, L_SHOULDER);
    // Loading, the right elbow is down at the side: the forearm comes up from low on the right, not across the view.
    rig.arm(models, right, LOAD_SHOULDER);
}

/// The most a camera shake turns the view on each axis (degrees), as the game bounded it (`SHAKE_MAX_DEGREES`).
const SHAKE_MAX_DEGREES: f32 = 10.0;

/// The view's kick of recent shots, for the camera: a rifle's in the shoulder kicks it less than a pistol's. Applied
/// as the game applied a camera shake before it left that to the mods: only while playing, scaled by Distortion
/// Effects, each angle bounded, rolled and then pitched at the view-bob stage.
pub fn shake(host: &dyn ClientHost, event: &mut RenderViewTransformEvent<'_, '_>) {
    if !host.playing() {
        return;
    }
    let (now, shots, aim, gun) = client(|c| {
        let gun = c.held.as_ref().and_then(|h| match h.what {
            What::Gun(gi, _) => Some(gi),
            What::Mag(..) => None,
        });
        (c.tick as f32 + event.partial, c.shots.clone(), c.aim, gun)
    });
    let pitch = gun.map_or(anim::PISTOL.shake, |gi| pose_of(gi).shake);
    let power = gun.map_or(1.0, |gi| anim::kick_of(GUNS[gi].rifle, GUNS[gi].damage, GUNS[gi].pellets));
    let k = if aim > 0.5 { 0.6 } else { 1.0 } * power.sqrt();
    let slow = 0.85 + 0.15 * power;
    let (mut shake_pitch, mut shake_roll) = (0.0f32, 0.0f32);
    for s in shots {
        let r = anim::recoil((now - s.at) / slow) * k;
        shake_pitch -= pitch * r;
        shake_roll += s.roll * 0.25 * r;
    }
    if shake_pitch == 0.0 && shake_roll == 0.0 {
        return;
    }
    let scale = host.gui_options().screen_effect_scale;
    let scale = if scale.is_finite() { scale.clamp(0.0, 1.0) } else { 1.0 };
    let turn = |v: f32| if v.is_finite() { (v * scale).clamp(-SHAKE_MAX_DEGREES, SHAKE_MAX_DEGREES) } else { 0.0 };
    let _ = event.transform.rotate_z(turn(shake_roll).to_radians());
    let _ = event.transform.rotate_x(turn(shake_pitch).to_radians());
}

#[cfg(test)]
mod hold_tests {
    use super::*;

    /// Where gun `gi`'s point `p` (model texels) is in the hand pass's view, held at the hip moved by `off`.
    fn at_pose(gi: usize, off: [f32; 6], p: [f32; 3]) -> [f32; 3] {
        let g = GUNS[gi];
        let pose = pose_of(gi);
        let pos = add3(pose.hip_pos, [off[0], off[1], off[2]]);
        let rot = add3(pose.hip_rot, [off[3], off[4], off[5]]);
        let m = M4::translation(pos)
            .mul(&M4::rotation(Y, rot[0]))
            .mul(&M4::rotation(X, rot[1]))
            .mul(&M4::rotation(Z, rot[2]))
            .mul(&M4::rotation(Y, 90.0))
            .mul(&M4::scaling([K; 3]))
            .mul(&M4::translation(texels([-(g.points.sight[0] - hold_shift(gi, false)), -g.points.sight[1], -g.points.sight[2]])));
        m.point(texels(p))
    }

    /// On the screen: across and up (-1..1 the height of the view), and how far from the eye.
    fn screen(v: [f32; 3]) -> (f32, f32, f32) {
        let t = (HAND_FOV / 2.0).to_radians().tan();
        (v[0] / -v[2] / t, v[1] / -v[2] / t, (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
    }

    #[test]
    fn every_gun_is_held_out_in_front_by_its_grip_with_the_left_hand_in_view() {
        for (gi, g) in GUNS.iter().enumerate() {
            let p = g.points;
            let grip = at_pose(gi, [0.0; 6], p.grip);
            let support = at_pose(gi, [0.0; 6], p.support);
            // The right hand ahead of the eye (never the stock through the head), the left further out.
            assert!(grip[2] < -0.1, "{}: grip at {grip:?}", g.model);
            assert!(support[2] < grip[2] + 0.02, "{}: support {support:?} behind the grip {grip:?}", g.model);
            // (A pistol's cups the grip from below, at the edge of the view.)
            let (x, y, _) = screen(support);
            assert!(!g.rifle || (x.abs() < 1.7 && y.abs() < 1.0), "{}: the left hand off the screen ({x}, {y})", g.model);
        }
    }

    #[test]
    fn a_magazine_change_shows_the_well_low_in_the_middle_with_the_right_hand_below_it() {
        let tilt = anim::track(16.0, anim::RIFLE.reload_tactical);
        for (gi, g) in GUNS.iter().enumerate().filter(|(_, g)| g.rifle && g.cylinder == 0) {
            let p = g.points;
            if p.mag_base[0] < p.grip[0] {
                continue; // a bullpup: lifted further (anim::bullpup_lift)
            }
            let (wx, wy, _) = screen(at_pose(gi, tilt, p.mag_base));
            let (_, gy, gd) = screen(at_pose(gi, tilt, p.grip));
            assert!(wx.abs() < 0.6 && wy > -1.3 && wy < 0.0, "{}: the well at ({wx}, {wy})", g.model);
            assert!(gy < -0.55 && gd > 0.28, "{}: the right hand up in the face ({gy}, {gd})", g.model);
        }
    }
}
