//! Clean Vice: dynamic minimalist HUD for PengVIn.

mod config;
mod export;
mod hooks;
mod natives;
mod overlay;
mod state;
mod ui_state;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use pengvin_mod::input::PAD_DPAD_DOWN;
use pengvin_mod::overlay::Overlay;
use pengvin_mod::{Host, LogLevel, NativeMod, declare_mod};

use config::{ConfigIds, Requests};
use hooks::DrawHooks;
use natives::GameNatives;
use state::{
    ConfigSnapshot, GamepadTap, HudEngine, HudMode, HudVisibility, RevealPulse, peek_input,
};

#[derive(Default)]
struct Runtime {
    engine: HudEngine,
    natives: GameNatives,
    hooks: DrawHooks,
    pulse: RevealPulse,
    pad: GamepadTap,
    last_config: Option<ConfigSnapshot>,
}

struct CleanViceMod {
    host: Host,
    ids: OnceLock<ConfigIds>,
    requests: Requests,
    runtime: Mutex<Runtime>,
    toast_alpha: AtomicU32,
    toast_mode: AtomicU32,
}

impl NativeMod for CleanViceMod {
    const HAS_OVERLAY: bool = true;

    fn init(host: Host) -> Result<Self, String> {
        host.log(LogLevel::Info, "clean-vice initialized");
        if !export::make_global() {
            host.log(
                LogLevel::Warn,
                "other mods cannot see whether the HUD is hidden",
            );
        }
        Ok(Self {
            host,
            ids: OnceLock::new(),
            requests: Requests::default(),
            runtime: Mutex::default(),
            toast_alpha: AtomicU32::new(0),
            toast_mode: AtomicU32::new(0),
        })
    }

    fn register(&self, host: Host) -> Result<(), String> {
        let ids = config::register(host, &self.requests)?;
        self.ids
            .set(ids)
            .map_err(|_| "settings registered twice".to_owned())?;
        self.runtime
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .hooks = DrawHooks::install(host);
        Ok(())
    }

    fn tick(&self, _frame: u32, dt: f64, player_ready: bool) {
        let Some(ids) = self.ids.get() else { return };
        let mut guard = self.runtime.lock().unwrap_or_else(PoisonError::into_inner);
        let rt = &mut *guard;
        let host = self.host;
        let dt = if dt.is_finite() {
            dt.clamp(0.0, 0.25)
        } else {
            0.0
        };

        let read = ids.read(host);
        let mut cfg = if self.requests.reset.swap(false, Ordering::Relaxed) {
            ConfigSnapshot::default()
        } else {
            ConfigSnapshot::reconcile(&rt.last_config.unwrap_or(read), read)
        };
        let game = rt.natives.snapshot(host, player_ready);

        // No bind acts in menus, the phone, cutscenes or under another mod's input focus.
        let binds_ok =
            game.binds_allowed(host.input().window_focused(), host.input_ext().focus_held());

        // Always drained, so a tap made while blocked cannot fire later.
        let mut taps = self.requests.peek_taps.swap(0, Ordering::Relaxed);
        let mut cycles = self.requests.cycles.swap(0, Ordering::Relaxed);
        if !binds_ok {
            (taps, cycles) = (0, 0);
        }
        if taps > 0 {
            host.log(LogLevel::Debug, &format!("peek tap: keyboard x{taps}"));
        }
        let pads: [_; 4] = std::array::from_fn(|slot| host.input().pad_state(slot as u32));
        let pads = pads.into_iter().flatten();
        // D-Pad Down is the title's own HUD reveal, whichever button peeks.
        if binds_ok && pads.clone().any(|p| p.buttons & PAD_DPAD_DOWN != 0) {
            rt.pulse.player_tapped();
        }

        for _ in 0..taps {
            cycles += u32::from(rt.engine.peek_tap(&cfg));
        }

        // The controller only peeks: the title uses these buttons too, so it never cycles.
        let button = cfg.gamepad_peek.button();
        let (pad_down, chorded) = button.map_or((false, false), |(mask, _)| peek_input(pads, mask));
        let pad_enabled = button.is_some() && !chorded && binds_ok;
        if rt.pad.update(pad_down, pad_enabled, dt)
            && let Some((_, name)) = button
        {
            host.log(LogLevel::Debug, &format!("peek tap: gamepad {name}"));
            rt.engine.peek_only(&cfg);
        }

        for _ in 0..cycles % 3 {
            cfg.mode = cfg.mode.next();
        }
        let previous_mode = rt.last_config.map_or(read.mode, |c| c.mode);
        if cfg.mode != previous_mode {
            host.log(
                LogLevel::Debug,
                &format!("mode: {previous_mode:?} -> {:?}", cfg.mode),
            );
        }
        ids.write(host, read, cfg);
        rt.last_config = Some(cfg);

        let visibility = rt.engine.update(dt, &cfg, &game);
        // Without the draw detours nothing can be hidden, so leave the title alone and do not
        // let companion mods follow a hide that never happens.
        let hooked = rt.hooks.active();
        let effective = if hooked {
            visibility
        } else {
            HudVisibility::VANILLA
        };
        export::set_hud_hidden(!effective.show_hud);
        rt.hooks.log_discovered(host);
        let press = rt.pulse.update(dt, hooked && rt.engine.reveal);
        rt.natives.apply(host, &rt.hooks, effective, press);

        let alpha = if cfg.mode_toast {
            rt.engine.toast.alpha()
        } else {
            0.0
        };
        self.toast_mode
            .store(rt.engine.toast.mode.index(), Ordering::Relaxed);
        self.toast_alpha.store(alpha.to_bits(), Ordering::Relaxed);
    }

    fn overlay(&self, surface: &Overlay) {
        let alpha = f32::from_bits(self.toast_alpha.load(Ordering::Relaxed));
        let mode = HudMode::from_index(self.toast_mode.load(Ordering::Relaxed));
        overlay::draw_toast(surface, mode.toast_text(), alpha);
    }

    fn shutdown(&self) {
        export::set_hud_hidden(false);
        let mut guard = self.runtime.lock().unwrap_or_else(PoisonError::into_inner);
        let rt = &mut *guard;
        if self.host.natives().on_script_thread() {
            rt.natives
                .apply(self.host, &rt.hooks, HudVisibility::VANILLA, false);
        }
        rt.hooks.remove(self.host);
        self.host.log(LogLevel::Info, "clean-vice shutting down");
    }
}

declare_mod!(CleanViceMod);
