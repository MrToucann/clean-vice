//! Host settings and hotkeys. Settings are polled on the tick thread and reconciled by
//! [`ConfigSnapshot::reconcile`]; callbacks only raise flags.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use pengvin_mod::Host;
use pengvin_mod::actions::{ActionId, KeyChord};
use pengvin_mod::config::ConfigId;
use pengvin_mod::input::MOD_CTRL;

use crate::state::{ConfigSnapshot, GamepadPeek, HudMode, Preset};

const VK_H: u8 = b'H';

#[derive(Default)]
pub struct Requests {
    pub peek_taps: AtomicU32,
    pub cycles: AtomicU32,
    pub reset: AtomicBool,
}

#[derive(Clone, Copy)]
pub struct ConfigIds {
    mode: ConfigId,
    preset: ConfigId,
    peek_secs: ConfigId,
    dwell_secs: ConfigId,
    low_health_pct: ConfigId,
    gamepad_peek: ConfigId,
    /// Same order as [`bools`].
    toggles: [ConfigId; 12],
}

fn bools(c: &mut ConfigSnapshot) -> [&mut bool; 12] {
    [
        &mut c.hide_minimap,
        &mut c.hide_hud,
        &mut c.reveal_driving,
        &mut c.reveal_combat,
        &mut c.reveal_damage,
        &mut c.reveal_wanted,
        &mut c.reveal_weapon,
        &mut c.reveal_money,
        &mut c.mode_toast,
        &mut c.keep_subtitles,
        &mut c.minimap_peek_only,
        &mut c.show_incoming_calls,
    ]
}

const TOGGLES: [(&str, &str, &str); 12] = [
    (
        "hide_minimap",
        "Hide minimap",
        "Hides the minimap when calm, on foot and in vehicles.",
    ),
    (
        "hide_hud",
        "Hide HUD & reticle",
        "Hides the HUD movie (meters and reticle) during calm exploration.",
    ),
    (
        "reveal_driving",
        "Reveal when driving",
        "Shows the minimap while driving.",
    ),
    (
        "reveal_combat",
        "Reveal in combat",
        "Reveals on aiming, shooting and combat.",
    ),
    (
        "reveal_damage",
        "Reveal on damage",
        "Reveals on damage and while health is low.",
    ),
    (
        "reveal_wanted",
        "Reveal when wanted",
        "Stays visible while wanted.",
    ),
    (
        "reveal_weapon",
        "Reveal on weapon change",
        "Brief pulse on weapon or ammo change.",
    ),
    (
        "reveal_money",
        "Reveal on money change",
        "Brief pulse when cash changes.",
    ),
    (
        "mode_toast",
        "Mode toast",
        "Shows a short label when the mode changes.",
    ),
    (
        "keep_subtitles",
        "Keep subtitles visible",
        "Keeps the HUD movie visible while dialogue/subtitles are active.",
    ),
    (
        "minimap_peek_only",
        "Peek-only minimap",
        "Never auto-reveal the minimap (driving, combat, damage, wanted) — only show it on Peek \
         or Always On.",
    ),
    (
        "show_incoming_calls",
        "Show incoming calls",
        "Shows the HUD when a call rings so you can see who is calling.",
    ),
];

