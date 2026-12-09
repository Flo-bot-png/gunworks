//! The player's own arms in first person: their skin on vanilla's arm (and sleeve), in place of the gloves.
//!
//! The server reads the skin from the player's profile (`textures`, as the session server signed it) when they log
//! in and tells their client its texture hash and arm width. The client finds the skin where the game cached it
//! (`assets/skins/`, named as vanilla names it: the SHA-1 of the hash's UTF-16 code units), or, given one,
//! `gunworks-skin.png` in the game folder; decodes it, hands it to the game as a dynamic texture, and draws
//! vanilla's arm models (`minecraft:player#main`, or the slim one) with it. With no skin found, the gloves stay.
use std::sync::Mutex;

use mod_api::*;

/// The dynamic texture the skin is uploaded as.
pub const TEXTURE: &str = "gunworks:player_skin";
/// A skin the player picked for the arms, in the game folder: used before the profile's.
const OVERRIDE: &str = "gunworks-skin.png";

#[derive(Default)]
struct Skin {
    /// The profile's skin as the server told it: its texture hash, and slim arms.
    told: Option<(String, bool)>,
    /// What was last looked for (the hash, or "" for the override alone), so a missing file is not read every tick.
    tried: Option<String>,
    /// The skin is uploaded: the arms to draw it with (right, left), with their sleeves.
    arms: Option<Arms>,
}

#[derive(Clone)]
pub struct Arms {
    pub right: ModelPart,
    pub left: ModelPart,
    pub slim: bool,
}

static SKIN: Mutex<Option<Skin>> = Mutex::new(None);

fn skin<R>(f: impl FnOnce(&mut Skin) -> R) -> R {
    let mut guard = SKIN.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Skin::default))
}

/// The arms to draw the skin with, once it is uploaded.
pub fn arms() -> Option<Arms> {
    skin(|s| s.arms.clone())
}

// ------------------------------------------------------------------------------------------------ the server

/// What the server tells a client: `hash;slim` (`slim` 1 or 0).
pub fn told(player: PlayerRef, host: &dyn ServerHost) -> Option<String> {
    let profile = player.profile(host)?;
    let textures = profile.properties().find(|p| p.name == "textures")?;
    let json = String::from_utf8(base64(textures.value)?).ok()?;
    let (url, slim) = skin_of(&json)?;
    let hash = texture_hash(&url)?;
    Some(format!("{hash};{}", slim as u8))
}

/// The skin's URL and whether its model is slim, from the decoded `textures` JSON.
fn skin_of(json: &str) -> Option<(String, bool)> {
    let at = json.find("\"SKIN\"")?;
    let rest = &json[at..];
    // The skin's own object ends where the cape's (or the textures') starts.
    let end = rest[1..].find("\"CAPE\"").map_or(rest.len(), |i| i + 1);
    let skin = &rest[..end];
    let u = skin.find("\"url\"")?;
    let after = &skin[u + 5..];
    let open = after.find('"')? + 1;
    let close = after[open..].find('"')? + open;
    let url = after[open..close].replace("\\/", "/");
    let slim = skin.contains("\"slim\"");
    Some((url, slim))
}

/// `MinecraftProfileTexture.getHash`: the last part of the URL's path, without an extension.
fn texture_hash(url: &str) -> Option<String> {
    let path = url.split_once("://").map_or(url, |(_, r)| r);
    let path = &path[..path.find(['?', '#']).unwrap_or(path.len())];
    let name = &path[path.rfind('/').map_or(0, |i| i + 1)..];
    let name = &name[..name.rfind('.').unwrap_or(name.len())];
    (!name.is_empty()).then(|| name.to_owned())
}

// ------------------------------------------------------------------------------------------------ the client

/// The server's word on the skin.
pub fn on_told(value: &str) {
    let mut parts = value.splitn(2, ';');
    let hash = parts.next().unwrap_or("").to_owned();
    let slim = parts.next() == Some("1");
    crate::debug::note(format!("skin: told {hash} (slim {slim})"));
    skin(|s| {
        s.told = (!hash.is_empty()).then_some((hash, slim));
    });
}

/// Leaving a world: a new one may tell another skin.
pub fn reset() {
    skin(|s| {
        s.told = None;
        s.tried = None;
    });
}

