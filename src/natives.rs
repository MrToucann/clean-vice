//! Script-thread native bridge for title 1.0.2.1. Cell layouts were checked against
//! `vise_game.hpp` and, where the header is silent, the handler disassembly.
//! A ped handle is two cells.

use std::mem::offset_of;

use pengvin_mod::hooks::Natives;
use pengvin_mod::phone::{PhoneApi, PhoneState};
use pengvin_mod::{Host, HostApi, LogLevel};

use crate::hooks::DrawHooks;
use crate::state::{GameSnapshot, HudVisibility, WeaponDebounce};
use crate::ui_state::UiState;

const PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;
const IS_PLAYER_FREE_AIMING: u64 = 0xB41E_3162_6C90_6982;
const GET_PLAYER_WANTED_LEVEL: u64 = 0xF674_0262_543A_CD06;
const GET_ENTITY_HEALTH: u64 = 0x158C_3F08_7DC9_7878;
const GET_ENTITY_MAX_HEALTH: u64 = 0x92E8_F3C3_EA28_A89F;
const IS_PED_DEAD_OR_DYING: u64 = 0x7736_AFC7_CCE8_2124;
const IS_PED_IN_ANY_VEHICLE: u64 = 0xE2DA_35F4_6685_4298;
const IS_PED_IN_COMBAT: u64 = 0x9959_D871_B7A6_0E03;
const IS_PED_SHOOTING: u64 = 0x32F8_0E5E_CB9E_97D7;
const GET_CURRENT_PED_WEAPON: u64 = 0x465F_E2AB_C578_1BB4;
const GET_PED_AMMO_TYPE_FROM_WEAPON: u64 = 0xCD94_608B_8015_2C74;
const GET_PED_AMMO_BY_TYPE: u64 = 0xAA86_B93E_C62D_DFCE;
const GET_INVENTORY_ID_FROM_PED: u64 = 0x5C09_919C_EC2D_CB5D;
const GET_ITEM_QUANTITY_IN_PATHSET: u64 = 0xF130_826A_5222_E183;
const IS_CUTSCENE_PLAYING: u64 = 0x5729_0336_25ED_A6F2;
const GET_PAUSE_STATE_FLAGS: u64 = 0x720E_1FEE_B8C2_F549;
const SUPPRESS_HUD_METER_EFFECTS: u64 = 0xC153_EA3E_71DE_8BD8;
const DISABLE_PENDING_ITEMS_THIS_FRAME: u64 = 0xAEB8_E37D_5C57_6D96;
const SET_CONTROL_VALUE_NEXT_FRAME: u64 = 0x045C_4FA1_175D_A798;

/// One BOOL arg (current script thread only). True while any scripted conversation is in state 5
/// or later; `_ONGOING` is also true for conversations that are only queued.
const IS_ANY_CONVERSATION_PLAYING: u64 = 0x6BB8_6CE0_A5EC_A795;

/// `joaat("INPUT_REVEAL_HUD")`: the title's own D-Pad Down reveal of the HUD and radar.
const INPUT_REVEAL_HUD: u64 = 0xCF8A_4ECA;

/// `IS_PLAYER_FREE_AIMING` reads one byte, a player index where only 0 (the local player)
/// resolves. `PLAYER_ID` returns a pointer in this build, so its result must not be passed here.
const LOCAL_PLAYER_INDEX: u64 = 0;

/// `MOBILE::_GET_MOBILE_PHONE_STATE_FOR_PED`: `(Ped) -> int`, -1 while the phone is closed. The
/// handler also answers -1 without a phone object or a running phone task.
const GET_MOBILE_PHONE_STATE_FOR_PED: u64 = 0xA056_7FFC_02A3_0D36;
const PHONE_CLOSED: i32 = -1;

const CURRENCY_CASH: u64 = 0x7C40_7083;
const PATHSET_WALLET: u64 = 0x96F2_DE61;
const PATHSET_BANK: u64 = 0x545A_A73A;