pub fn register(host: Host, requests: &Requests) -> Result<ConfigIds, String> {
    let cfg = host.config();
    let user = std::ptr::from_ref(requests) as usize;
    let fail = |key: &str| format!("failed to register '{key}'");
    let d = ConfigSnapshot::default();

    let mode = cfg
        .register_choice(
            "mode",
            "Mode",
            "Dynamic reveals the HUD by context.",
            &["Dynamic", "Always On", "Always Off"],
            d.mode.index(),
            None,
            0,
        )
        .ok_or_else(|| fail("mode"))?;
    let preset = cfg
        .register_choice(
            "preset",
            "Preset",
            "Editing a preset value selects Custom.",
            &["Immersive", "Tactical", "Cinema", "Custom"],
            d.preset.index(),
            None,
            0,
        )
        .ok_or_else(|| fail("preset"))?;
    let peek_secs = cfg
        .register_float(
            "peek_secs",
            "Peek seconds",
            "How long a peek lasts.",
            d.peek_secs,
            1.0,
            15.0,
            0.5,
            None,
            0,
        )
        .ok_or_else(|| fail("peek_secs"))?;
    let dwell_secs = cfg
        .register_float(
            "dwell_secs",
            "Linger seconds",
            "How long the HUD stays after a trigger.",
            d.dwell_secs,
            0.5,
            10.0,
            0.5,
            None,
            0,
        )
        .ok_or_else(|| fail("dwell_secs"))?;
    let low_health_pct = cfg
        .register_int(
            "low_health_pct",
            "Low health %",
            "Keeps the HUD up below this health.",
            d.low_health_pct,
            0,
            80,
            5,
            None,
            0,
        )
        .ok_or_else(|| fail("low_health_pct"))?;

    let gamepad_peek = cfg
        .register_choice(
            "gamepad_peek",
            "Gamepad peek button",
            "Short solo tap peeks (chords ignored). The title still sees the button.",
            &["D-Pad Down", "Touchpad / View", "Off"],
            d.gamepad_peek.index(),
            None,
            0,
        )
        .ok_or_else(|| fail("gamepad_peek"))?;

    let mut defaults = d;
    let mut toggles: [ConfigId; 12] = Default::default();
    for ((id, (key, label, description)), value) in
        toggles.iter_mut().zip(TOGGLES).zip(bools(&mut defaults))
    {
        *id = cfg
            .register_bool(key, label, description, *value, None, 0)
            .ok_or_else(|| fail(key))?;
    }
    cfg.register_button(
        "reset_defaults",
        "Reset to defaults",
        "Restores every setting.",
        on_reset,
        user,
    )
    .ok_or_else(|| fail("reset_defaults"))?;

    let actions = host.actions();
    actions
        .action("clean_vice_peek", "Peek HUD (Double-tap: Cycle Mode)")
        .description("Briefly shows the full HUD.")
        .default_key(KeyChord::key(VK_H))
        .consume(false)
        .on_trigger(on_peek, user)
        .ok_or_else(|| fail("clean_vice_peek"))?;
    actions
        .action("clean_vice_cycle_mode", "Cycle Toucan HUD Mode")
        .description("Dynamic, Always On, Always Off.")
        .default_key(KeyChord::new(VK_H, MOD_CTRL))
        .on_trigger(on_cycle, user)
        .ok_or_else(|| fail("clean_vice_cycle_mode"))?;

    Ok(ConfigIds {
        mode,
        preset,
        peek_secs,
        dwell_secs,
        low_health_pct,
        gamepad_peek,
        toggles,
    })
}

impl ConfigIds {
    pub fn read(&self, host: Host) -> ConfigSnapshot {
        let cfg = host.config();
        let mut c = ConfigSnapshot {
            mode: HudMode::from_index(cfg.get_choice(self.mode)),
            preset: Preset::from_index(cfg.get_choice(self.preset)),
            peek_secs: cfg.get_float(self.peek_secs),
            dwell_secs: cfg.get_float(self.dwell_secs),
            low_health_pct: cfg.get_int(self.low_health_pct),
            gamepad_peek: GamepadPeek::from_index(cfg.get_choice(self.gamepad_peek)),
            ..Default::default()
        };
        for (value, id) in bools(&mut c).into_iter().zip(self.toggles) {
            *value = cfg.get_bool(id);
        }
        c
    }

    /// Writes the values that differ between `old` and `new`.
    pub fn write(&self, host: Host, old: ConfigSnapshot, new: ConfigSnapshot) {
        let cfg = host.config();
        if old.mode != new.mode {
            cfg.set_choice(self.mode, new.mode.index());
        }
        if old.preset != new.preset {
            cfg.set_choice(self.preset, new.preset.index());
        }
        if old.peek_secs != new.peek_secs {
            cfg.set_float(self.peek_secs, new.peek_secs);
        }
        if old.dwell_secs != new.dwell_secs {
            cfg.set_float(self.dwell_secs, new.dwell_secs);
        }
        if old.low_health_pct != new.low_health_pct {
            cfg.set_int(self.low_health_pct, new.low_health_pct);
        }
        if old.gamepad_peek != new.gamepad_peek {
            cfg.set_choice(self.gamepad_peek, new.gamepad_peek.index());
        }
        let (mut old, mut new) = (old, new);
        for ((a, b), id) in bools(&mut old)
            .into_iter()
            .zip(bools(&mut new))
            .zip(self.toggles)
        {
            if a != b {
                cfg.set_bool(id, *b);
            }
        }
    }
}

fn with_requests(user: usize, f: impl FnOnce(&Requests)) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `user` is the `Requests` inside the live mod, registered in `register`.
        if let Some(r) = unsafe { (user as *const Requests).as_ref() } {
            f(r);
        }
    }));
}

unsafe extern "C" fn on_peek(user: usize, _id: ActionId) {
    with_requests(user, |r| {
        r.peek_taps.fetch_add(1, Ordering::Relaxed);
    });
}

unsafe extern "C" fn on_cycle(user: usize, _id: ActionId) {
    with_requests(user, |r| {
        r.cycles.fetch_add(1, Ordering::Relaxed);
    });
}

unsafe extern "C" fn on_reset(user: usize, _id: ConfigId) {
    with_requests(user, |r| r.reset.store(true, Ordering::Relaxed));
}
