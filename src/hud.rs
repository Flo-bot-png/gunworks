//! The HUD: nothing while shooting, as in DayZ: no crosshair, no counter, no hints. Only what a look at the
//! magazine finds (middle mouse).
use mod_api::*;

use crate::client::client;

pub const LAYER: &str = "gunworks:hud";

/// English, should the language file not have a line.
fn english(key: &str) -> &'static str {
    match key {
        "check.gunworks.rounds" => "%s rounds in the magazine",
        "check.gunworks.one" => "1 round in the magazine",
        "check.gunworks.empty" => "Magazine empty",
        "check.gunworks.none" => "No magazine",
        "check.gunworks.chambered" => "round chambered",
        "check.gunworks.chamber_empty" => "chamber empty",
        "check.gunworks.loose" => "%s rounds",
        "check.gunworks.halves" => "%s + %s rounds in the two halves",
        "item.gunworks.glock19" => "Glock 19",
        "item.gunworks.glock19_desert" => "Glock 19 (Desert)",
        "item.gunworks.glock17" => "Glock 17",
        "item.gunworks.p320" => "SIG Sauer P320",
        "item.gunworks.m1911" => "Colt 1911",
        "item.gunworks.fnx45" => "FN FNX-45 Tactical",
        "item.gunworks.python" => "Colt Python",
        "item.gunworks.deagle" => "Desert Eagle",
        "item.gunworks.m4a1" => "M4A1",
        "hud.gunworks.auto" => "Full auto",
        "hud.gunworks.semi" => "Semi-auto",
        "hud.gunworks.burst" => "Burst",
        "hud.gunworks.zero" => "Zeroed %s m",
        "hud.gunworks.zoom" => "Zoom %sx",
        "check.gunworks.cylinder" => "%s rounds in the cylinder",
        "panel.gunworks.cylinder" => "Cylinder",
        "panel.gunworks.barrels" => "Barrels",
        "panel.gunworks.fixed_magazine" => "Magazine (fixed)",
        "panel.gunworks.no_fit" => "Doesn't fit this gun",
        "panel.gunworks.magazine" => "Magazine",
        "panel.gunworks.optic" => "Optic",
        "panel.gunworks.muzzle" => "Muzzle",
        "panel.gunworks.rail" => "Rail",
        "panel.gunworks.chamber" => "Chamber",
        "panel.gunworks.empty" => "empty",
        "panel.gunworks.take" => "Click: take it off",
        "panel.gunworks.put" => "Click with one on the cursor, or click to take one from your inventory",
        "panel.gunworks.rounds" => "%s rounds",
        "panel.gunworks.chambered" => "round chambered",
        _ => "",
    }
}

pub fn say(host: &dyn ClientHost, key: &str) -> String {
    host.translate(key).filter(|s| s != key).unwrap_or_else(|| english(key).to_owned())
}

fn fade(now: f32, from: f32, to: f32) -> f32 {
    ((now - from) / 4.0).min((to - now) / 6.0).clamp(0.0, 1.0)
}