/// Once a tick: finds, decodes and uploads the skin when there is a new one to look for.
pub fn tick(host: &mut dyn ClientHost) {
    let (wanted, slim) = skin(|s| match &s.told {
        Some((hash, slim)) => (hash.clone(), *slim),
        None => (String::new(), false),
    });
    if skin(|s| s.tried.as_deref() == Some(wanted.as_str())) {
        return;
    }
    skin(|s| s.tried = Some(wanted.clone()));
    let dir = std::env::current_dir().unwrap_or_default();
    let mut files = vec![dir.join(OVERRIDE)];
    if !wanted.is_empty() {
        let name = sha1_hex_utf16(&wanted);
        files.push(dir.join("assets").join("skins").join(&name[..2]).join(&name));
    }
    let Some((file, (w, h, rgba))) =
        files.iter().find_map(|f| std::fs::read(f).ok().and_then(|b| png_rgba(&b)).map(|img| (f.clone(), img)))
    else {
        crate::debug::note(format!("skin: none found for {wanted:?}"));
        return;
    };
    let Some(rgba) = as_modern_skin(w, h, rgba) else {
        crate::debug::note(format!("skin: {} is {w}x{h}, not a skin", file.display()));
        return;
    };
    let Ok(id) = Identifier::parse(TEXTURE) else { return };
    let made = match host.update_dynamic_texture(&id, 64, 64, &rgba) {
        Ok(()) => Ok(()),
        Err(_) => host.create_dynamic_texture(&id, 64, 64, 1, &rgba),
    };
    if let Err(e) = made {
        crate::debug::note(format!("skin: texture refused: {e:?}"));
        return;
    }
    let layer = if slim { "minecraft:player_slim#main" } else { "minecraft:player#main" };
    let Some(model) = host.bake_layer(layer) else {
        crate::debug::note(format!("skin: no model layer {layer}"));
        return;
    };
    let arm = |name: &str| {
        let mut part = model.get_child(name).cloned()?;
        // At rest, at the model's origin: the rig places it.
        part.reset_pose();
        part.x = 0.0;
        part.y = 0.0;
        part.z = 0.0;
        part.x_rot = 0.0;
        part.y_rot = 0.0;
        part.z_rot = 0.0;
        Some(part)
    };
    let (Some(right), Some(left)) = (arm("right_arm"), arm("left_arm")) else {
        crate::debug::note("skin: the player model has no arms");
        return;
    };
    crate::debug::note(format!("skin: {} uploaded (slim {slim})", file.display()));
    skin(|s| s.arms = Some(Arms { right, left, slim }));
}

/// A 64x32 skin of old made a 64x64 one, enough for the arms (`SkinTextureDownloader.processLegacySkin` does it in
/// full). A 64x64 one as it is.
fn as_modern_skin(w: u32, h: u32, rgba: Vec<u8>) -> Option<Vec<u8>> {
    if w != 64 || (h != 64 && h != 32) {
        return None;
    }
    if h == 64 {
        return Some(rgba);
    }
    // The left arm takes the right arm's pixels (its 16x16 block at 40,16 copied to 32,48).
    let mut out = vec![0u8; 64 * 64 * 4];
    out[..rgba.len()].copy_from_slice(&rgba);
    for y in 0..16 {
        for x in 0..16 {
            let s = ((16 + y) * 64 + 40 + x) * 4;
            let d = ((48 + y) * 64 + 32 + x) * 4;
            let px: [u8; 4] = [out[s], out[s + 1], out[s + 2], out[s + 3]];
            out[d..d + 4].copy_from_slice(&px);
        }
    }
    Some(out)
}

// ------------------------------------------------------------------------------------------------ decoding

