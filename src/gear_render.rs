//! Worn gear drawn on players: the helmet (and its goggles, up or down) on the head, the vest, belt and backpack
//! on the body, a holstered pistol's grip, clothes on the body and limbs (a model `<name>` on the body,
//! `<name>_arm` on each arm, `<name>_leg` on each leg), each following its body part's pose (crouching, walking,
//! looking around).
//!
//! The server keeps each player's look in the synced `gunworks:gear_look` attachment. The render hook can't read
//! attachments (it gets no `&mut` host), so it notes which players it drew; the client tick finds their uuids in
//! the tab list (a client can't ask an entity for its uuid) and reads their looks for the next frame.

use crate::gear::{ATTACHMENTS, GEAR};
use crate::gear_gen::{GEAR_MODELS, MM_PER_TEXEL, NVG_HINGE};
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

#[derive(Clone, Copy, Default, PartialEq)]
struct Look {
    /// Gear (index in `GEAR` + 1) on head, vest, belt, back; then the attachments (index in `ATTACHMENTS` + 1); then
    /// the clothes: top, legs, hands, feet (`gear_server::look_index`).
    ids: [i32; 14],
    nvg_down: bool,
    pistols: i32,
}

impl Look {
    fn bare(&self) -> bool {
        self.ids.iter().all(|&i| i == 0)
    }
}

#[derive(Default)]
struct State {
    /// Players drawn since the last tick (entity id, name).
    seen: HashSet<(u32, String)>,
    /// Each drawn player's look and the ticks since it was last drawn (forgotten after a while).
    looks: HashMap<u32, (Look, u32)>,
    models: HashMap<&'static str, ModelRef>,
    /// The local player's entity id: a screen's player (the gear window's, the inventory's) comes to the layer
    /// with id 0.
    local: Option<u32>,
    /// Which players' models have slim arms (by entity id), as the layer saw them.
    slim: HashMap<u32, bool>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(State::default))
}

/// The models' files, for registration.
pub fn model_files() -> impl Iterator<Item = String> {
    GEAR_MODELS.iter().map(|m| format!("gunworks:gear/{}", m.model))
}

/// After the models are baked: find ours.
pub fn load(host: &dyn ClientHost) {
    let assets = host.render_assets();
    let mut found = HashMap::new();
    for m in GEAR_MODELS.iter() {
        if let Some(r) = Identifier::parse(&format!("gunworks:gear/{}", m.model)).ok().and_then(|id| assets.model(&id).ok()) {
            found.insert(m.model, r);
        }
    }
    if found.len() < GEAR_MODELS.len() {
        crate::debug::note(format!("gear: {} of {} gear models found", found.len(), GEAR_MODELS.len()));
    }
    with(|s| s.models = found);
}

/// Each client tick: read the looks of the players drawn last frame.
pub fn tick(host: &mut dyn ClientHost) {
    let Some(k) = crate::keys() else { return };

    let mut seen: Vec<(u32, Option<String>, Option<u128>)> = with(|s| s.seen.drain().map(|(i, n)| (i, Some(n), None)).collect());
    // The local player always (first person: not drawn in the world, but in the gear window and inventory).
    if let Some(me) = host.local_player() {
        let id = me.entity().id();
        seen.retain(|(i, _, _)| *i != id);
        seen.push((id, None, Some(me.uuid())));
        with(|s| s.local = Some(id));
    }
    with(|s| {
        s.looks.retain(|_, (_, age)| {
            *age += 1;
            *age < 100
        })
    });
    if seen.is_empty() {
        return;
    }
    let mut uuids: HashMap<String, u128> = HashMap::new();
    if let Ok(Some(tab)) = host.client_session().client_tab_list() {
        let _ = tab.visit_entries(&mut |e| {
            uuids.insert(e.name().to_owned(), e.uuid());
            std::ops::ControlFlow::Continue(())
        });
    }
    for (id, name, uuid) in seen {
        let Some(uuid) = uuid.or_else(|| name.and_then(|n| uuids.get(&n).copied())) else { continue };
        let got = k.gear_look.get_existing(host, Holder::Player(uuid), |c| c.cloned());
        let c = got.ok().flatten().unwrap_or_else(Compound::new);
        let mut look = Look::default();
        if let Some(Tag::IntArray(a)) = c.get(&crate::data::key("ids")) {
            for (i, v) in a.iter().take(14).enumerate() {
                look.ids[i] = *v;
            }
        }
        look.nvg_down = crate::data::int(&c, "nvg").unwrap_or(0) != 0;
        look.pistols = crate::data::int(&c, "pistols").unwrap_or(0);
        with(|s| {
            if look.bare() {
                s.looks.remove(&id);
            } else {
                s.looks.insert(id, (look, 0));
            }
        });
    }
}