pub fn draw(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let (now, readout, mode, zero, zero_note) = client(|c| (c.tick as f32, c.readout, c.mode_note, c.zero_now, c.zero_note));
    let zero_line = zero.map(|z| say(host, "hud.gunworks.zero").replace("%s", &z.to_string()));
    let (zoom_note, zoom_now) = client(|c| (c.zoom_note, c.zoom_now()));
    let zoom_line = say(host, "hud.gunworks.zoom").replace("%s", &format!("{zoom_now}"));
    let [w, h] = draw.size();

    // Behind the goggles: the green tubes' view under everything else.
    crate::nv_view::draw_goggles(draw);

    // At a magnified scope's eyepiece: the screen black round its glass, its reticle over the view.
    if let Some(o) = client(|c| c.scoped()) {
        let side = h;
        let x0 = (w - side) / 2.0;
        // A night scope's grain first: the black round the glass covers where its tiles run over.
        if o.scope == crate::guns::Scope::Night {
            crate::nv_view::draw_scope_grain(draw, x0, side);
        }
        draw.fill([0.0, 0.0, x0 + 1.0, h], 0xFF00_0000);
        draw.fill([x0 + side - 1.0, 0.0, w - (x0 + side) + 1.0, h], 0xFF00_0000);
        let reticle = match o.scope {
            crate::guns::Scope::Chevron => "gunworks:scope_chevron",
            crate::guns::Scope::Duplex => "gunworks:scope_duplex",
            _ => "gunworks:scope_night",
        };
        let _ = draw.sprite(reticle, [0.0, 0.0, 512.0, 512.0], [x0, 0.0, side, side], None);
        let _ = draw.sprite("gunworks:scope_mask", [0.0, 0.0, 512.0, 512.0], [x0, 0.0, side, side], None);
        // The zero, small at the glass's lower right, as DayZ shows it.
        if let Some(line) = &zero_line {
            let lw = draw.text_width(line);
            draw.text(line, [x0 + side * 0.82 - lw, h * 0.78], 0xC0F0_F0E8, true);
        }
        // The magnification, under it while the wheel was just turned.
        if let Some(at) = zoom_note {
            let a = fade(now, at - 4.0, at + crate::client::MODE_NOTE);
            if a > 0.0 {
                let lw = draw.text_width(&zoom_line);
                let col = (((a * 200.0) as u32).max(5) << 24) | 0x00F0_F0E8;
                draw.text(&zoom_line, [x0 + side * 0.82 - lw, h * 0.78 + 11.0], col, true);
            }
        }
        return;
    }

    // The wheel's magnification on sights, as it was just turned.
    if let Some(at) = zoom_note {
        let a = fade(now, at - 4.0, at + crate::client::MODE_NOTE);
        if a > 0.0 {
            let lw = draw.text_width(&zoom_line);
            let col = (((a * 235.0) as u32).max(5) << 24) | 0x00F0_F0E8;
            draw.text(&zoom_line, [(w - lw) / 2.0, h * 0.72], col, true);
        }
    }

    // The zeroing, as it was just turned (or tried past its end).
    if let (Some(at), Some(line)) = (zero_note, &zero_line) {
        let a = fade(now, at - 4.0, at + crate::client::MODE_NOTE);
        if a > 0.0 {
            let lw = draw.text_width(line);
            let col = (((a * 235.0) as u32).max(5) << 24) | 0x00F0_F0E8;
            draw.text(line, [(w - lw) / 2.0, h * 0.62 - 12.0], col, true);
        }
    }

    // The fire selector, as it was just set.
    if let Some((at, mode)) = mode {
        let a = fade(now, at - 4.0, at + crate::client::MODE_NOTE);
        if a > 0.0 {
            let line = say(host, match mode {
                crate::guns::FireMode::Semi => "hud.gunworks.semi",
                crate::guns::FireMode::Burst => "hud.gunworks.burst",
                crate::guns::FireMode::Auto => "hud.gunworks.auto",
            });
            let lw = draw.text_width(&line);
            let col = (((a * 235.0) as u32).max(5) << 24) | 0x00F0_F0E8;
            draw.text(&line, [(w - lw) / 2.0, h * 0.62 + if readout.is_some() { 12.0 } else { 0.0 }], col, true);
        }
    }

    // The magazine check.
    if let Some(r) = readout {
        let a = fade(now, r.from, r.to);
        if a > 0.0 {
            let count = match r.mag {
                _ if r.halves.is_some() => {
                    let (a, b) = r.halves.unwrap_or_default();
                    say(host, "check.gunworks.halves").replacen("%s", &a.to_string(), 1).replacen("%s", &b.to_string(), 1)
                }
                None => say(host, "check.gunworks.none"),
                Some(n) if r.cylinder => say(host, "check.gunworks.cylinder").replace("%s", &n.to_string()),
                Some(n) if r.loose => say(host, "check.gunworks.loose").replace("%s", &n.to_string()),
                Some(0) => say(host, "check.gunworks.empty"),
                Some(1) => say(host, "check.gunworks.one"),
                Some(n) => say(host, "check.gunworks.rounds").replace("%s", &n.to_string()),
            };
            let line = if r.loose || r.cylinder {
                count
            } else {
                let chamber = say(host, if r.chamber { "check.gunworks.chambered" } else { "check.gunworks.chamber_empty" });
                format!("{count} · {chamber}")
            };
            let lw = draw.text_width(&line);
            let col = (((a * 235.0) as u32).max(5) << 24) | 0x00F0_F0E8;
            draw.text(&line, [(w - lw) / 2.0, h * 0.62], col, true);
        }
    }
}