/// Standard base64, padding and line breaks allowed.
fn base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => return None,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// SHA-1 of `s`'s UTF-16 code units, little-endian (Guava's `hashUnencodedChars`), in hex.
fn sha1_hex_utf16(s: &str) -> String {
    let bytes: Vec<u8> = s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    sha1(&bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for block in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([block[i * 4], block[i * 4 + 1], block[i * 4 + 2], block[i * 4 + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 20];
    for (i, x) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

/// A PNG decoded to RGBA: 8 bits a sample, not interlaced; truecolour, grey or palette, with or without alpha.
fn png_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if bytes.get(..8)? != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let (mut w, mut h, mut kind, mut depth, mut interlace) = (0u32, 0u32, 0u8, 0u8, 0u8);
    let (mut idat, mut palette, mut trns) = (Vec::new(), Vec::new(), Vec::new());
    let mut at = 8;
    while at + 8 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[at..at + 4].try_into().ok()?) as usize;
        let name = &bytes[at + 4..at + 8];
        let body = bytes.get(at + 8..at + 8 + len)?;
        match name {
            b"IHDR" => {
                w = u32::from_be_bytes(body[0..4].try_into().ok()?);
                h = u32::from_be_bytes(body[4..8].try_into().ok()?);
                depth = body[8];
                kind = body[9];
                interlace = body[12];
            }
            b"PLTE" => palette = body.to_vec(),
            b"tRNS" => trns = body.to_vec(),
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        at += 12 + len;
    }
    if depth != 8 || interlace != 0 || w == 0 || h == 0 || w > 1024 || h > 1024 {
        return None;
    }
    let channels = match kind {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => return None,
    };
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&idat).ok()?;
    let stride = w as usize * channels;
    if raw.len() < (stride + 1) * h as usize {
        return None;
    }
    let mut pixels = vec![0u8; stride * h as usize];
    for y in 0..h as usize {
        let filter = raw[y * (stride + 1)];
        let line = &raw[y * (stride + 1) + 1..(y + 1) * (stride + 1)];
        for x in 0..stride {
            let a = if x >= channels { pixels[y * stride + x - channels] as i32 } else { 0 };
            let b = if y > 0 { pixels[(y - 1) * stride + x] as i32 } else { 0 };
            let c = if y > 0 && x >= channels { pixels[(y - 1) * stride + x - channels] as i32 } else { 0 };
            let add = match filter {
                0 => 0,
                1 => a,
                2 => b,
                3 => (a + b) / 2,
                4 => {
                    let p = a + b - c;
                    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                    if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
                }
                _ => return None,
            };
            pixels[y * stride + x] = (line[x] as i32 + add) as u8;
        }
    }
    let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
    for p in pixels.chunks(channels) {
        match kind {
            0 => rgba.extend_from_slice(&[p[0], p[0], p[0], 255]),
            2 => rgba.extend_from_slice(&[p[0], p[1], p[2], 255]),
            3 => {
                let i = p[0] as usize;
                let rgb = palette.get(i * 3..i * 3 + 3)?;
                rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], trns.get(i).copied().unwrap_or(255)]);
            }
            4 => rgba.extend_from_slice(&[p[0], p[0], p[0], p[1]]),
            _ => rgba.extend_from_slice(p),
        }
    }
    Some((w, h, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cache_name_is_vanillas() {
        // The cached skin of this account: assets/skins/a8/a8fb97e2...
        let hash = "b7dd6faae46e7ae5ad368eb4c8ec3e189b6694edf4df0c8767dc3b4b9841afab";
        assert_eq!(sha1_hex_utf16(hash), "a8fb97e255c229f5beb05d1263b189b2cda88897");
        assert_eq!(texture_hash(&format!("http://textures.minecraft.net/texture/{hash}")).as_deref(), Some(hash));
    }

    #[test]
    fn the_skin_and_its_model_come_out_of_the_textures() {
        let json = r#"{"timestamp":1,"textures":{"SKIN":{"url":"http://textures.minecraft.net/texture/abc","metadata":{"model":"slim"}},"CAPE":{"url":"http://x/cape"}}}"#;
        let b64 = "eyJ0ZXh0dXJlcyI6eyJTS0lOIjp7InVybCI6Imh0dHA6Ly90L2FiYyJ9fX0=";
        assert_eq!(skin_of(json), Some(("http://textures.minecraft.net/texture/abc".to_owned(), true)));
        assert_eq!(String::from_utf8(base64(b64).unwrap()).unwrap(), r#"{"textures":{"SKIN":{"url":"http://t/abc"}}}"#);
        assert_eq!(skin_of(r#"{"textures":{"SKIN":{"url":"http://t/abc"}}}"#), Some(("http://t/abc".to_owned(), false)));
    }

    #[test]
    fn a_png_decodes() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/gunworks/textures/block/gun/arms.png");
        let (w, h, rgba) = png_rgba(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(rgba.len(), (w * h * 4) as usize);
    }
}