pub fn reset() {
    with(|s| {
        s.seen.clear();
        s.looks.clear();
    });
}

fn shrink_of(model: &str) -> f32 {
    GEAR_MODELS.iter().find(|m| m.model == model).map_or(1.0, |m| m.shrink)
}

/// The player model's own scale.
const PLAYER_SCALE: f32 = 0.9375;

/// Moves `draw` from the feet (the layer's frame: x the player's left, y up, z the way it faces) into a body
/// part's frame, as the game poses it: the player's 15/16 scale, into the model's frame (y down, z backward:
/// `scale(1, -1, -1)`, as the API's docs give it), its lift, then each part from the root down (translate, rotate
/// z-y-x, scale), and back to the gear's frame (x left, y up, z forward). Checked in game with a forced pose (an
/// arm straight up, a frozen stride) and walking.
fn into_part(model: &dyn FrameModel, name: &str, draw: &mut dyn BlockEntityDrawContext) -> bool {
    let Some(part) = model.part(name) else { return false };
    if !part.visible {
        return false;
    }
    let mut chain = vec![part];
    let mut at = part.parent;
    while let Some(i) = at {
        let Some(p) = model.part_at(i) else { break };
        chain.push(p);
        at = p.parent;
    }
    // The player renderer draws its model at 15/16 (`PlayerRenderer.scale`), before the flip: without it the gear is
    // too big and turns about pivots too high (a swinging leg leaves its trouser leg behind).
    draw.scale([PLAYER_SCALE, -PLAYER_SCALE, -PLAYER_SCALE]);
    draw.translate([0.0, -1.501, 0.0]);
    for p in chain.iter().rev() {
        let q = p.local_pose;
        draw.translate([q[0] / 16.0, q[1] / 16.0, q[2] / 16.0]);
        for (axis, a) in [([0.0, 0.0, 1.0], q[5]), ([0.0, 1.0, 0.0], q[4]), ([1.0, 0.0, 0.0], q[3])] {
            if a != 0.0 {
                draw.rotate_about(axis, a.to_degrees(), [0.0; 3]);
            }
        }
        if q[6] != 1.0 || q[7] != 1.0 || q[8] != 1.0 {
            draw.scale([q[6], q[7], q[8]]);
        }
    }
    // Back to the gear's frame: x left, y up, z forward.
    draw.scale([1.0, -1.0, -1.0]);
    true
}

/// One gear model about the part's pivot, `at` (blocks) further, turned `turn` (axis, degrees, pivot in blocks).
fn put(draw: &mut dyn BlockEntityDrawContext, model: ModelRef, name: &str, at: [f32; 3], turn: Option<([f32; 3], f32, [f32; 3])>) {
    draw.push();
    draw.translate(at);
    if let Some((axis, deg, pivot)) = turn {
        draw.rotate_about(axis, deg, pivot);
    }
    let s = shrink_of(name);
    draw.scale([s, s, s]);
    draw.translate([-0.5, -0.5, -0.5]);
    let _ = draw.model(model, 0xFFFF_FFFF);
    draw.pop();
}

/// Whether the local player's model has slim arms (as the gear layer last saw it).
pub fn local_slim() -> Option<bool> {
    with(|s| s.local.and_then(|id| s.slim.get(&id).copied()))
}