const ALL: &[(&str, u64)] = &[
    ("PLAYER_PED_ID", PLAYER_PED_ID),
    ("IS_PLAYER_FREE_AIMING", IS_PLAYER_FREE_AIMING),
    ("GET_PLAYER_WANTED_LEVEL", GET_PLAYER_WANTED_LEVEL),
    ("GET_ENTITY_HEALTH", GET_ENTITY_HEALTH),
    ("GET_ENTITY_MAX_HEALTH", GET_ENTITY_MAX_HEALTH),
    ("IS_PED_DEAD_OR_DYING", IS_PED_DEAD_OR_DYING),
    ("IS_PED_IN_ANY_VEHICLE", IS_PED_IN_ANY_VEHICLE),
    ("IS_PED_IN_COMBAT", IS_PED_IN_COMBAT),
    ("IS_PED_SHOOTING", IS_PED_SHOOTING),
    ("GET_CURRENT_PED_WEAPON", GET_CURRENT_PED_WEAPON),
    (
        "GET_PED_AMMO_TYPE_FROM_WEAPON",
        GET_PED_AMMO_TYPE_FROM_WEAPON,
    ),
    ("GET_PED_AMMO_BY_TYPE", GET_PED_AMMO_BY_TYPE),
    (
        "_INVENTORY_GET_INVENTORY_ID_FROM_PED",
        GET_INVENTORY_ID_FROM_PED,
    ),
    (
        "_INVENTORY_GET_ITEM_QUANTITY_IN_PATHSET",
        GET_ITEM_QUANTITY_IN_PATHSET,
    ),
    ("_IS_CUTSCENE_PLAYING", IS_CUTSCENE_PLAYING),
    ("_GET_PAUSE_STATE_FLAGS", GET_PAUSE_STATE_FLAGS),
    ("_SUPPRESS_HUD_METER_EFFECTS", SUPPRESS_HUD_METER_EFFECTS),
    (
        "_DISABLE_PENDING_ITEMS_THIS_FRAME",
        DISABLE_PENDING_ITEMS_THIS_FRAME,
    ),
    ("SET_CONTROL_VALUE_NEXT_FRAME", SET_CONTROL_VALUE_NEXT_FRAME),
    (
        "_IS_ANY_SCRIPTED_CONVERSATION_PLAYING",
        IS_ANY_CONVERSATION_PLAYING,
    ),
    (
        "_GET_MOBILE_PHONE_STATE_FOR_PED",
        GET_MOBILE_PHONE_STATE_FOR_PED,
    ),
];

#[derive(Default)]
pub struct GameNatives {
    probed: bool,
    meters_hidden: bool,
    revealing: bool,
    visibility: Option<HudVisibility>,
    pause_flags: u64,
    subtitle_active: bool,
    phone_active: bool,
    controls_blocked: bool,
    ui: UiState,
    /// Last raw native state and host phone state, for the log.
    phone_raw: Option<(Option<i32>, u32, u32)>,
    weapon: WeaponDebounce,
}

fn call(natives: Natives, hash: u64, args: &[u64]) -> Option<u64> {
    if !natives.exists(hash) {
        return None;
    }
    // SAFETY: only reached from the script tick thread; arg cells match each handler.
    unsafe { natives.call::<1>(hash, args) }.map(|r| r[0])
}

fn call_void(natives: Natives, hash: u64, args: &[u64]) {
    if natives.exists(hash) {
        // SAFETY: as in `call`.
        unsafe { natives.call_void(hash, args) };
    }
}

fn truthy(value: Option<u64>) -> bool {
    value.is_some_and(|v| v & 0xFF != 0)
}

/// The host's own view of the phone: home-screen flags and the open mod app. ABI 1.7 and later,
/// which `HostApi::size` alone tells.
fn host_phone(host: Host) -> (u32, u32) {
    if !has_phone_table(host.raw().size as usize) {
        return (0, 0);
    }
    let state = host.phone().state();
    (state.flags, state.open)
}

fn has_phone_table(size: usize) -> bool {
    size >= offset_of!(HostApi, phone) + size_of::<PhoneApi>()
}

/// A missing native (`None`) counts as closed, never as state 0.
fn phone_open(state: Option<i32>, flags: u32, app: u32) -> bool {
    state.is_some_and(|s| s != PHONE_CLOSED)
        || flags & (PhoneState::HOME | PhoneState::FREE) != 0
        || app != 0
}

fn int(value: Option<u64>) -> i32 {
    value.map_or(0, |v| v as u32 as i32)
}

