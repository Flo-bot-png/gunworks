//! The first-person animation: easing, keyframe tracks, the poses and the small matrix maths the hand pass needs.
//!
//! Every pose here was tuned in a preview renderer that draws the hand pass as the game does (the same models, the
//! same 70° hand field of view); this is that code, ported.

/// Eased 0..1 (smoothstep).
pub fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

pub fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn scale3(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// A keyframe track: at each key's time, six values (x, y, z in blocks; yaw, pitch, roll in degrees), eased between
/// keys and held past both ends.
pub type Key = (f32, [f32; 6]);

pub fn track(t: f32, keys: &[Key]) -> [f32; 6] {
    curve(t, keys)
}

/// Three values eased between keys.
pub fn track3(t: f32, keys: &[(f32, [f32; 3])]) -> [f32; 3] {
    curve(t, keys)
}

/// The values at `t` on a smooth curve through the keys, held past both ends. A key the motion passes through keeps
/// it going (the slope across its neighbours, limited so the curve never overshoots a key), so a move made of several
/// keys flows instead of stopping at each one; at a turning point, a hold and both ends it comes to rest there, as
/// eased keys always did (two keys alone ease exactly as smoothstep).
fn curve<const N: usize>(t: f32, keys: &[(f32, [f32; N])]) -> [f32; N] {
    if t <= keys[0].0 {
        return keys[0].1;
    }
    let last = keys.len() - 1;
    let slope = |i: usize, c: usize| -> f32 {
        if i == 0 || i == last {
            return 0.0;
        }
        let ((t0, a), (t1, b), (t2, d)) = (keys[i - 1], keys[i], keys[i + 1]);
        let (d0, d1) = ((b[c] - a[c]) / (t1 - t0), (d[c] - b[c]) / (t2 - t1));
        if d0 * d1 <= 0.0 {
            return 0.0;
        }
        let m = (d[c] - a[c]) / (t2 - t0);
        m.signum() * m.abs().min(3.0 * d0.abs().min(d1.abs()))
    };
    for i in 0..last {
        let ((ta, a), (tb, b)) = (keys[i], keys[i + 1]);
        if t <= tb {
            let h = tb - ta;
            let u = ((t - ta) / h).clamp(0.0, 1.0);
            let (u2, u3) = (u * u, u * u * u);
            let (h00, h10, h01, h11) = (2.0 * u3 - 3.0 * u2 + 1.0, u3 - 2.0 * u2 + u, 3.0 * u2 - 2.0 * u3, u3 - u2);
            let mut out = [0.0; N];
            for c in 0..N {
                out[c] = h00 * a[c] + h10 * h * slope(i, c) + h01 * b[c] + h11 * h * slope(i + 1, c);
            }
            return out;
        }
    }
    keys[last].1
}

// ------------------------------------------------------------------------------------------------- the poses

/// The fire selector worked: the gun canted over and lifted a little toward the eye while the thumb flicks the
/// lever across, then back (ticks; offsets as the other tracks': view space and yaw, pitch, roll).
pub const SELECTOR: &[Key] = &[
    (0.0, [0.0; 6]),
    (4.0, [-0.012, 0.012, 0.012, -4.0, 3.0, -16.0]),
    (8.0, [-0.012, 0.010, 0.012, -4.0, 2.5, -18.0]),
    (9.5, [-0.011, 0.011, 0.012, -4.0, 3.5, -15.0]),
    (15.0, [0.0; 6]),
];
/// How long the selector's flick lasts (ticks).
pub const SELECTOR_LENGTH: f32 = 15.0;

/// Something put on the gun or taken off it in the inventory: the gun brought up and turned to show the place, held
/// while the left hand works, and back (ticks; as the other tracks). It is brought out to the right of the
/// inventory's window, where it can be seen behind the screen, its side to the eye.
pub const ATTACH: &[Key] = &[
    (0.0, [0.0; 6]),
    (5.0, [0.17, 0.07, -0.2, 40.0, 3.0, -8.0]),
    (17.0, [0.17, 0.072, -0.2, 41.0, 3.5, -9.0]),
    (ATTACH_LENGTH, [0.0; 6]),
];
/// How long putting something on or taking it off takes in the hands (ticks).
pub const ATTACH_LENGTH: f32 = 23.0;

/// How far the part is from its place on the gun `t` ticks in, 1 away to 0 home: going on it comes in from away
/// and is home by tick 16; coming off it leaves from home and is gone by then.
pub fn attach_away(t: f32, on: bool) -> f32 {
    let k = smooth(((t - 4.0) / 12.0).clamp(0.0, 1.0));
    if on { 1.0 - k } else { k }
}

/// How far the left hand is from the grip to the part (0 to 1).
pub fn attach_hand(t: f32) -> f32 {
    if t < 5.0 {
        smooth(t / 5.0)
    } else if t < 17.0 {
        1.0
    } else {
        1.0 - smooth(((t - 17.0) / 6.0).min(1.0))
    }
}

/// Where the rear sight sits (view space, blocks) and how the gun is turned (yaw, pitch, roll in degrees): from the
/// hip, aimed (the sight line on the view axis), and lowered while sprinting.
pub const HIP_POS: [f32; 3] = [0.03, -0.072, -0.25];
pub const HIP_ROT: [f32; 3] = [2.0, 1.5, -1.5];
pub const ADS_POS: [f32; 3] = [0.0, 0.0, -0.26];
pub const ADS_ROT: [f32; 3] = [0.0, 0.0, 0.0];
pub const SPRINT_POS: [f32; 3] = [0.01, -0.035, 0.02];
pub const SPRINT_ROT: [f32; 3] = [25.0, -22.0, 12.0];

/// Reloads: the gun raised and canted, magazine well to the left hand.
pub const RELOAD_TACTICAL: &[Key] = &[
    (0.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    (5.0, [0.03, 0.055, -0.04, 10.0, 16.0, -35.0]),
    (15.0, [0.032, 0.058, -0.041, 10.75, 16.501, -35.375]),
    (17.5, [0.021, 0.048, -0.033, 11.25, 13.499, -37.125]),
    (19.5, [0.028, 0.053, -0.039, 9.25, 15.499, -33.625]),
    (24.0, [0.008, 0.018, -0.012, 2.5, 5.0, -8.75]),
    (30.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
];
pub const RELOAD_EMPTY: &[Key] = &[
    (0.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    (5.0, [0.03, 0.055, -0.04, 10.0, 16.0, -35.0]),
    (15.0, [0.032, 0.058, -0.041, 10.75, 16.501, -35.375]),
    (17.5, [0.021, 0.048, -0.033, 11.25, 13.499, -37.125]),
    (19.5, [0.028, 0.053, -0.039, 9.25, 15.499, -33.625]),
    (22.5, [0.025, 0.051, -0.035, 8.0, 14.0, -30.5]),
    (23.5, [0.014, 0.043, -0.022, 9.5, 11.0, -33.25]),
    (25.0, [0.025, 0.048, -0.033, 7.25, 13.499, -28.125]),
    (34.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
];
/// When the slide stop drops the slide on an empty reload (ticks in).
pub const SLIDE_DROP: f32 = 23.0;

/// Racking the slide (tap R): the gun turned up and over, the left hand on the slide's rear, pulling it back and
/// letting it fly home at `RACK_RELEASE`.
pub const RACK: &[Key] = &[
    (0.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    (5.0, [0.02, 0.06, 0.0, -10.0, 40.0, 60.0]),
    (8.0, [0.02, 0.062, 0.01, -11.0, 41.0, 61.0]),
    (9.5, [0.02, 0.056, 0.0, -9.0, 36.0, 58.0]),
    (16.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
];
pub const RACK_RELEASE: f32 = 8.5;
/// A single round into the empty chamber, as it is done by hand: the slide drawn back and locked on the slide stop,
/// the gun laid over on its left side so the ejection port faces up, a round taken from the pocket and pressed
/// through the port into the chamber, the slide tugged off the stop and let fly home.
pub const SINGLE: &[Key] = &[
    (0.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    (5.0, [0.02, 0.06, 0.0, -10.0, 40.0, 60.0]),
    (8.5, [0.02, 0.062, 0.01, -11.0, 41.0, 61.0]),
    (12.0, [0.0, 0.03, 0.0, -60.0, 5.0, 20.0]),
    (21.0, [0.0, 0.032, 0.0, -58.0, 6.0, 21.0]),
    (23.5, [0.0, 0.03, 0.0, -60.0, 5.0, 20.0]),
    (24.2, [0.0, 0.026, 0.004, -61.0, 2.5, 19.0]),
    (25.5, [0.0, 0.03, 0.0, -59.0, 5.0, 20.0]),
    (30.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
];
/// When the slide is let go, loading one round (ticks in).
pub const SINGLE_RELEASE: f32 = 23.5;
/// The slide loading one round: drawn back, locked, let go.
pub fn slide_single(t: f32) -> f32 {
    slide_pulled(t, SINGLE_RELEASE)
}
/// Where the left hand goes for a round (view space), below the frame.
pub const POUCH: [f32; 3] = [-0.06, -0.34, -0.16];
/// The left hand beside the round it holds to the port (view space): below and beyond it, so the round shows in
/// its fingertips.
pub const HAND_BY_PORT: [f32; 3] = [-0.02, -0.03, -0.04];
/// The loose round's way into the chamber, in the gun's texels: over the port, in it, gone in.
pub const ROUND_OVER_PORT: [f32; 3] = [11.0, 17.0, 7.25];
pub const ROUND_AT_PORT: [f32; 3] = [11.0, 13.5, 4.05];
pub const ROUND_IN_PORT: [f32; 3] = [12.0, 12.0, 1.25];
/// What the left hand and the round do loading one round (`t` ticks in): the hand (view space), and the round as
/// (where it is in the gun's texels, an offset in view space), when it is out. A pistol's left hand draws the slide
/// back first (`pull`: where it takes the slide); a rifle's right hand works the charging handle, the left waiting
/// on the handguard. The left hand lets the slide (or the bolt) go at `release`.
pub fn single_hand(
    t: f32,
    support: [f32; 3],
    pull: Option<[f32; 3]>,
    release: [f32; 3],
    view: impl Fn([f32; 3]) -> [f32; 3],
) -> ([f32; 3], Option<([f32; 3], [f32; 3])>) {
    let over = view(ROUND_OVER_PORT);
    let carried = |p: [f32; 3]| add3(p, HAND_BY_PORT);
    let from = pull.unwrap_or(support);
    if t < 5.0 {
        (pull.map_or(support, |p| lerp3(support, p, smooth(t / 5.0))), None)
    } else if t < 9.0 {
        (from, None)
    } else if t < 12.5 {
        (lerp3(from, POUCH, smooth((t - 9.0) / 3.5)), None)
    } else if t < 16.5 {
        // From the pocket to over the port, the round in the fingers.
        let from = [POUCH[0] - HAND_BY_PORT[0], POUCH[1] - HAND_BY_PORT[1], POUCH[2] - HAND_BY_PORT[2]];
        let p = lerp3(from, over, smooth((t - 12.5) / 4.0));
        (carried(p), Some((ROUND_OVER_PORT, [p[0] - over[0], p[1] - over[1], p[2] - over[2]])))
    } else if t < 20.0 {
        // Laid in the port and pushed home.
        let at = if t < 18.5 {
            lerp3(ROUND_OVER_PORT, ROUND_AT_PORT, smooth((t - 16.5) / 2.0))
        } else {
            lerp3(ROUND_AT_PORT, ROUND_IN_PORT, smooth((t - 18.5) / 1.5))
        };
        (carried(view(at)), Some((at, [0.0; 3])))
    } else if t < 22.5 {
        (lerp3(carried(view(ROUND_IN_PORT)), release, smooth((t - 20.0) / 2.5)), None)
    } else if t < SINGLE_RELEASE + 0.5 {
        (release, None)
    } else {
        (lerp3(release, support, smooth((t - SINGLE_RELEASE - 0.5) / 4.5)), None)
    }
}
/// The slide while racking or loading one round: drawn back by the hand, held, let go.
pub fn slide_pulled(t: f32, release: f32) -> f32 {
    if t < 5.0 {
        0.0
    } else if t < 8.0 {
        smooth((t - 5.0) / 3.0)
    } else if t < release {
        1.0
    } else {
        (1.0 - (t - release)).max(0.0)
    }
}
/// The left hand while racking: from the grip to the slide, with it, back to the grip.
pub fn rack_hand(t: f32, release: f32, support: [f32; 3], on_slide: [f32; 3]) -> [f32; 3] {
    if t < 5.0 {
        lerp3(support, on_slide, smooth(t / 5.0))
    } else if t < release + 0.5 {
        on_slide
    } else {
        lerp3(on_slide, support, smooth((t - release - 0.5) / 4.0))
    }
}

/// Checking the magazine (middle mouse): the gun turned to look, the magazine eased out, held, pushed home.
pub const CHECK: &[Key] = &[
    (0.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    (6.0, [0.03, 0.055, -0.04, 10.0, 16.0, -35.0]),
    (26.0, [0.032, 0.058, -0.041, 10.75, 16.501, -35.375]),
    (29.0, [0.024, 0.051, -0.036, 10.75, 14.501, -35.875]),
    (36.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
];
pub const CHECK_LEN: f32 = 36.0;
/// How far the checked magazine is out (texels down its well; a rifle's further).
pub fn check_mag(t: f32, pose: &Pose) -> f32 {
    let out = track3(t, &[(6.0, [0.0; 3]), (10.0, [6.0, 0.0, 0.0]), (26.0, [6.5, 0.0, 0.0]), (29.0, [0.0; 3])])[0];
    out * pose.check_pull
}
/// The left hand while checking: down to the magazine's base, holding it, back to the grip.
pub fn check_hand(t: f32, support: [f32; 3], mag_base: [f32; 3]) -> [f32; 3] {
    if t < 6.0 {
        lerp3(support, mag_base, smooth((t - 1.0) / 5.0))
    } else if t < 29.0 {
        mag_base
    } else {
        lerp3(mag_base, support, smooth((t - 29.0) / 4.0))
    }
}

/// Inspecting: the right side, then the left.
/// (Brought round over 14 ticks, through a key part way, so it eases out of the hold instead of snapping round; the
/// same coming home.)
pub const INSPECT: &[Key] = &[
    (0.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    (5.0, [-0.008, 0.007, 0.012, 9.0, 2.0, -5.0]),
    (14.0, [-0.03, 0.025, 0.04, 38.0, 8.0, -22.0]),
    (28.0, [-0.028, 0.028, 0.04, 42.0, 10.0, -20.0]),
    (37.0, [-0.02, 0.03, 0.04, -30.0, 6.0, 28.0]),
    (50.0, [-0.02, 0.028, 0.04, -34.0, 8.0, 30.0]),
    (58.0, [-0.006, 0.008, 0.012, -9.0, 2.0, 8.0]),
    (66.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
];
pub const INSPECT_LEN: f32 = 66.0;

/// Drawing the gun: up from below, muzzle rising.
pub const EQUIP: &[Key] = &[
    (0.0, [0.0, -0.16, 0.05, 0.0, -50.0, 10.0]),
    (8.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
];

/// The kick of one shot, `s` ticks after it: up fast (the same height as it always had), back as a spring brings it,
/// a little past rest around the fourth tick, and settled by the eighth.
pub fn recoil(s: f32) -> f32 {
    if !(0.0..12.0).contains(&s) {
        return 0.0;
    }
    0.9 * (1.0 - (-s / 0.12).exp()) * (-s / 1.8).exp() * (s * 0.6).cos()
}

/// The slide over one shot: back in half a tick, home a tick later; it stays back on the last round.
pub fn slide_cycle(s: f32, locks: bool) -> f32 {
    if s < 0.0 {
        0.0
    } else if s < 0.5 {
        s / 0.5
    } else if locks {
        1.0
    } else if s < 1.5 {
        1.0 - (s - 0.5)
    } else {
        0.0
    }
}

/// How far the dropped magazine has fallen out of its well (texels), None once it is gone.
pub fn old_mag_drop(t: f32, pose: &Pose) -> Option<f32> {
    let [at, v, a, gone] = pose.drop;
    if t < at {
        return Some(0.0);
    }
    let s = t - at;
    let d = s * v + a * s * s;
    (d < gone).then_some(d)
}

/// The new magazine's offset (texels down its well, texels to the gun's left), None before the hand has it.
pub fn new_mag(t: f32, pose: &Pose) -> Option<[f32; 2]> {
    if t < pose.new_mag[0].0 {
        return None;
    }
    let k = track3(t, pose.new_mag);
    Some([k[0], k[1]])
}

/// Where the new magazine first is (texels down its well, to the left): where the hand takes it.
pub fn new_mag_start(pose: &Pose) -> [f32; 2] {
    let k = pose.new_mag[0].1;
    [k[0], k[1]]
}

/// The left hand on a reload (`pose`'s timings): off the gun for a magazine (at `pouch`), under the new magazine (its
/// base), back on the gun; a rifle's, on an empty reload, by way of the bolt catch.
pub fn left_hand(
    t: f32,
    pose: &Pose,
    empty: bool,
    support: [f32; 3],
    pouch: [f32; 3],
    mag_base: Option<[f32; 3]>,
    catch: [f32; 3],
) -> [f32; 3] {
    let [leave, take, home, back] = pose.hand;
    let mag = mag_base.unwrap_or(pouch);
    if t < leave {
        support
    } else if t < take {
        lerp3(support, pouch, smooth((t - leave) / (take - leave)))
    } else if t < home {
        mag
    } else if let (true, Some([on, off])) = (empty, pose.catch) {
        if t < on {
            lerp3(mag, catch, smooth((t - home) / (on - home)))
        } else if t < off {
            catch
        } else {
            lerp3(catch, support, smooth((t - off) / back))
        }
    } else {
        lerp3(mag, support, smooth((t - home) / back))
    }
}

/// The slide (a rifle's bolt) on an empty reload: locked back until it is let go at `drop`, home within a tick.
pub fn slide_empty_reload(t: f32, drop: f32) -> f32 {
    if t < drop {
        1.0
    } else {
        (1.0 - (t - drop)).max(0.0)
    }
}

// ------------------------------------------------------------------------------------------------- the forms

/// How a gun is held and handled in first person: a pistol in both hands, or a rifle in the shoulder, held by its
/// handguard. Each has its poses, its tracks, the kick of a shot and the moves of the hands on a reload.
pub struct Pose {
    pub hip_pos: [f32; 3],
    pub hip_rot: [f32; 3],
    pub ads_pos: [f32; 3],
    /// Aimed through a red dot, its window where the sights' notch would be.
    pub ads_optic_pos: [f32; 3],
    pub ads_rot: [f32; 3],
    pub sprint_pos: [f32; 3],
    pub sprint_rot: [f32; 3],
    pub reload_tactical: &'static [Key],
    pub reload_empty: &'static [Key],
    pub rack: &'static [Key],
    pub single: &'static [Key],
    pub check: &'static [Key],
    pub inspect: &'static [Key],
    pub equip: &'static [Key],
    /// A shot's kick of the gun in the hands: back, up (blocks), the muzzle up (degrees); and of the view
    /// (degrees).
    pub recoil: [f32; 3],
    pub shake: f32,
    /// The old magazine on a reload: let go (ticks in), how fast it falls out (texels a tick, and a tick squared),
    /// gone past (texels).
    pub drop: [f32; 4],
    /// The new magazine's way in: texels down its well and to the gun's left, from when the hand has it.
    pub new_mag: &'static [(f32, [f32; 3])],
    /// The left hand on a reload: off the gun (ticks in), the new magazine in it, the magazine home, and the ticks
    /// it takes back to the gun.
    pub hand: [f32; 4],
    /// Where it fetches the new magazine (view space); `None`: where the new magazine first is, below the view.
    pub pouch: Option<[f32; 3]>,
    /// A rifle's empty reload: the left hand on the bolt catch from, and away (ticks in); when the slide (or the
    /// bolt) goes home.
    pub catch: Option<[f32; 2]>,
    pub slide_drop: f32,
    /// The right hand works the charging handle (a rifle's), where a pistol's slide is racked by the left.
    pub rack_right: bool,
    /// How far a magazine check draws the magazine out, against a pistol's.
    pub check_pull: f32,
    /// A case's flight out of the port (blocks a tick): to the right, up, back.
    pub eject: [f32; 3],
}

pub const PISTOL: Pose = Pose {
    hip_pos: HIP_POS,
    hip_rot: HIP_ROT,
    ads_pos: ADS_POS,
    ads_optic_pos: ADS_POS,
    ads_rot: ADS_ROT,
    sprint_pos: SPRINT_POS,
    sprint_rot: SPRINT_ROT,
    reload_tactical: RELOAD_TACTICAL,
    reload_empty: RELOAD_EMPTY,
    rack: RACK,
    single: SINGLE,
    check: CHECK,
    inspect: INSPECT,
    equip: EQUIP,
    recoil: [0.028, 0.006, 7.0],
    shake: 0.9,
    drop: [6.0, 1.1, 0.42, 40.0],
    new_mag: &[(8.0, [26.0, -3.0, 0.0]), (13.0, [11.0, -1.5, 0.0]), (15.5, [2.0, 0.0, 0.0]), (17.0, [0.0; 3])],
    hand: [3.0, 8.0, 17.5, 4.5],
    pouch: Some(POUCH),
    catch: None,
    slide_drop: SLIDE_DROP,
    rack_right: false,
    check_pull: 1.0,
    eject: [0.045, 0.04, 0.012],
};

/// The rifle as a magazine is changed: kept near the shoulder, the muzzle a little up and the gun canted clockwise
/// (its well turned to the left hand), moved right as the cant swings the grip about the sight, so the right hand
/// stays low on the right, the stock out of the face, and the well low in the middle of the view.
const TILT: [f32; 6] = [0.06, 0.03, -0.07, 0.0, 15.0, -30.0];
/// Held there, drifting a hair while the hand works.
const TILT_HOLD: [f32; 6] = [0.06, 0.032, -0.07, -0.5, 15.5, -31.0];
/// On the way up: the first heave, the gun starting to roll (the motion flows through it).
const LIFT: [f32; 6] = [0.025, 0.01, -0.03, 0.0, 7.0, -12.0];
/// The new magazine slapped home: the push jolts the gun up, and it comes back a little past where it was.
const SEATED: [f32; 6] = [0.06, 0.03, -0.068, 0.0, 16.5, -29.0];
const REBOUND: [f32; 6] = [0.06, 0.015, -0.071, 0.0, 14.0, -31.0];
/// A bullpup's magazine is behind its grip, under the cheek: for its change the gun is also lifted and pushed out,
/// as far as the rifle's tilt has gone (`k`, that track's offset now).
pub fn bullpup_lift(k: [f32; 6]) -> [f32; 6] {
    const MORE: [f32; 6] = [-0.03, 0.15, -0.19, 28.0, 18.0, 10.0];
    let f = (k[5] / TILT[5]).clamp(0.0, 1.2);
    MORE.map(|v| v * f)
}

/// Back in the shoulder a little past rest, the weight settling.
const OVERSHOOT: [f32; 6] = [-0.004, -0.007, 0.004, 1.5, -3.0, -2.5];
const AT_HANDLE: [f32; 6] = [-0.01, 0.0, -0.08, 4.0, 7.0, 9.0];
const Z6: [f32; 6] = [0.0; 6];

pub const RIFLE: Pose = Pose {
    hip_pos: [0.07, -0.062, -0.145],
    hip_rot: [3.5, 1.5, -2.5],
    ads_pos: [0.0, 0.0, -0.15],
    ads_optic_pos: [0.0, 0.0, -0.14],
    ads_rot: [0.0, 0.0, 0.0],
    sprint_pos: [-0.04, 0.02, -0.06],
    sprint_rot: [40.0, -10.0, 30.0],
    // The old magazine out at 5, the new one home at 19.5: the gun heaves up and rolls over, holds, gives under the
    // slap of the new magazine and comes back, then settles into the shoulder a little past rest.
    reload_tactical: &[
        (0.0, Z6),
        (3.0, LIFT),
        (6.5, TILT),
        (16.0, TILT_HOLD),
        (18.8, SEATED),
        (19.8, REBOUND),
        (21.5, TILT),
        (27.5, OVERSHOOT),
        (34.0, Z6),
    ],
    // The same, then the left hand on the bolt catch (an AK's charging handle): the gun rolls into the hand, jolts
    // as the bolt slams home at 25, and settles.
    reload_empty: &[
        (0.0, Z6),
        (3.0, LIFT),
        (6.5, TILT),
        (16.0, TILT_HOLD),
        (18.8, SEATED),
        (19.8, REBOUND),
        (21.5, TILT),
        (24.5, [0.058, 0.022, -0.07, 1.0, 15.0, -34.0]),
        (25.6, [0.06, 0.012, -0.066, 0.5, 12.5, -29.0]),
        (27.5, TILT),
        (35.0, OVERSHOOT),
        (42.0, Z6),
    ],
    rack: &[
        (0.0, Z6),
        (5.0, AT_HANDLE),
        (8.0, [-0.01, 0.002, -0.074, 4.0, 7.0, 9.0]),
        (9.5, [-0.01, -0.004, -0.08, 4.0, 4.0, 8.0]),
        (16.0, Z6),
    ],
    single: &[
        (0.0, Z6),
        (5.0, AT_HANDLE),
        (8.5, [-0.01, 0.002, -0.074, 4.0, 7.0, 9.0]),
        (12.0, [0.0, 0.05, -0.08, -25.0, 5.0, 15.0]),
        (21.0, [0.0, 0.052, -0.08, -25.0, 5.5, 16.0]),
        (23.0, TILT),
        (23.7, [0.06, 0.03, -0.068, 0.0, 16.5, -29.0]),
        (25.0, TILT),
        (30.0, Z6),
    ],
    check: &[
        (0.0, Z6),
        (6.0, TILT),
        (26.0, TILT_HOLD),
        (29.0, [0.06, 0.03, -0.068, 0.0, 16.5, -29.0]),
        (36.0, Z6),
    ],
    // Held out and looked over: its right side, muzzle a little up; swung up over the top to its left side; back.
    inspect: &[
        (0.0, Z6),
        (11.0, [-0.08, 0.068, -0.35, -40.0, 14.0, -24.0]),
        (24.0, [-0.08, 0.071, -0.35, -44.0, 17.0, -22.0]),
        (31.0, [-0.04, 0.095, -0.31, 2.0, 26.0, -4.0]),
        (38.0, [0.0, 0.08, -0.25, 45.0, 6.0, 22.0]),
        (50.0, [0.0, 0.083, -0.25, 49.0, 8.0, 24.0]),
        (60.0, Z6),
    ],
    // Up from below, a touch past the shoulder, settled.
    equip: &[(0.0, [0.0, -0.2, 0.05, 10.0, -40.0, 20.0]), (5.5, [0.0, 0.006, 0.0, -1.0, 3.5, -2.0]), (8.0, Z6)],
    recoil: [0.016, 0.003, 2.2],
    shake: 0.5,
    drop: [5.0, 1.4, 0.5, 80.0],
    new_mag: &[
        (10.0, [110.0, -8.0, 0.0]),
        (13.0, [52.0, -4.0, 0.0]),
        (16.5, [14.0, -1.0, 0.0]),
        (18.5, [2.0, 0.0, 0.0]),
        (19.5, [0.0; 3]),
    ],
    hand: [2.0, 10.0, 19.5, 6.5],
    pouch: None,
    catch: Some([23.5, 25.5]),
    slide_drop: 25.0,
    rack_right: true,
    check_pull: 1.7,
    eject: [0.06, 0.03, 0.006],
};

// ------------------------------------------------------------------------------------------------- the body

/// What the body does to the gun in the hands, worked out once a tick: the stride (a figure eight in step with the
/// feet), the gun lagging behind the look as a weight on a spring does, a lean into a sidestep, and the jump and the
/// landing.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Motion {
    /// Where in the stride (radians; one turn is two steps), and how big it is (1 walking, more running).
    pub phase: f32,
    pub amp: f32,
    /// How far the gun is behind the look (yaw, pitch in degrees), and how fast that changes.
    pub sway: [f32; 2],
    sway_v: [f32; 2],
    /// The roll into a sidestep (degrees).
    pub lean: f32,
    /// Up or down off its place from a jump or a landing (blocks), and how fast.
    pub drop: f32,
    drop_v: f32,
    fall: f32,
    ground: bool,
}

/// One tick of the body: blocks moved forward and to the right, up; standing on the ground; degrees the look turned
/// (yaw to the right, pitch down).
#[derive(Clone, Copy, Default, Debug)]
pub struct Moved {
    pub forward: f32,
    pub right: f32,
    pub up: f32,
    pub ground: bool,
    pub look: [f32; 2],
}

/// A walk's speed (blocks a tick): the stride at 1.
const WALK: f32 = 0.215;

impl Motion {
    pub fn step(&mut self, m: Moved) {
        let dist = m.forward.hypot(m.right);
        let target = if m.ground { (dist / WALK).min(1.6) } else { 0.0 };
        self.amp += (target - self.amp) * if target > self.amp { 0.3 } else { 0.18 };
        // As far through the stride as the game's own view bob goes (walked distance × 0.6 × π a turn's half).
        if m.ground {
            self.phase = (self.phase + dist * 0.6 * std::f32::consts::PI) % std::f32::consts::TAU;
        }
        // The hands follow the look but the gun's weight lags: pushed back by part of each turn, pulled home.
        for i in 0..2 {
            let turn = if m.look[i].is_finite() { m.look[i].clamp(-40.0, 40.0) } else { 0.0 };
            self.sway[i] += turn * 0.16;
            self.sway_v[i] = (self.sway_v[i] - self.sway[i] * 0.24) * 0.5;
            self.sway[i] = (self.sway[i] + self.sway_v[i]).clamp(-7.0, 7.0);
        }
        let lean = -(m.right / WALK).clamp(-1.3, 1.3) * 2.6;
        self.lean += (lean - self.lean) * 0.2;
        // Rising the gun sags, falling it floats; the landing knocks it down, and it springs back.
        let float = if m.ground { 0.0 } else { (-m.up * 0.035).clamp(-0.012, 0.014) };
        if m.ground && !self.ground {
            self.drop_v -= (-self.fall).clamp(0.0, 1.2) * 0.022;
        }
        self.drop_v = (self.drop_v + (float - self.drop) * 0.24) * 0.66;
        self.drop += self.drop_v;
        self.ground = m.ground;
        self.fall = m.up;
    }
}

/// The gun's offset (as the tracks': view space, then yaw, pitch, roll) between the ticks `a` and `b`, `t` of the
/// way: less aimed (the body braces), more running.
/// `stride` scales the stride's own bob: the game's view bob, when it is on, already moves the hands with the feet.
pub fn motion_offset(a: &Motion, b: &Motion, t: f32, aim: f32, sprint: f32, stride: f32) -> [f32; 6] {
    let tau = std::f32::consts::TAU;
    let pb = if b.phase < a.phase - 1.0 { b.phase + tau } else { b.phase };
    let phase = lerp(a.phase, pb, t);
    let amp = lerp(a.amp, b.amp, t) * (1.0 - 0.82 * aim) * (1.0 + 0.9 * sprint) * stride;
    let sway = [lerp(a.sway[0], b.sway[0], t), lerp(a.sway[1], b.sway[1], t)];
    let held = 1.0 - 0.55 * aim;
    let (lean, drop) = (lerp(a.lean, b.lean, t), lerp(a.drop, b.drop, t));
    let (s, c2) = (phase.sin(), (2.0 * phase).cos());
    [
        s * 0.0045 * amp - sway[0] * 0.0016 * held,
        -(1.0 - c2) * 0.0026 * amp + sway[1] * 0.0011 * held + drop,
        0.0,
        s * 0.7 * amp + sway[0] * held,
        c2 * 0.45 * amp + sway[1] * held + drop * 70.0,
        s * 1.3 * amp + sway[0] * 0.45 * held + lean * (1.0 - 0.6 * aim),
    ]
}

/// How hard a gun kicks against the M4A1 (a rifle) or the Glock 19 (a pistol), from what its shot does.
pub fn kick_of(rifle: bool, damage: f32, pellets: u32) -> f32 {
    let base = if rifle { 11.0 } else { 5.0 };
    (damage * pellets.max(1) as f32 / base).powf(0.7).clamp(0.55, 2.4)
}

// ------------------------------------------------------------------------------------------------- matrices

/// A 4x4 matrix (row-major), applied to column vectors: what the draw context's pose stack holds, kept alongside it
/// so the code knows where model points end up (the hands, the ejection port, the muzzle).
#[derive(Clone, Copy, Debug)]
pub struct M4(pub [[f32; 4]; 4]);

impl M4 {
    pub const IDENTITY: M4 = M4([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);

    pub fn mul(&self, o: &M4) -> M4 {
        let mut r = [[0.0f32; 4]; 4];
        for (i, row) in r.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = (0..4).map(|k| self.0[i][k] * o.0[k][j]).sum();
            }
        }
        M4(r)
    }

    pub fn translation(v: [f32; 3]) -> M4 {
        let mut m = M4::IDENTITY;
        m.0[0][3] = v[0];
        m.0[1][3] = v[1];
        m.0[2][3] = v[2];
        m
    }

    pub fn scaling(s: [f32; 3]) -> M4 {
        let mut m = M4::IDENTITY;
        m.0[0][0] = s[0];
        m.0[1][1] = s[1];
        m.0[2][2] = s[2];
        m
    }

    /// Counterclockwise seen from the axis' positive end, as `Axis.rotationDegrees` turns.
    pub fn rotation(axis: [f32; 3], degrees: f32) -> M4 {
        let n = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt().max(1e-6);
        let (x, y, z) = (axis[0] / n, axis[1] / n, axis[2] / n);
        let (s, c) = degrees.to_radians().sin_cos();
        let t = 1.0 - c;
        M4([
            [c + x * x * t, x * y * t - z * s, x * z * t + y * s, 0.0],
            [y * x * t + z * s, c + y * y * t, y * z * t - x * s, 0.0],
            [z * x * t - y * s, z * y * t + x * s, c + z * z * t, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    pub fn point(&self, p: [f32; 3]) -> [f32; 3] {
        let m = &self.0;
        [
            m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3],
            m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3],
            m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3],
        ]
    }
}

/// The angles that turn a box's +y axis to point along `d`: about y, then about x.
pub fn aim_y_along(d: [f32; 3]) -> (f32, f32) {
    let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-6);
    let d = [d[0] / n, d[1] / n, d[2] / n];
    let a = d[1].clamp(-1.0, 1.0).acos().to_degrees();
    let b = d[0].atan2(d[2]).to_degrees();
    (b, a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-4)
    }

    #[test]
    fn a_quarter_turn_about_y_takes_x_to_minus_z() {
        let m = M4::rotation([0.0, 1.0, 0.0], 90.0);
        assert!(close(m.point([1.0, 0.0, 0.0]), [0.0, 0.0, -1.0]));
    }

    #[test]
    fn aim_y_along_points_the_box_where_asked() {
        let d = [0.3, -0.4, 0.5];
        let (b, a) = aim_y_along(d);
        let m = M4::rotation([0.0, 1.0, 0.0], b).mul(&M4::rotation([1.0, 0.0, 0.0], a));
        let y = m.point([0.0, 1.0, 0.0]);
        let n = (0.09f32 + 0.16 + 0.25).sqrt();
        assert!(close(y, [0.3 / n, -0.4 / n, 0.5 / n]));
    }

    #[test]
    fn tracks_hold_past_their_ends_and_ease_between() {
        assert_eq!(track(-1.0, RELOAD_TACTICAL)[3], 0.0);
        assert_eq!(track(99.0, RELOAD_TACTICAL)[3], 0.0);
        let mid = track(2.5, RELOAD_TACTICAL)[3];
        assert!(mid > 0.0 && mid < 18.0);
    }

    #[test]
    fn tracks_pass_through_their_keys_flow_through_the_middle_ones_and_never_overshoot() {
        let keys: &[(f32, [f32; 3])] = &[(0.0, [0.0; 3]), (4.0, [2.0, 0.0, 0.0]), (8.0, [10.0, 0.0, 0.0])];
        for (t, v) in keys {
            assert!((track3(*t, keys)[0] - v[0]).abs() < 1e-5);
        }
        // Two keys alone ease exactly as smoothstep did.
        let two: &[(f32, [f32; 3])] = &[(0.0, [0.0; 3]), (10.0, [4.0, 0.0, 0.0])];
        assert!((track3(3.0, two)[0] - 4.0 * smooth(0.3)).abs() < 1e-5);
        // Through a key the motion keeps going (no stop at 4), and it stays within its keys.
        let speed = |t: f32| (track3(t + 0.01, keys)[0] - track3(t - 0.01, keys)[0]) / 0.02;
        assert!(speed(4.0) > 0.5);
        let mut last = 0.0;
        for i in 0..=80 {
            let v = track3(i as f32 * 0.1, keys)[0];
            assert!(v >= last - 1e-5 && v <= 10.0 + 1e-5);
            last = v;
        }
        // At a turning point it comes to rest.
        let bump: &[(f32, [f32; 3])] = &[(0.0, [0.0; 3]), (4.0, [3.0, 0.0, 0.0]), (8.0, [0.0; 3])];
        assert!(track3(4.3, bump)[0] <= 3.0 && track3(3.7, bump)[0] <= 3.0);
    }

    #[test]
    fn a_shot_kicks_springs_back_a_little_past_rest_and_settles() {
        assert_eq!(recoil(-1.0), 0.0);
        assert_eq!(recoil(0.0), 0.0);
        let peak = (1..40).map(|i| recoil(i as f32 * 0.05)).fold(0.0f32, f32::max);
        assert!((0.6..0.8).contains(&peak), "the kick keeps its height: {peak}");
        assert!(recoil(4.0) < 0.0 && recoil(4.0) > -0.15 * peak);
        assert!(recoil(8.5).abs() < 0.01 && recoil(20.0) == 0.0);
    }

    #[test]
    fn walking_bobs_the_gun_turning_drags_it_and_standing_still_settles_it() {
        let mut m = Motion::default();
        let walk = Moved { forward: 0.215, ground: true, ..Default::default() };
        let mut ys = Vec::new();
        for _ in 0..60 {
            let a = m;
            m.step(walk);
            ys.push(motion_offset(&a, &m, 0.5, 0.0, 0.0, 1.0)[1]);
        }
        let (lo, hi) = ys[20..].iter().fold((1.0f32, -1.0f32), |(l, h), &y| (l.min(y), h.max(y)));
        assert!(hi - lo > 0.003 && hi - lo < 0.02, "a stride's bob: {lo}..{hi}");
        // Aimed, much less.
        let aimed = motion_offset(&m, &m, 0.0, 1.0, 0.0, 1.0);
        let hip = motion_offset(&m, &m, 0.0, 0.0, 0.0, 1.0);
        assert!(aimed[5].abs() <= hip[5].abs() * 0.5 + 1e-4);
        // A turn to the right leaves the muzzle behind to the left (positive yaw), then it comes home.
        let mut m = Motion::default();
        m.step(Moved { ground: true, look: [20.0, 0.0], ..Default::default() });
        assert!(m.sway[0] > 1.0);
        for _ in 0..40 {
            m.step(Moved { ground: true, ..Default::default() });
        }
        assert!(m.sway[0].abs() < 0.05 && m.amp < 0.01);
        // A landing knocks it down, and it springs back.
        let mut m = Motion::default();
        m.step(Moved { up: -0.6, ground: false, ..Default::default() });
        m.step(Moved { ground: true, ..Default::default() });
        assert!(m.drop < -0.004);
        for _ in 0..40 {
            m.step(Moved { ground: true, ..Default::default() });
        }
        assert!(m.drop.abs() < 0.001);
    }

    #[test]
    fn heavier_rounds_kick_harder() {
        assert!((kick_of(true, 11.0, 1) - 1.0).abs() < 1e-5);
        assert!(kick_of(true, 34.0, 1) > 2.0 && kick_of(true, 5.0, 1) < 0.7);
        assert!(kick_of(false, 11.0, 1) > 1.5);
    }

    #[test]
    fn the_slide_locks_on_the_last_round() {
        assert_eq!(slide_cycle(3.0, true), 1.0);
        assert_eq!(slide_cycle(3.0, false), 0.0);
    }

    #[test]
    fn a_pistol_reload_moves_the_left_hand_as_it_always_did() {
        // support until 3, to the pouch by 8, under the magazine until 17.5, back by 22
        let (support, base, catch) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 9.0]);
        let at = |t: f32, empty: bool| left_hand(t, &PISTOL, empty, support, POUCH, Some(base), catch);
        assert!(close(at(2.0, false), support));
        assert!(close(at(8.0 - 1e-4, true), POUCH) || close(at(8.0, false), base));
        assert!(close(at(12.0, true), base));
        assert!(close(at(30.0, true), support), "a pistol's empty reload never goes for a bolt catch");
        assert_eq!(old_mag_drop(5.0, &PISTOL), Some(0.0));
        assert_eq!(new_mag(17.0, &PISTOL), Some([0.0, 0.0]));
    }

    #[test]
    fn a_rifle_lets_its_bolt_go_on_an_empty_reload() {
        let (support, base, catch) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 9.0]);
        let at = |t: f32, empty: bool| left_hand(t, &RIFLE, empty, support, [5.0; 3], Some(base), catch);
        assert!(close(at(24.5, true), catch));
        assert!(!close(at(24.5, false), catch));
        assert!(close(at(40.0, true), support) && close(at(40.0, false), support));
        // The bolt stays back until the catch is pressed, then runs home within a tick.
        assert_eq!(slide_empty_reload(RIFLE.slide_drop - 0.1, RIFLE.slide_drop), 1.0);
        assert_eq!(slide_empty_reload(RIFLE.slide_drop + 1.0, RIFLE.slide_drop), 0.0);
        let [on, off] = RIFLE.catch.unwrap();
        assert!(on < RIFLE.slide_drop && RIFLE.slide_drop < off);
        // The new magazine comes from well below the gun, and is home when the hand lets it go.
        assert!(new_mag_start(&RIFLE)[0] > 60.0);
        assert_eq!(new_mag(RIFLE.hand[2], &RIFLE), Some([0.0, 0.0]));
    }

    #[test]
    fn every_track_starts_and_ends_at_rest() {
        for pose in [&PISTOL, &RIFLE] {
            for keys in [pose.reload_tactical, pose.reload_empty, pose.rack, pose.single, pose.check, pose.inspect] {
                assert_eq!(keys[0].1, [0.0; 6]);
                assert_eq!(keys[keys.len() - 1].1, [0.0; 6]);
                assert!(keys.windows(2).all(|w| w[0].0 < w[1].0));
            }
        }
    }
}