/// The local player's sleeves and gloves on a first-person arm. `draw` stands at the arm's pivot (its shoulder end)
/// in the model's frame (texels as blocks/16, y down, as vanilla draws the arm part), unturned or turned as the arm
/// is drawn.
pub fn first_person_arm(draw: &mut dyn BlockEntityDrawContext, right: bool, slim: bool) {
    let (look, models) = with(|s| (s.local.and_then(|id| s.looks.get(&id)).map(|l| l.0), s.models.clone()));
    let Some(look) = look else { return };
    let parts: Vec<(ModelRef, String)> = [10, 12]
        .iter()
        .filter_map(|&i| usize::try_from(look.ids[i] - 1).ok().and_then(|g| GEAR.get(g)))
        .filter_map(|g| {
            let name = format!("{}_arm", g.model);
            models.iter().find(|(k, _)| **k == name).map(|(_, m)| (*m, name))
        })
        .collect();
    if parts.is_empty() {
        return;
    }
    let (x, w) = if slim { (MM_PER_TEXEL * 0.5 / 1000.0, 0.8) } else { (MM_PER_TEXEL / 1000.0, 1.0) };
    draw.push();
    draw.scale([1.0, -1.0, -1.0]);
    draw.translate([if right { -x } else { x }, 0.0, 0.0]);
    if w != 1.0 {
        draw.scale([w, 1.0, 1.0]);
    }
    for (m, name) in &parts {
        put(draw, *m, name, [0.0; 3], None);
    }
    draw.pop();
}

/// Before a player is drawn: the skin's outer layers under worn clothes (and the hat layer under a helmet) are
/// hidden, as they stand out further than the clothes.
pub fn pre(event: &mut RenderPlayerPreEvent<'_>) {
    let Some(look) = with(|s| {
        let id = if event.player.id == 0 { s.local.unwrap_or(0) } else { event.player.id };
        s.looks.get(&id).map(|l| l.0)
    }) else {
        return;
    };
    let mut hide: Vec<&str> = Vec::new();
    if look.ids[0] != 0 {
        hide.push("hat");
    }
    if look.ids[10] != 0 {
        hide.extend(["jacket", "left_sleeve", "right_sleeve"]);
    }
    if look.ids[11] != 0 {
        hide.extend(["left_pants", "right_pants"]);
    }
    for name in hide {
        if let Some(i) = event.model.part(name).map(|p| p.index) {
            event.model.hide(i);
        }
    }
}

/// Where a holstered pistol's grip sits (mm about the neck) and its tilt, as `geargen/models.py` HOLSTERED.
const HOLSTERED_VEST: [f32; 4] = [168.0, -178.0, 198.0, -22.5];
const HOLSTERED_BELT: [f32; 4] = [-188.0, -684.0, 182.0, 8.0];
/// The belt pouches sit either side of the back.
const BELT_POUCH_X: [f32; 2] = [0.125, -0.125];

/// A player was drawn in the world: note who, so the next tick reads their look (the layer draws the gear).
pub fn render(event: &mut RenderPlayerPostEvent<'_>) {
    with(|s| s.seen.insert((event.player.id, event.who.name.to_owned())));
}

/// The gear layer on the player renderers (wide and slim arms): draws a player's worn gear, in the world and in
/// screens (the gear window's and the inventory's player, which come with id 0 and run no render hooks).
pub struct GearLayer {
    pub slim: bool,
}

impl EntityRenderLayer for GearLayer {
    fn submit(&self, entity: &EntityRenderState, model: Option<&dyn FrameModel>, draw: &mut dyn BlockEntityDrawContext, _stock: &mut dyn StockLayerDraw) -> Result<(), String> {
        if entity.id != 0 {
            with(|s| s.slim.insert(entity.id, self.slim));
        }
        if let Some(model) = model {
            draw_gear(entity.id, model, draw, self.slim);
        }
        Ok(())
    }
}