impl GameNatives {
    fn probe(&mut self, host: Host) {
        self.probed = true;
        let natives = host.natives();
        let missing: Vec<&str> = ALL
            .iter()
            .filter(|(_, hash)| !natives.exists(*hash))
            .map(|(name, _)| *name)
            .collect();
        host.log(
            LogLevel::Info,
            &format!(
                "natives: {}/{} available; missing: {missing:?}",
                ALL.len() - missing.len(),
                ALL.len()
            ),
        );
    }

    pub fn snapshot(&mut self, host: Host, player_ready: bool) -> GameSnapshot {
        let mut s = GameSnapshot {
            player_ready,
            ..Default::default()
        };
        if !player_ready {
            self.weapon.reset();
            return s;
        }
        if !self.probed {
            self.probe(host);
        }
        let n = host.natives();
        let flags = call(n, GET_PAUSE_STATE_FLAGS, &[]).unwrap_or(0) & 0xFF;
        if flags != self.pause_flags {
            self.pause_flags = flags;
            host.log(LogLevel::Debug, &format!("pause state flags: {flags:#04x}"));
        }
        s.paused = flags != 0;
        s.cutscene = truthy(call(n, IS_CUTSCENE_PLAYING, &[]));
        s.subtitle_active = truthy(call(n, IS_ANY_CONVERSATION_PLAYING, &[0]));
        if s.subtitle_active != self.subtitle_active {
            self.subtitle_active = s.subtitle_active;
            host.log(
                LogLevel::Debug,
                &format!("subtitle active: {}", s.subtitle_active),
            );
        }

        // SAFETY: script thread; PLAYER_PED_ID takes no args and returns a two-cell handle.
        let ped = n
            .exists(PLAYER_PED_ID)
            .then(|| unsafe { n.call::<2>(PLAYER_PED_ID, &[]) })
            .flatten()
            .unwrap_or([0, 0]);
        if ped == [0, 0] {
            s.player_ready = false;
            self.weapon.reset();
            return s;
        }
        s.ped = ped;
        let [a, b] = ped;
        s.dead_or_dying = truthy(call(n, IS_PED_DEAD_OR_DYING, &[a, b]));
        let state = call(n, GET_MOBILE_PHONE_STATE_FOR_PED, &[a, b]).map(|v| int(Some(v)));
        let (flags, app) = host_phone(host);
        if self.phone_raw != Some((state, flags, app)) {
            self.phone_raw = Some((state, flags, app));
            host.log(
                LogLevel::Debug,
                &format!("phone state: title={state:?} host flags={flags:#x} app={app}"),
            );
        }
        s.phone_active = phone_open(state, flags, app);
        // State 15 is a ringing call, as opposed to the player browsing the phone.
        s.incoming_call = state == Some(15);
        if s.phone_active != self.phone_active {
            self.phone_active = s.phone_active;
            host.log(LogLevel::Info, &format!("phone active: {}", s.phone_active));
        }
        let ui = UiState::read(&host);
        if ui.list_handle != self.ui.list_handle {
            host.log(
                LogLevel::Debug,
                &format!("list menu: handle={}", ui.list_handle),
            );
        }
        if ui.blocking_uiapp != self.ui.blocking_uiapp {
            let app = ui
                .blocking_uiapp
                .map_or_else(|| "none".into(), |hash| format!("{hash:#010x}"));
            host.log(LogLevel::Debug, &format!("blocking uiapp: {app}"));
        }
        self.ui = ui;
        s.controls_blocked = ui.blocks_controls();
        if s.controls_blocked != self.controls_blocked {
            self.controls_blocked = s.controls_blocked;
            host.log(
                LogLevel::Debug,
                &format!("controls blocked: {}", s.controls_blocked),
            );
        }
        s.health = int(call(n, GET_ENTITY_HEALTH, &[a, b]));
        s.max_health = int(call(n, GET_ENTITY_MAX_HEALTH, &[a, b]));
        s.wanted_level = int(call(n, GET_PLAYER_WANTED_LEVEL, &[a, b]));
        s.in_vehicle = truthy(call(n, IS_PED_IN_ANY_VEHICLE, &[a, b, 0, 0, 0]));
        s.shooting = truthy(call(n, IS_PED_SHOOTING, &[a, b]));
        // A null target handle means "in combat with anyone".
        s.in_combat = truthy(call(n, IS_PED_IN_COMBAT, &[a, b, 0, 0]));
        s.aiming = truthy(call(n, IS_PLAYER_FREE_AIMING, &[LOCAL_PLAYER_INDEX]));

        let mut weapon = 0_u64;
        let out = std::ptr::from_mut(&mut weapon) as u64;
        let read = truthy(call(n, GET_CURRENT_PED_WEAPON, &[a, b, out, 0, 0])).then(|| {
            // SAFETY: the native wrote through `out`; read it back after the call.
            let hash = unsafe { std::ptr::read_volatile(&raw const weapon) } as u32;
            let kind = (hash != 0)
                .then(|| call(n, GET_PED_AMMO_TYPE_FROM_WEAPON, &[a, b, u64::from(hash)]))
                .flatten();
            let ammo = kind.map_or(0, |kind| {
                int(call(n, GET_PED_AMMO_BY_TYPE, &[a, b, kind & 0xFFFF_FFFF]))
            });
            (hash, ammo)
        });
        (s.weapon_hash, s.ammo) = self.weapon.update(ped, read);

        let inventory = int(call(n, GET_INVENTORY_ID_FROM_PED, &[a, b]));
        if inventory != 0 && inventory != -1 {
            let id = u64::from(inventory as u32);
            let cash = |pathset| {
                call(
                    n,
                    GET_ITEM_QUANTITY_IN_PATHSET,
                    &[id, CURRENCY_CASH, pathset],
                )
                .map(|v| v as i64)
            };
            s.money = cash(PATHSET_WALLET)
                .zip(cash(PATHSET_BANK))
                .map(|(w, bank)| w.saturating_add(bank));
        }
        s
    }

