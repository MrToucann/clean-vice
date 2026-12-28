# Clean Vice

A dynamic minimalist HUD for PengVIn: the HUD and minimap stay out of the way while you
explore, and come back when they matter.

## Features
- **Context-aware reveal:** driving, aiming, combat, damage, wanted level, weapon and money changes.
- **Presets:** Immersive, Tactical, Cinema, and Custom.
- **Tap to peek:** bring everything back for a few seconds.
- **Mode toast:** a small label when you switch mode.
- **Safety yield:** pause, cutscenes, death (Wasted) and loading always restore the normal HUD.

## Controls
| Action | Keyboard | Controller |
|---|---|---|
| Peek | tap `H` | tap the peek button (under 0.35 s) |
| Cycle mode: Dynamic / Always On / Always Off | double-tap `H`, or `Ctrl+H` | double-tap the peek button |

The controller peek button is **D-Pad Down** (default), **Touchpad / View** (DualSense
touchpad click, Xbox View), or **Off**. The mod only watches the button, so the game still
acts on it. Touchpad / View is normally the game's map button.

## Settings
`Pause -> Settings -> PengVIn -> Mods -> Clean Vice`, saved to
`.pengvin/config/clean-vice.toml`.

| Preset | Minimap | HUD & reticle | Linger | Low health | Notes |
|---|---|---|---|---|---|
| Immersive (default) | hides | hides | 3.5 s | 35% | every reveal on |
| Tactical | hides | stays | 2.0 s | 45% | every reveal on |
| Cinema | hides | hides | 3.5 s | 35% | no weapon or money reveal |

Also adjustable: mode, peek seconds, each reveal trigger, gamepad peek button, mode toast,
and reset to defaults. Editing a preset value selects **Custom**. Changing mode, peek
button or mode toast does not.

In Dynamic mode, driving reveals the minimap; combat, damage, low health and wanted level
reveal the HUD and minimap; weapon, ammo and money changes pulse the HUD.

## Install
Requires PengVIn with mod ABI `1.6` and title build `1.0.2.1`.

1. Put `mod.toml`, `icon.svg` and `libclean_vice.so` in a `clean-vice` folder inside your
   PengVIn mods folder.
2. Enable **Clean Vice** in PengVIn Launcher -> Mods (new mods start disabled).

## Build from source
`Cargo.toml` points at a local PengVIn checkout: set the `pengvin-mod` path to yours, then

```sh
cargo test
cargo build --release   # target/release/libclean_vice.so
```

## Technical notes and limits
- Hiding is per Scaleform movie: two detours on the UI draw list skip the `hud` and
  `minimap` movies, the same way the title skips an item with no view. If the detours
  cannot be installed, the game draws normally.
- A 500 ms watchdog draws everything again if the script tick stalls.
- Meters and reticle share the `hud` movie, so they hide together. Prompts, subtitles or
  objectives drawn in that movie go with them.
- To show the minimap on foot, the mod taps the title's own HUD reveal every 6 s, which
  may also show the HUD and current objective.

## License
MIT, see [LICENSE](LICENSE).
