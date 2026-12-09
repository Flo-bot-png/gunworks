# Gunworks

> **Still in development.** Gunworks is playable, but expect bugs, balance changes and unfinished parts.
> Bugs and ideas are welcome on the [Sunrise Mods Feedback Discord](https://discord.gg/JehncA3fuQ).

Real guns, attachments and DayZ-style military gear for [Sunrise](https://github.com/sunrise-org/sunrise)
(Minecraft Java 26.3). Install it on the server **and** on every client.

## Guns
- **Pistols:** Glock 19 and 17, SIG P320, Colt 1911, FNX-45, Desert Eagle, Colt Python
- **Rifles:** M4A1, M16A2, AKM, AK-74, AK-101, SCAR-L/H, FN FAL, AUG A1/A3, G36, M14, SKS, Dragunov SVD
- **Bolt actions:** Mosin-Nagant, Zastava M70, CZ 550, CZ 527, AWM .338, Barrett M82 .50
- **Shotguns:** Saiga-12K, Baikal MP-133 pump, MP-43 double
- **Break-action rifles:** Blaser BBF 95, Baikal MP-18
- **SMGs:** MP5K, UMP45, Beretta PM12

3D models in both hands with working slides, bolts, pumps and breaking barrels; aiming down the sights; semi, burst
(M16A2) and full auto; scopes with mouse-wheel zoom; real magazines, and fixed magazines loaded round by round;
buckshot; ballistic bullets that drop and drift per calibre.

## Controls
| Key | Action |
|---|---|
| Left click | fire |
| Right click | aim down the sights |
| Middle click | check the magazine |
| R | reload; hold R with a magazine in hand to load it |
| X | fire mode |
| Page Up / Page Down | zeroing (DayZ style, 50 m steps) |
| Mouse wheel (scoped) | zoom |
| Z | laser on/off |
| I | inspect the weapon |
| H | gear window |
| Y | night vision goggles up/down |

All keys can be changed under Options → Controls → Gunworks. Attachments go on in the weapon panel beside the
inventory.

## Gear
Ballistic helmet, plate carriers, chest rig, belt, backpacks with pouches and holsters that add inventory room, and
night vision (goggles and the Starlight scope) running on 9V batteries.

## Getting things
Guns, magazines and attachments are found in chests: pistols in villages, the strongest guns in End Cities.
Ammunition and batteries are crafted.

## Files and network
- No network use besides the game's own connection to the server, and no data collected.
- While in development, it writes a diagnostic log `gunworks-debug.txt` in the game (or server) folder, at most
  512 KB, started afresh when full.
- For the first-person arms it reads your skin from the game's own skin cache (`assets/skins/`).

## Building
A native Sunrise mod: `cargo sunrise-mod check`, `cargo test`, `cargo sunrise-mod build`. The models, textures, sounds
and the generated `src/*_gen.rs` tables come from generator scripts and are not meant to be edited by hand.

## Licence
[MIT](LICENSE), © 2026 Galaxis_Boarder.