    /// Writes only what differs from vanilla, and restores only what this mod changed.
    pub fn apply(&mut self, host: Host, hooks: &DrawHooks, v: HudVisibility, reveal: bool) {
        let n = host.natives();
        let hide_hud = !v.show_hud;
        let hide_minimap = !v.show_minimap;
        hooks.set_hidden(hide_hud, hide_minimap);
        if self.visibility != Some(v) {
            self.visibility = Some(v);
            let (hud_seen, minimap_seen) = hooks.seen();
            host.log(
                LogLevel::Debug,
                &format!(
                    "visibility: hide hud={hide_hud} minimap={hide_minimap}; hooks={} movies seen: \
                     hud={hud_seen} minimap={minimap_seen}",
                    hooks.active()
                ),
            );
        }
        if reveal {
            call_void(
                n,
                SET_CONTROL_VALUE_NEXT_FRAME,
                &[0, INPUT_REVEAL_HUD, u64::from(1.0_f32.to_bits())],
            );
        }
        if reveal != self.revealing {
            self.revealing = reveal;
            if reveal {
                host.log(LogLevel::Debug, "reveal: tapping INPUT_REVEAL_HUD");
            }
        }

        if hide_hud != self.meters_hidden {
            call_void(n, SUPPRESS_HUD_METER_EFFECTS, &[u64::from(hide_hud)]);
            self.meters_hidden = hide_hud;
        }
        if hide_hud {
            call_void(n, DISABLE_PENDING_ITEMS_THIS_FRAME, &[]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_aim_asks_for_the_local_player_index() {
        assert_eq!(LOCAL_PLAYER_INDEX as u8, 0);
        assert!(ALL.iter().all(|(name, _)| *name != "PLAYER_ID"));
    }

    #[test]
    fn phone_is_closed_only_without_any_open_signal() {
        assert!(!phone_open(Some(PHONE_CLOSED), 0, 0));
        assert!(!phone_open(None, 0, 0));
        assert!(!phone_open(Some(PHONE_CLOSED), PhoneState::LANDSCAPE, 0));
        assert!(phone_open(Some(0), 0, 0));
        assert!(phone_open(Some(5), 0, 0));
        assert!(phone_open(None, PhoneState::HOME, 0));
        assert!(phone_open(None, PhoneState::FREE, 0));
        assert!(phone_open(Some(PHONE_CLOSED), 0, 1));
    }

    #[test]
    fn older_hosts_have_no_phone_table() {
        let end = offset_of!(HostApi, phone) + size_of::<PhoneApi>();
        assert!(has_phone_table(end));
        assert!(!has_phone_table(end - 1));
    }
}
