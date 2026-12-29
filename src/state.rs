//! Pure, deterministic HUD state machine. No host or native access.

use pengvin_mod::input::{PAD_DPAD_DOWN, PAD_VIEW, Pad};

pub const TAP_SECS: f64 = 0.35;
/// Longest release-to-release gap that still counts as a double-tap.
pub const DOUBLE_TAP_SECS: f64 = 0.50;
pub const TOAST_SECS: f64 = 1.5;
const TOAST_FADE_SECS: f64 = 0.6;
/// Bridges the gap between dialogue lines so the HUD movie does not flicker.
pub const SUBTITLE_LINGER_SECS: f64 = 1.5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HudMode {
    #[default]
    Dynamic,
    AlwaysOn,
    AlwaysOff,
}

impl HudMode {
    pub const fn from_index(i: u32) -> Self {
        match i {
            1 => Self::AlwaysOn,
            2 => Self::AlwaysOff,
            _ => Self::Dynamic,
        }
    }
    pub const fn index(self) -> u32 {
        self as u32
    }
    pub const fn next(self) -> Self {
        Self::from_index((self as u32 + 1) % 3)
    }
    pub const fn toast_text(self) -> &'static str {
        match self {
            Self::Dynamic => "Toucan HUD: Dynamic",
            Self::AlwaysOn => "Toucan HUD: Always On",
            Self::AlwaysOff => "Toucan HUD: Always Off",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preset {
    #[default]
    Immersive,
    Tactical,
    Cinema,
    Custom,
}

impl Preset {
    pub const fn from_index(i: u32) -> Self {
        match i {
            0 => Self::Immersive,
            1 => Self::Tactical,
            2 => Self::Cinema,
            _ => Self::Custom,
        }
    }
    pub const fn index(self) -> u32 {
        self as u32
    }
}

/// Which pad button a short tap peeks with. A controller preference, not part of any preset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GamepadPeek {
    #[default]
    DpadDown,
    View,
    Off,
}

impl GamepadPeek {
    pub const fn from_index(i: u32) -> Self {
        match i {
            1 => Self::View,
            2 => Self::Off,
            _ => Self::DpadDown,
        }
    }
    pub const fn index(self) -> u32 {
        self as u32
    }
    /// The button mask and its name; `None` when off.
    pub const fn button(self) -> Option<(u32, &'static str)> {
        match self {
            Self::DpadDown => Some((PAD_DPAD_DOWN, "D-Pad Down")),
            Self::View => Some((PAD_VIEW, "Touchpad / View")),
            Self::Off => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConfigSnapshot {
    pub mode: HudMode,
    pub preset: Preset,
    pub peek_secs: f64,
    pub dwell_secs: f64,
    pub low_health_pct: i64,
    pub hide_minimap: bool,
    pub hide_hud: bool,
    pub reveal_driving: bool,
    pub reveal_combat: bool,
    pub reveal_damage: bool,
    pub reveal_wanted: bool,
    pub reveal_weapon: bool,
    pub reveal_money: bool,
    pub gamepad_peek: GamepadPeek,
    pub mode_toast: bool,
    /// Keep the `hud` movie drawn while dialogue plays. Not part of any preset.
    pub keep_subtitles: bool,
    /// Only Peek, Always On and the safety yield show the minimap. Not part of any preset.
    pub minimap_peek_only: bool,
    /// Keep the `hud` movie drawn while a call rings. Not part of any preset.
    pub show_incoming_calls: bool,
}

impl Default for ConfigSnapshot {
    fn default() -> Self {
        Self {
            mode: HudMode::Dynamic,
            preset: Preset::Immersive,
            peek_secs: 5.0,
            dwell_secs: 3.5,
            low_health_pct: 35,
            hide_minimap: true,
            hide_hud: true,
            reveal_driving: true,
            reveal_combat: true,
            reveal_damage: true,
            reveal_wanted: true,
            reveal_weapon: true,
            reveal_money: true,
            gamepad_peek: GamepadPeek::DpadDown,
            mode_toast: true,
            keep_subtitles: true,
            minimap_peek_only: false,
            show_incoming_calls: true,
        }
    }
}

impl ConfigSnapshot {
    /// Overwrites preset-controlled values; `Custom` changes none of them.
    pub fn with_preset(self, preset: Preset) -> Self {
        if preset == Preset::Custom {
            return Self { preset, ..self };
        }
        let mut c = Self {
            mode: self.mode,
            preset,
            gamepad_peek: self.gamepad_peek,
            mode_toast: self.mode_toast,
            keep_subtitles: self.keep_subtitles,
            minimap_peek_only: self.minimap_peek_only,
            show_incoming_calls: self.show_incoming_calls,
            ..Self::default()
        };
        match preset {
            Preset::Tactical => {
                c.hide_hud = false;
                c.dwell_secs = 2.0;
                c.low_health_pct = 45;
            }
            Preset::Cinema => {
                c.reveal_weapon = false;
                c.reveal_money = false;
            }
            Preset::Immersive | Preset::Custom => {}
        }
        c
    }

    /// Reconciles an edited config against the last one seen: picking a preset applies it,
    /// editing a preset-controlled value selects `Custom`.
    pub fn reconcile(last: &Self, now: Self) -> Self {
        if now.preset != last.preset {
            return now.with_preset(now.preset);
        }
        let managed_edit = Self {
            mode: now.mode,
            gamepad_peek: now.gamepad_peek,
            mode_toast: now.mode_toast,
            keep_subtitles: now.keep_subtitles,
            minimap_peek_only: now.minimap_peek_only,
            show_incoming_calls: now.show_incoming_calls,
            ..*last
        } != now;
        if managed_edit {
            Self {
                preset: Preset::Custom,
                ..now
            }
        } else {
            now
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GameSnapshot {
    pub player_ready: bool,
    pub paused: bool,
    pub cutscene: bool,
    pub dead_or_dying: bool,
    /// The in-title phone is out.
    pub phone_active: bool,
    /// A list menu or a blocking UIApp is open, where the pad drives the title's choices.
    pub controls_blocked: bool,
    pub health: i32,
    pub max_health: i32,
    pub money: Option<i64>,
    pub wanted_level: i32,
    pub weapon_hash: u32,
    pub ammo: i32,
    pub in_vehicle: bool,
    pub aiming: bool,
    pub shooting: bool,
    pub in_combat: bool,
    /// A scripted conversation is speaking, so subtitles may be on screen.
    pub subtitle_active: bool,
    /// A call is ringing, so the caller banner may be on screen.
    pub incoming_call: bool,
    /// The player's ped handle; changes on a character switch.
    pub ped: [u64; 2],
}

/// Rides out a single failed weapon read (ladder, ragdoll, entering a vehicle) so it does not
/// look like two weapon changes.
#[derive(Clone, Copy, Debug, Default)]
pub struct WeaponDebounce {
    ped: [u64; 2],
    last: (u32, i32),
    misses: u8,
}

impl WeaponDebounce {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Takes this tick's `(hash, ammo)`, `None` when the read failed.
    pub fn update(&mut self, ped: [u64; 2], read: Option<(u32, i32)>) -> (u32, i32) {
        if ped != self.ped {
            self.reset();
            self.ped = ped;
        }
        match read {
            Some(weapon) => {
                self.last = weapon;
                self.misses = 0;
            }
            None => {
                self.misses = self.misses.saturating_add(1);
                if self.misses >= 2 {
                    self.last = (0, 0);
                }
            }
        }
        self.last
    }
}

impl GameSnapshot {
    pub const fn yields(&self) -> bool {
        !self.player_ready || self.paused || self.cutscene || self.dead_or_dying
    }
    /// Whether this mod's keyboard and controller binds act. `focus_held` is true while
    /// another mod holds exclusive input focus.
    pub const fn binds_allowed(&self, window_focused: bool, focus_held: bool) -> bool {
        !self.yields()
            && !self.phone_active
            && !self.controls_blocked
            && window_focused
            && !focus_held
    }
    fn low_health(&self, pct: i64) -> bool {
        self.max_health > 0 && i64::from(self.health) * 100 < i64::from(self.max_health) * pct
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HudVisibility {
    pub show_minimap: bool,
    /// The `hud` movie: meters and reticle together.
    pub show_hud: bool,
}

impl HudVisibility {
    pub const VANILLA: Self = Self {
        show_minimap: true,
        show_hud: true,
    };
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ToastState {
    pub mode: HudMode,
    pub remaining: f64,
}

impl ToastState {
    pub fn alpha(&self) -> f32 {
        (self.remaining / TOAST_FADE_SECS).clamp(0.0, 1.0) as f32
    }
}

/// A trigger pulled at least this far counts as part of a chord.
const TRIGGER_CHORD: f32 = 0.5;

/// `true` when `mask` is the only button held and neither trigger is pulled.
pub fn pad_solo_button(pad: &Pad, mask: u32) -> bool {
    pad.buttons == mask && pad.left_trigger < TRIGGER_CHORD && pad.right_trigger < TRIGGER_CHORD
}

/// `(down, chorded)` for the peek button across all pads. A chorded press must disable
/// [`GamepadTap`], so that neither joining nor leaving a chord reads as a tap.
pub fn peek_input(pads: impl IntoIterator<Item = Pad>, mask: u32) -> (bool, bool) {
    pads.into_iter()
        .filter(|p| p.buttons & mask != 0)
        .fold((false, false), |(_, chorded), p| {
            (true, chorded || !pad_solo_button(&p, mask))
        })
}

/// Short-tap detector: fires on release when held for under [`TAP_SECS`].
#[derive(Clone, Copy, Debug, Default)]
pub struct GamepadTap {
    held: Option<f64>,
}

impl GamepadTap {
    pub fn update(&mut self, down: bool, enabled: bool, dt: f64) -> bool {
        if !enabled {
            // A press that overlaps a disabled period never counts.
            self.held = down.then_some(TAP_SECS);
            return false;
        }
        match (down, self.held) {
            (true, held) => {
                self.held = Some(held.map_or(0.0, |t| t + dt));
                false
            }
            (false, Some(t)) => {
                self.held = None;
                t < TAP_SECS
            }
            (false, None) => false,
        }
    }
}

/// Paces the synthetic taps that keep the title's own on-foot HUD reveal alive.
#[derive(Clone, Copy, Debug, Default)]
pub struct RevealPulse {
    press: f64,
    cooldown: f64,
}

/// How long one synthetic tap is held.
const PULSE_SECS: f64 = 0.1;
/// Shorter than the title's 8-10 s reveal, so a held reveal never lapses.
const PULSE_PERIOD_SECS: f64 = 6.0;

impl RevealPulse {
    /// The player tapped the reveal button: the title is already revealing.
    pub fn player_tapped(&mut self) {
        self.press = 0.0;
        self.cooldown = PULSE_PERIOD_SECS;
    }

    /// Returns `true` while the reveal input should be pressed.
    pub fn update(&mut self, dt: f64, want: bool) -> bool {
        self.cooldown = (self.cooldown - dt).max(0.0);
        self.press = (self.press - dt).max(0.0);
        if !want {
            self.press = 0.0;
        } else if self.cooldown <= 0.0 {
            self.cooldown = PULSE_PERIOD_SECS;
            self.press = PULSE_SECS;
        }
        self.press > 0.0
    }
}

#[derive(Debug, Default)]
pub struct HudEngine {
    now: f64,
    last_tap: Option<f64>,
    peek_remaining: f64,
    minimap_dwell: f64,
    hud_dwell: f64,
    subtitle_linger: f64,
    prev: Option<GameSnapshot>,
    mode: Option<HudMode>,
    pub toast: ToastState,
    /// The minimap is wanted on foot, where the title hides it by default.
    pub reveal: bool,
}

impl HudEngine {
    /// Registers a Peek tap. Returns `true` for a double-tap (caller cycles the mode).
    pub fn peek_tap(&mut self, cfg: &ConfigSnapshot) -> bool {
        if self
            .last_tap
            .is_some_and(|t| self.now - t <= DOUBLE_TAP_SECS)
        {
            self.last_tap = None;
            self.peek_remaining = 0.0;
            return true;
        }
        self.last_tap = Some(self.now);
        self.peek_remaining = cfg.peek_secs;
        false
    }

    /// Starts or extends a peek without counting towards a double-tap. For the controller,
    /// whose button the title also uses, so it must never change the saved mode.
    pub fn peek_only(&mut self, cfg: &ConfigSnapshot) {
        self.peek_remaining = cfg.peek_secs;
    }

    pub fn update(&mut self, dt: f64, cfg: &ConfigSnapshot, game: &GameSnapshot) -> HudVisibility {
        self.now += dt;
        self.toast.remaining = (self.toast.remaining - dt).max(0.0);
        if self.mode.is_some_and(|m| m != cfg.mode) {
            self.toast = ToastState {
                mode: cfg.mode,
                remaining: TOAST_SECS,
            };
        }
        self.mode = Some(cfg.mode);

        self.minimap_dwell = (self.minimap_dwell - dt).max(0.0);
        self.hud_dwell = (self.hud_dwell - dt).max(0.0);

        if game.yields() {
            // Forget history so loads and cutscenes do not pulse the HUD afterwards.
            self.prev = None;
            self.clear_dwell();
            self.subtitle_linger = 0.0;
            self.reveal = false;
            return HudVisibility::VANILLA;
        }
        // A character switch is not damage, a weapon change or a payment.
        let prev = self
            .prev
            .replace(*game)
            .filter(|p| p.ped == game.ped || p.ped == [0, 0]);
        let peeking = self.peek_remaining > 0.0;
        self.peek_remaining = (self.peek_remaining - dt).max(0.0);

        if cfg.mode == HudMode::Dynamic {
            self.arm(cfg, game, prev.as_ref());
        } else {
            self.clear_dwell();
        }

        // Applies in Always Off too: that mode hides the HUD, not the story.
        self.subtitle_linger = if game.subtitle_active {
            SUBTITLE_LINGER_SECS
        } else {
            (self.subtitle_linger - dt).max(0.0)
        };
        let subtitles = cfg.keep_subtitles && self.subtitle_linger > 0.0;

        let call = cfg.show_incoming_calls && game.incoming_call;

        let forced = peeking || cfg.mode == HudMode::AlwaysOn;
        self.reveal =
            !game.in_vehicle && (forced || (cfg.hide_minimap && self.minimap_dwell > 0.0));
        if forced {
            return HudVisibility::VANILLA;
        }
        HudVisibility {
            show_minimap: !cfg.hide_minimap || self.minimap_dwell > 0.0,
            show_hud: !cfg.hide_hud || self.hud_dwell > 0.0 || subtitles || call,
        }
    }

    fn clear_dwell(&mut self) {
        self.minimap_dwell = 0.0;
        self.hud_dwell = 0.0;
    }

    fn arm(&mut self, cfg: &ConfigSnapshot, game: &GameSnapshot, prev: Option<&GameSnapshot>) {
        let mut minimap = cfg.reveal_driving && game.in_vehicle;
        let mut hud = false;
        // With the wanted reveal off, a police chase must not wake the minimap through the
        // combat and damage it causes.
        let chase_muted = game.wanted_level > 0 && !cfg.reveal_wanted;
        if cfg.reveal_combat && (game.aiming || game.shooting || game.in_combat) {
            hud = true;
            minimap |= !chase_muted;
        }
        let hurt = cfg.reveal_damage
            && (prev.is_some_and(|p| game.health < p.health)
                || game.low_health(cfg.low_health_pct));
        if hurt || (cfg.reveal_wanted && game.wanted_level > 0) {
            hud = true;
            minimap |= !chase_muted;
        }
        if let Some(p) = prev {
            hud |= cfg.reveal_weapon && (p.weapon_hash != game.weapon_hash || p.ammo != game.ammo);
            hud |=
                cfg.reveal_money && matches!((p.money, game.money), (Some(a), Some(b)) if a != b);
        }
        if cfg.minimap_peek_only {
            self.minimap_dwell = 0.0;
        } else if minimap {
            self.minimap_dwell = cfg.dwell_secs;
        }
        if hud {
            self.hud_dwell = cfg.dwell_secs;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pengvin_mod::input::{PAD_LEFT_SHOULDER, PAD_RIGHT_THUMB};

    const DT: f64 = 0.1;

    fn idle() -> GameSnapshot {
        GameSnapshot {
            player_ready: true,
            health: 200,
            max_health: 200,
            money: Some(100),
            weapon_hash: 1,
            ammo: 30,
            ..Default::default()
        }
    }

    #[test]
    fn binds_work_only_in_active_play() {
        assert!(idle().binds_allowed(true, false));
        let blocked: [fn(&mut GameSnapshot); 6] = [
            |g| g.player_ready = false,
            |g| g.paused = true,
            |g| g.cutscene = true,
            |g| g.dead_or_dying = true,
            |g| g.phone_active = true,
            |g| g.controls_blocked = true,
        ];
        for (i, block) in blocked.iter().enumerate() {
            let mut game = idle();
            block(&mut game);
            assert!(!game.binds_allowed(true, false), "case {i}");
        }
        assert!(!idle().binds_allowed(false, false));
        assert!(!idle().binds_allowed(true, true));
    }

    /// `(minimap, hud)` shown.
    fn flags(v: HudVisibility) -> (bool, bool) {
        (v.show_minimap, v.show_hud)
    }

    /// Settles one idle frame, then applies `game`.
    fn after(cfg: ConfigSnapshot, game: GameSnapshot) -> (bool, bool) {
        let mut e = HudEngine::default();
        e.update(DT, &cfg, &idle());
        flags(e.update(DT, &cfg, &game))
    }

    fn run(e: &mut HudEngine, cfg: &ConfigSnapshot, game: &GameSnapshot, secs: f64) {
        for _ in 0..(secs / DT).round() as u32 {
            e.update(DT, cfg, game);
        }
    }

    fn talking() -> GameSnapshot {
        GameSnapshot {
            subtitle_active: true,
            ..idle()
        }
    }

    #[test]
    fn subtitles_keep_hud_but_not_minimap() {
        for mode in [HudMode::Dynamic, HudMode::AlwaysOff] {
            let c = ConfigSnapshot {
                mode,
                ..Default::default()
            };
            assert_eq!(after(c, talking()), (false, true));
        }
    }

    #[test]
    fn subtitle_linger_bridges_lines_then_hides() {
        let c = ConfigSnapshot::default();
        let mut e = HudEngine::default();
        e.update(DT, &c, &talking());
        run(&mut e, &c, &idle(), SUBTITLE_LINGER_SECS - 0.3);
        assert_eq!(flags(e.update(DT, &c, &idle())), (false, true));
        run(&mut e, &c, &idle(), 0.5);
        assert_eq!(flags(e.update(DT, &c, &idle())), (false, false));
    }

    #[test]
    fn subtitle_protection_can_be_disabled_and_survives_presets() {
        let last = ConfigSnapshot::default();
        let c = ConfigSnapshot {
            keep_subtitles: false,
            ..last
        };
        assert_eq!(after(c, talking()), (false, false));
        assert_eq!(ConfigSnapshot::reconcile(&last, c), c);
        assert!(!c.with_preset(Preset::Cinema).keep_subtitles);
    }

    fn ringing() -> GameSnapshot {
        GameSnapshot {
            incoming_call: true,
            ..idle()
        }
    }

    #[test]
    fn incoming_call_reveals_hud_but_not_minimap() {
        for mode in [HudMode::Dynamic, HudMode::AlwaysOff] {
            let c = ConfigSnapshot {
                mode,
                ..Default::default()
            };
            assert_eq!(after(c, ringing()), (false, true));
        }
    }

    #[test]
    fn incoming_call_reveal_can_be_disabled_and_survives_presets() {
        let last = ConfigSnapshot::default();
        let c = ConfigSnapshot {
            show_incoming_calls: false,
            ..last
        };
        assert_eq!(after(c, ringing()), (false, false));
        assert_eq!(ConfigSnapshot::reconcile(&last, c), c);
        assert!(!c.with_preset(Preset::Cinema).show_incoming_calls);
    }

    #[test]
    fn presets() {
        let base = ConfigSnapshot::default();
        assert_eq!(base.with_preset(Preset::Immersive), base);
        let t = base.with_preset(Preset::Tactical);
        assert_eq!(
            (t.hide_minimap, t.hide_hud, t.dwell_secs, t.low_health_pct),
            (true, false, 2.0, 45)
        );
        assert_eq!(after(t, idle()), (false, true));
        let c = base.with_preset(Preset::Cinema);
        let paid = GameSnapshot {
            money: Some(5),
            ammo: 2,
            ..idle()
        };
        assert_eq!(after(c, paid), (false, false));
    }

    #[test]
    fn gamepad_peek_choices_survive_presets() {
        let buttons = [0, 1, 2].map(|i| GamepadPeek::from_index(i).button().map(|b| b.0));
        assert_eq!(buttons, [Some(PAD_DPAD_DOWN), Some(PAD_VIEW), None]);
        let last = ConfigSnapshot::default();
        for choice in [GamepadPeek::DpadDown, GamepadPeek::View, GamepadPeek::Off] {
            assert_eq!(GamepadPeek::from_index(choice.index()), choice);
            let c = ConfigSnapshot {
                gamepad_peek: choice,
                ..last
            };
            assert_eq!(ConfigSnapshot::reconcile(&last, c), c);
            assert_eq!(c.with_preset(Preset::Tactical).gamepad_peek, choice);
        }
    }

    #[test]
    fn reconcile_applies_preset_and_marks_custom() {
        let last = ConfigSnapshot::default();
        let picked = ConfigSnapshot {
            preset: Preset::Tactical,
            ..last
        };
        assert_eq!(
            ConfigSnapshot::reconcile(&last, picked),
            last.with_preset(Preset::Tactical)
        );
        let edited = ConfigSnapshot {
            dwell_secs: 1.0,
            ..last
        };
        assert_eq!(
            ConfigSnapshot::reconcile(&last, edited).preset,
            Preset::Custom
        );
        let unmanaged = ConfigSnapshot {
            mode: HudMode::AlwaysOn,
            mode_toast: false,
            ..last
        };
        assert_eq!(ConfigSnapshot::reconcile(&last, unmanaged), unmanaged);
    }

    #[test]
    fn context_split() {
        let c = ConfigSnapshot::default();
        assert_eq!(after(c, idle()), (false, false));
        let g = |f: fn(&mut GameSnapshot)| {
            let mut s = idle();
            f(&mut s);
            after(c, s)
        };
        assert_eq!(g(|s| s.in_vehicle = true), (true, false));
        assert_eq!(g(|s| s.aiming = true), (true, true));
        assert_eq!(g(|s| s.shooting = true), (true, true));
        assert_eq!(g(|s| s.in_combat = true), (true, true));
        assert_eq!(g(|s| s.health = 150), (true, true));
        assert_eq!(g(|s| s.wanted_level = 1), (true, true));
        assert_eq!(g(|s| s.weapon_hash = 2), (false, true));
        assert_eq!(g(|s| s.ammo = 29), (false, true));
        assert_eq!(g(|s| s.money = Some(101)), (false, true));
        assert_eq!(g(|s| s.money = None), (false, false));
    }

    #[test]
    fn aiming_reveals_minimap_and_dwells() {
        let c = ConfigSnapshot::default();
        let aim = GameSnapshot {
            aiming: true,
            ..idle()
        };
        let mut e = HudEngine::default();
        e.update(DT, &c, &idle());
        assert!(e.update(DT, &c, &aim).show_minimap);
        run(&mut e, &c, &idle(), c.dwell_secs - 0.5);
        assert!(e.update(DT, &c, &idle()).show_minimap);
        run(&mut e, &c, &idle(), 1.0);
        assert!(!e.update(DT, &c, &idle()).show_minimap);

        let off = ConfigSnapshot {
            reveal_combat: false,
            ..c
        };
        assert_eq!(after(off, aim), (false, false));
    }

    #[test]
    fn low_health_persists() {
        let c = ConfigSnapshot::default();
        let low = GameSnapshot {
            health: 40,
            ..idle()
        };
        let mut e = HudEngine::default();
        run(&mut e, &c, &low, 20.0);
        assert_eq!(flags(e.update(DT, &c, &low)), (true, true));
    }

    #[test]
    fn dwell_counts_down() {
        let c = ConfigSnapshot::default();
        let drive = GameSnapshot {
            in_vehicle: true,
            ..idle()
        };
        let mut e = HudEngine::default();
        e.update(DT, &c, &drive);
        run(&mut e, &c, &idle(), 3.3);
        assert!(e.update(DT, &c, &idle()).show_minimap);
        run(&mut e, &c, &idle(), 0.3);
        assert!(!e.update(DT, &c, &idle()).show_minimap);
    }

    #[test]
    fn peek_overrides_and_expires() {
        let c = ConfigSnapshot {
            mode: HudMode::AlwaysOff,
            ..Default::default()
        };
        let mut e = HudEngine::default();
        assert!(!e.peek_tap(&c));
        assert_eq!(e.update(DT, &c, &idle()), HudVisibility::VANILLA);
        run(&mut e, &c, &idle(), 5.2);
        assert_eq!(flags(e.update(DT, &c, &idle())), (false, false));
    }

    #[test]
    fn double_tap_cycles_and_toasts() {
        let mut c = ConfigSnapshot::default();
        let mut e = HudEngine::default();
        e.update(DT, &c, &idle());
        assert!(!e.peek_tap(&c));
        run(&mut e, &c, &idle(), 0.2);
        assert!(e.peek_tap(&c));
        c.mode = c.mode.next();
        e.update(DT, &c, &idle());
        assert_eq!((e.toast.mode, e.toast.alpha()), (HudMode::AlwaysOn, 1.0));
        run(&mut e, &c, &idle(), 1.6);
        assert_eq!(e.toast.alpha(), 0.0);
        // Slow taps do not cycle.
        assert!(!e.peek_tap(&c));
        run(&mut e, &c, &idle(), 0.7);
        assert!(!e.peek_tap(&c));
        assert_eq!(HudMode::AlwaysOff.next(), HudMode::Dynamic);
    }

    #[test]
    fn double_tap_window_allows_a_400ms_gap() {
        let c = ConfigSnapshot::default();
        let mut e = HudEngine::default();
        assert!(!e.peek_tap(&c));
        run(&mut e, &c, &idle(), 0.4);
        assert!(e.peek_tap(&c));
    }

    #[test]
    fn muted_chase_does_not_wake_the_minimap() {
        let c = ConfigSnapshot {
            reveal_wanted: false,
            ..Default::default()
        };
        let chased = GameSnapshot {
            wanted_level: 2,
            ..idle()
        };
        for game in [
            GameSnapshot {
                in_combat: true,
                ..chased
            },
            GameSnapshot {
                health: 150,
                ..chased
            },
        ] {
            assert_eq!(after(c, game), (false, true));
        }
    }

    #[test]
    fn peek_only_minimap() {
        let c = ConfigSnapshot {
            minimap_peek_only: true,
            ..Default::default()
        };
        let busy = GameSnapshot {
            in_vehicle: true,
            in_combat: true,
            health: 40,
            wanted_level: 3,
            ..idle()
        };
        assert_eq!(after(c, busy), (false, true));

        let mut e = HudEngine::default();
        e.peek_tap(&c);
        assert_eq!(e.update(DT, &c, &busy), HudVisibility::VANILLA);
        let on = ConfigSnapshot {
            mode: HudMode::AlwaysOn,
            ..c
        };
        assert_eq!(after(on, busy), (true, true));
        let paused = GameSnapshot {
            paused: true,
            ..busy
        };
        assert_eq!(after(c, paused), (true, true));

        // Turning it on drops a reveal already in progress.
        let mut e = HudEngine::default();
        assert!(e.update(DT, &ConfigSnapshot::default(), &busy).show_minimap);
        assert!(!e.update(DT, &c, &busy).show_minimap);

        let last = ConfigSnapshot::default();
        assert_eq!(ConfigSnapshot::reconcile(&last, c), c);
        assert!(c.with_preset(Preset::Cinema).minimap_peek_only);
    }

    #[test]
    fn character_switch_does_not_pulse() {
        let switched = GameSnapshot {
            ped: [2, 2],
            health: 150,
            weapon_hash: 2,
            money: Some(9),
            ..idle()
        };
        let mut e = HudEngine::default();
        let c = ConfigSnapshot::default();
        e.update(
            DT,
            &c,
            &GameSnapshot {
                ped: [1, 1],
                ..idle()
            },
        );
        assert_eq!(flags(e.update(DT, &c, &switched)), (false, false));
    }

    #[test]
    fn weapon_read_rides_out_one_miss() {
        let mut w = WeaponDebounce::default();
        assert_eq!(w.update([1, 1], Some((7, 30))), (7, 30));
        assert_eq!(w.update([1, 1], None), (7, 30));
        assert_eq!(w.update([1, 1], None), (0, 0));
        assert_eq!(w.update([1, 1], Some((7, 30))), (7, 30));
        assert_eq!(w.update([2, 2], None), (0, 0));
    }

    #[test]
    fn gamepad_short_tap_only() {
        let mut t = GamepadTap::default();
        assert!(!t.update(true, true, DT));
        assert!(t.update(false, true, DT));
        for _ in 0..6 {
            assert!(!t.update(true, true, DT));
        }
        assert!(!t.update(false, true, DT));
        // Pressed while disabled, released once enabled.
        assert!(!t.update(true, false, DT));
        assert!(!t.update(true, true, DT));
        assert!(!t.update(false, true, DT));
    }

    #[test]
    fn peek_only_extends_and_never_cycles() {
        let c = ConfigSnapshot {
            mode: HudMode::AlwaysOff,
            ..Default::default()
        };
        let mut e = HudEngine::default();
        e.peek_only(&c);
        run(&mut e, &c, &idle(), 0.1);
        e.peek_only(&c);
        // Still peeking past the first tap's expiry.
        run(&mut e, &c, &idle(), c.peek_secs - 0.1);
        assert_eq!(e.update(DT, &c, &idle()), HudVisibility::VANILLA);
        // Controller taps do not arm the keyboard double-tap.
        e.peek_only(&c);
        assert!(!e.peek_tap(&c));
    }

    fn pad(buttons: u32) -> Pad {
        Pad {
            buttons,
            ..Default::default()
        }
    }

    fn chords() -> [Pad; 4] {
        [
            pad(PAD_LEFT_SHOULDER | PAD_DPAD_DOWN),
            pad(PAD_RIGHT_THUMB | PAD_DPAD_DOWN),
            Pad {
                left_trigger: 1.0,
                ..pad(PAD_DPAD_DOWN)
            },
            Pad {
                right_trigger: 0.5,
                ..pad(PAD_DPAD_DOWN)
            },
        ]
    }

    /// Feeds one pad per tick to a fresh detector; `true` if any tick was a tap.
    fn taps(frames: &[Pad]) -> bool {
        let mut t = GamepadTap::default();
        frames.iter().fold(false, |tapped, p| {
            let (down, chorded) = peek_input([*p], PAD_DPAD_DOWN);
            t.update(down, !chorded, DT) || tapped
        })
    }

    #[test]
    fn chords_never_tap() {
        let solo = pad(PAD_DPAD_DOWN);
        assert!(pad_solo_button(&solo, PAD_DPAD_DOWN));
        assert!(taps(&[solo, pad(0)]));
        for chord in chords() {
            assert!(!pad_solo_button(&chord, PAD_DPAD_DOWN));
            assert!(!taps(&[chord, pad(0)]));
            // Neither joining nor leaving a chord is a release.
            assert!(!taps(&[solo, chord, pad(0)]));
            assert!(!taps(&[chord, solo, pad(0)]));
        }
    }

    #[test]
    fn safety_yield() {
        let c = ConfigSnapshot {
            mode: HudMode::AlwaysOff,
            ..Default::default()
        };
        for f in [
            (|s| s.player_ready = false) as fn(&mut GameSnapshot),
            |s| s.paused = true,
            |s| s.cutscene = true,
            |s| s.dead_or_dying = true,
        ] {
            let mut s = idle();
            f(&mut s);
            assert_eq!(after(c, s), (true, true));
        }
    }

    #[test]
    fn no_pulse_after_yield() {
        let c = ConfigSnapshot::default();
        let mut e = HudEngine::default();
        e.update(DT, &c, &idle());
        e.update(
            DT,
            &c,
            &GameSnapshot {
                cutscene: true,
                ..idle()
            },
        );
        let changed = GameSnapshot {
            money: Some(9),
            health: 150,
            ..idle()
        };
        assert_eq!(flags(e.update(DT, &c, &changed)), (false, false));
    }

    #[test]
    fn always_modes_and_disabled_layers() {
        let on = ConfigSnapshot {
            mode: HudMode::AlwaysOn,
            ..Default::default()
        };
        assert_eq!(after(on, idle()), (true, true));
        let off = ConfigSnapshot {
            mode: HudMode::AlwaysOff,
            ..Default::default()
        };
        let busy = GameSnapshot {
            in_combat: true,
            in_vehicle: true,
            ..idle()
        };
        assert_eq!(after(off, busy), (false, false));
        let keep_map = ConfigSnapshot {
            hide_minimap: false,
            ..off
        };
        assert_eq!(after(keep_map, idle()), (true, false));
    }

    fn on_foot() -> GameSnapshot {
        GameSnapshot {
            player_ready: true,
            health: 100,
            max_health: 100,
            ..Default::default()
        }
    }

    #[test]
    fn reveal_is_wanted_only_on_foot_with_a_reason() {
        let mut e = HudEngine::default();
        let mut cfg = ConfigSnapshot::default();
        e.update(0.1, &cfg, &on_foot());
        assert!(!e.reveal, "calm");
        let aiming = GameSnapshot {
            aiming: true,
            ..on_foot()
        };
        e.update(0.1, &cfg, &aiming);
        assert!(e.reveal, "aiming");
        e.update(
            0.1,
            &cfg,
            &GameSnapshot {
                in_vehicle: true,
                ..aiming
            },
        );
        assert!(!e.reveal, "the title shows it in vehicles");
        cfg.mode = HudMode::AlwaysOn;
        e.update(0.1, &cfg, &on_foot());
        assert!(e.reveal, "always on");
        e.update(
            0.1,
            &cfg,
            &GameSnapshot {
                paused: true,
                ..on_foot()
            },
        );
        assert!(!e.reveal, "paused");
        cfg.mode = HudMode::AlwaysOff;
        e.update(0.1, &cfg, &aiming);
        assert!(!e.reveal, "always off");
        e.peek_tap(&cfg);
        e.update(0.1, &cfg, &on_foot());
        assert!(e.reveal, "peek");
    }

    #[test]
    fn reveal_pulses_then_waits_out_the_period() {
        let mut p = RevealPulse::default();
        assert!(!p.update(0.05, false));
        assert!(p.update(0.05, true));
        assert!(p.update(0.05, true));
        assert!(!p.update(0.06, true));
        assert!(!p.update(5.0, true));
        assert!(p.update(1.0, true));
        assert!(!p.update(0.01, false));
    }

    #[test]
    fn player_tap_delays_the_synthetic_one() {
        let mut p = RevealPulse::default();
        p.player_tapped();
        assert!(!p.update(0.1, true));
        assert!(!p.update(5.0, true));
        assert!(p.update(1.0, true));
    }
}
