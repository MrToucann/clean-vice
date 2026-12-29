//! Read-only view of the two title UI managers that take over the pad in 1.0.2.1: the in-world
//! list menu and the blocking UIApps. Guarded reads only; no hooks, no calls.

use pengvin_mod::Host;

use crate::hooks::{read, supported_build};

const LIST_MGR_RVA: usize = 0x74F_8AE8;
/// `i32` handle of the open list menu, -1 while none is open.
const LIST_HANDLE: usize = 0x20;

const UIAPP_MGR_RVA: usize = 0x999_ABD8;
const UIAPP_ARRAY: usize = 0x20;
const UIAPP_COUNT: usize = 0x28;
const UIAPP_MAX: u16 = 256;
/// Each entry is a `u32` name hash, then the app pointer at `+8`.
const ENTRY_SIZE: usize = 16;
const ENTRY_APP: usize = 8;
const APP_STATE_BLOCK: usize = 0x18;
const STATE_FLAGS: usize = 0x1C;
const STATE_STATE: usize = 0x20;
const STATE_MODE: usize = 0x22;

const NO_LIST: i32 = -1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiState {
    pub list_handle: i32,
    /// Name hash of the first blocking UIApp.
    pub blocking_uiapp: Option<u32>,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            list_handle: NO_LIST,
            blocking_uiapp: None,
        }
    }
}

impl UiState {
    /// Nothing is open on unsupported builds, and title memory is never touched there.
    pub fn read(host: &Host) -> Self {
        if !supported_build(host) {
            return Self::default();
        }
        Self {
            list_handle: list_handle(host).unwrap_or(NO_LIST),
            blocking_uiapp: blocking_uiapp(host),
        }
    }

    pub const fn blocks_controls(self) -> bool {
        self.list_handle != NO_LIST || self.blocking_uiapp.is_some()
    }
}

fn field<T: Copy>(host: &Host, base: usize, offset: usize) -> Option<T> {
    read(host, base.checked_add(offset)?)
}

fn manager(host: &Host, rva: usize) -> Option<usize> {
    field::<usize>(host, host.title_base(), rva).filter(|&mgr| mgr >= 0x1_0000)
}

fn list_handle(host: &Host) -> Option<i32> {
    field(host, manager(host, LIST_MGR_RVA)?, LIST_HANDLE)
}

fn blocking_uiapp(host: &Host) -> Option<u32> {
    let mgr = manager(host, UIAPP_MGR_RVA)?;
    let array: usize = field(host, mgr, UIAPP_ARRAY)?;
    let count: u16 = field(host, mgr, UIAPP_COUNT)?;
    if count == 0 || count > UIAPP_MAX || array < 0x1_0000 {
        return None;
    }
    (0..usize::from(count)).find_map(|i| {
        let entry = array.checked_add(i * ENTRY_SIZE)?;
        let hash: u32 = read(host, entry)?;
        let app = field::<usize>(host, entry, ENTRY_APP).filter(|&app| app >= 0x1_0000)?;
        let s = app.checked_add(APP_STATE_BLOCK)?;
        let state = field(host, s, STATE_STATE)?;
        let mode = field(host, s, STATE_MODE)?;
        let flags = field(host, s, STATE_FLAGS)?;
        uiapp_blocks(state, mode, flags).then_some(hash)
    })
}

pub const fn uiapp_blocks(state_u16: u16, mode_u8: u8, flags: u32) -> bool {
    state_u16 == 0 && mode_u8 == 2 && ((flags & 2) != 0 || (flags & 1) == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uiapp_blocking_rule() {
        assert!(uiapp_blocks(0, 2, 0));
        assert!(!uiapp_blocks(0, 2, 1));
        assert!(uiapp_blocks(0, 2, 3));
        assert!(!uiapp_blocks(1, 2, 0));
        assert!(!uiapp_blocks(0, 1, 0));
    }

    #[test]
    fn either_manager_blocks_controls() {
        let idle = UiState::default();
        assert!(!idle.blocks_controls());
        assert!(
            UiState {
                list_handle: 0,
                ..idle
            }
            .blocks_controls()
        );
        assert!(
            UiState {
                blocking_uiapp: Some(1),
                ..idle
            }
            .blocks_controls()
        );
    }
}
