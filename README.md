# Toucan HUD

*Formerly Clean Vice: a drop-in upgrade that keeps the `clean-vice/` folder and
`.pengvin/config/clean-vice.toml` settings compatible.*

A dynamic minimalist HUD for PengVIn: the HUD and minimap stay out of the way while you
explore, and come back when they matter.

## Features
- **Context-aware reveal:** driving, aiming, combat, damage, wanted level, weapon and money changes.
- **Presets:** Immersive, Tactical, Cinema, and Custom.
- **Tap to peek:** bring everything back for a few seconds.
- **Peek-only minimap:** optionally never auto-reveal the minimap; only Peek or Always On shows it.
- **Mode toast:** a small label when you switch mode.
- **Subtitles stay visible:** the HUD returns while story dialogue plays (**Keep subtitles
  visible**, on by default).
- **Safety yield:** pause, cutscenes, death (Wasted) and loading always restore the normal HUD.

## Controls
| Action | Keyboard | Controller |
|---|---|---|
| Peek, or extend a peek | tap `H` | tap the peek button on its own (under 0.35 s) |
| Cycle mode: Dynamic / Always On / Always Off | double-tap `H`, or `Ctrl+H` | none; use Mod Settings |

The controller peek button is **D-Pad Down** (default), **Touchpad / View** (DualSense
touchpad click, Xbox View), or **Off**. Controller taps never change the mode, and a press
combined with another button or a trigger is ignored. The mod only watches the button, so the
title still acts on it. Touchpad / View is normally the title's map button. Both keyboard
actions can be rebound.

Keyboard and controller binds are automatically ignored while in menus, the phone, cutscenes,
or when another mod menu has input focus.

## Settings
`Pause -> Settings -> PengVIn -> Mods -> Toucan HUD`, saved to
`.pengvin/config/toucan-hud.toml` for a fresh catalog install in a `toucan-hud/` folder, or
`.pengvin/config/clean-vice.toml` for an existing `clean-vice/` install.

| Preset | Minimap | HUD & reticle | Linger | Low health | Notes |
|---|---|---|---|---|---|
| Immersive (default) | hides | hides | 3.5 s | 35% | every reveal on |
| Tactical | hides | stays | 2.0 s | 45% | every reveal on |
| Cinema | hides | hides | 3.5 s | 35% | no weapon or money reveal |

Also adjustable: mode, peek seconds, each reveal trigger, gamepad peek button, mode toast,
subtitle protection, peek-only minimap, **Show incoming calls** (on by default: shows the HUD while
a call rings), and reset to defaults. Editing a preset value selects **Custom**.
Changing mode, peek button, mode toast, subtitle protection, peek-only minimap or incoming calls does not.

**Reveal when wanted** off also stops police chases from waking the minimap through combat or
damage (the HUD still reacts). **Reveal when driving** still shows it in vehicles.

**Peek-only minimap** (off by default) ignores driving, combat, damage and wanted level for the
minimap. Pause, cutscenes, death and loading still show the normal HUD. It has no effect when
**Hide minimap** is off.

**Keep subtitles visible** applies in Dynamic and Always Off. While a scripted conversation
plays, and for 1.5 s after, the whole `hud` movie is drawn (meters and reticle too). The
minimap stays hidden.

In Dynamic mode, driving reveals the minimap; combat, damage, low health and wanted level
reveal the HUD and minimap; weapon, ammo and money changes pulse the HUD.

## Install
Requires PengVIn with mod ABI `1.6` and title build `1.0.2.1`.

1. Put `mod.toml`, `icon.svg` and `libclean_vice.so` in a `clean-vice` folder inside your
   PengVIn mods folder.
2. Enable **Toucan HUD** in PengVIn Launcher -> Mods (new mods start disabled).

## Build from source
The `pengvin-mod` crate is vendored in `sdk/pengvin-mod` (MIT), so no PengVIn checkout is
needed:

```sh
cargo test --release --locked
cargo build --release --locked   # target/release/libclean_vice.so
```

## Technical notes and limits
- Hiding is per Scaleform movie: two detours on the UI draw list skip the `hud` and
  `minimap` movies, the same way the title skips an item with no view. If the detours
  cannot be installed, the title draws normally and the mod hides nothing and sends no input.
- A 2 s watchdog draws everything again if the script tick stalls.
- Meters, reticle and subtitles share the `hud` movie, so they hide and show together.
  Prompts or objectives drawn in that movie go with them.
- Dialogue is detected from the title's scripted conversations. Subtitles from any other
  source are not detected; use Peek or turn off **Hide HUD & reticle** if you miss some.
- To show the minimap on foot, the mod pulses the title's own HUD reveal
  (`INPUT_REVEAL_HUD`) every 6 s for as long as the minimap is wanted, including all the time
  in **Always On**. This may also show the HUD and current objective.

## License
MIT, see [LICENSE](LICENSE).