fn draw_gear(id: u32, model: &dyn FrameModel, draw: &mut dyn BlockEntityDrawContext, slim: bool) {
    let (look, models) = with(|s| {
        let id = if id == 0 { s.local.unwrap_or(0) } else { id };
        (s.looks.get(&id).map(|l| l.0), s.models.clone())
    });
    let Some(look) = look else { return };
    let get = |n: &str| models.get(n).copied();
    let gear_model = |i: i32| usize::try_from(i - 1).ok().and_then(|g| GEAR.get(g)).map(|g| g.model);
    let att_model = |i: i32| usize::try_from(i - 1).ok().and_then(|a| ATTACHMENTS.get(a)).map(|a| a.model);
    let mm = |v: f32| v / 1000.0;

    // The head: helmet and goggles.
    if let Some(helmet) = gear_model(look.ids[0]) {
        draw.push();
        if into_part(model, "head", draw) {
            if let Some(m) = get(helmet) {
                put(draw, m, helmet, [0.0; 3], None);
            }
            if let Some(nvg) = att_model(look.ids[4]) {
                if let Some(m) = get(nvg) {
                    let turn = (!look.nvg_down).then(|| ([1.0, 0.0, 0.0], -100.0, [0.0, mm(NVG_HINGE[0]), mm(NVG_HINGE[1])]));
                    put(draw, m, nvg, [0.0; 3], turn);
                }
            }
        }
        draw.pop();
    }

    // The body: clothes, vest, belt, back and what hangs on them.
    if look.ids[1..4].iter().chain(&look.ids[10..12]).any(|&i| i != 0) {
        draw.push();
        if into_part(model, "body", draw) {
            for slot in [10, 11, 1, 2, 3] {
                if let Some(n) = gear_model(look.ids[slot]) {
                    if let Some(m) = get(n) {
                        put(draw, m, n, [0.0; 3], None);
                    }
                }
            }
            for (j, &a) in look.ids[5..10].iter().enumerate() {
                let Some(n) = att_model(a) else { continue };
                let Some(m) = get(n) else { continue };
                // Slots 8 and 9 are the belt's two pouch places.
                let at = match j + 5 {
                    8 => [BELT_POUCH_X[0], 0.0, 0.0],
                    9 => [BELT_POUCH_X[1], 0.0, 0.0],
                    _ => [0.0; 3],
                };
                put(draw, m, n, at, None);
            }
            if let Some(gun) = get("holster_gun") {
                for (bit, spot, holster) in [(1, HOLSTERED_VEST, look.ids[6]), (2, HOLSTERED_BELT, look.ids[7])] {
                    if look.pistols & bit != 0 && holster != 0 {
                        let at = [mm(spot[0]), mm(spot[1]), mm(spot[2])];
                        put(draw, gun, "holster_gun", at, Some(([0.0, 0.0, 1.0], spot[3], [0.0; 3])));
                    }
                }
            }
        }
        draw.pop();
    }

    // The limbs: sleeves and gloves on the arms, trouser legs and boots on the legs. A limb model is built about
    // the limb's middle; an arm's middle is a texel out from its pivot (the right arm's to the right, -x).
    let limb = |suffix: &str, slots: [usize; 2]| -> Vec<(ModelRef, String)> {
        slots
            .iter()
            .filter_map(|&i| gear_model(look.ids[i]))
            .filter_map(|n| {
                let name = format!("{n}_{suffix}");
                models.iter().find(|(k, _)| **k == name).map(|(_, m)| (*m, name))
            })
            .collect()
    };
    // Slim arms are three texels wide, their middles half a texel from the pivots: the arm models are narrowed (not
    // quite to 3/4, so they still cover the skin's outer layer).
    let (arm_x, arm_w) = if slim { (mm(MM_PER_TEXEL) * 0.5, 0.8) } else { (mm(MM_PER_TEXEL), 1.0) };
    for (part, suffix, slots, x) in [
        ("right_arm", "arm", [10, 12], -arm_x),
        ("left_arm", "arm", [10, 12], arm_x),
        ("right_leg", "leg", [11, 13], 0.0),
        ("left_leg", "leg", [11, 13], 0.0),
    ] {
        let parts = limb(suffix, slots);
        if parts.is_empty() {
            continue;
        }
        draw.push();
        if into_part(model, part, draw) {
            for (m, name) in &parts {
                draw.push();
                draw.translate([x, 0.0, 0.0]);
                if suffix == "arm" && arm_w != 1.0 {
                    draw.scale([arm_w, 1.0, 1.0]);
                }
                put(draw, *m, name, [0.0; 3], None);
                draw.pop();
            }
        }
        draw.pop();
    }
}
