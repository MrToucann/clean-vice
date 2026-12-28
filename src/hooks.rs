//! Per-movie draw suppression for title 1.0.2.1.
//!
//! The UI renderer rebuilds a list of `0x30`-byte draw items every frame, one per live movie:
//! - `ITEM_BUILD(element, item)`: `element+0x78` is the movie instance; its `+0xB0` points at the
//!   movie's name hash. The finished item holds the movie view at `+0x18`.
//! - `ITEM_DRAW(item)`: returns at once when `item+0x18` is null, otherwise draws the view.
//!
//! `ITEM_BUILD` tells us which view is the `hud` or `minimap` movie. Skipping `ITEM_DRAW` for one
//! is the title's own null-view path: no command is recorded, so no GPU state is left open.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

use pengvin_mod::detours::{DetourDesc, HOOK_OK};
use pengvin_mod::{Host, LogLevel};

const ITEM_BUILD_RVA: usize = 0x542_F330;
const ITEM_BUILD_BYTES: [u8; 10] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x8B, 0x41, 0x78];
const ITEM_DRAW_RVA: usize = 0x4FC_6880;
const ITEM_DRAW_BYTES: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40];

const ELEMENT_MOVIE: usize = 0x78;
const MOVIE_NAME: usize = 0xB0;
const ITEM_VIEW: usize = 0x18;

/// `joaat("hud")` and `joaat("minimap")`.
const HUD: u32 = 0x944F_A9D9;
const MINIMAP: u32 = 0x3D88_F3F5;

/// Without a script tick for this long, draw everything: hiding must never outlive the mod's gates.
const STALE_MS: u64 = 500;

type BuildFn = unsafe extern "win64" fn(usize, usize) -> usize;
type DrawFn = unsafe extern "win64" fn(usize) -> usize;

/// One title movie: the view it draws with, and whether the mod wants it hidden.
struct Movie {
    view: AtomicUsize,
    hide: AtomicBool,
}

impl Movie {
    const fn new() -> Self {
        Self {
            view: AtomicUsize::new(0),
            hide: AtomicBool::new(false),
        }
    }

    /// Records the view of a built item, dropping a stale match when a view is reused elsewhere.
    fn observe(&self, is_this_movie: bool, view: usize) {
        if is_this_movie {
            self.view.store(view, Ordering::Release);
        } else if view != 0 && self.view.load(Ordering::Relaxed) == view {
            self.view.store(0, Ordering::Release);
        }
    }

    fn hides(&self, view: usize) -> bool {
        view != 0 && self.hide.load(Ordering::Relaxed) && self.view.load(Ordering::Acquire) == view
    }
}

static HUD_MOVIE: Movie = Movie::new();
static MINIMAP_MOVIE: Movie = Movie::new();
static BUILD_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static DRAW_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static LAST_TICK_MS: AtomicU64 = AtomicU64::new(0);
static HOST: OnceLock<Host> = OnceLock::new();
static CLOCK: OnceLock<Instant> = OnceLock::new();

fn now_ms() -> u64 {
    CLOCK
        .get()
        .map_or(u64::MAX, |c| c.elapsed().as_millis() as u64)
}

const fn fresh(now: u64, last_tick: u64) -> bool {
    now.saturating_sub(last_tick) <= STALE_MS
}

fn read<T: Copy>(host: &Host, addr: usize) -> Option<T> {
    // SAFETY: guarded copy; only used for plain integers.
    (addr >= 0x1_0000)
        .then(|| unsafe { host.memory().read_val::<T>(addr) })
        .flatten()
}

fn observe_item(element: usize, item: usize) -> Option<()> {
    let host = HOST.get()?;
    let view: usize = read(host, item.checked_add(ITEM_VIEW)?)?;
    let movie: usize = read(host, element.checked_add(ELEMENT_MOVIE)?)?;
    let name: usize = read(host, movie.checked_add(MOVIE_NAME)?)?;
    let hash: u32 = read(host, name)?;
    HUD_MOVIE.observe(hash == HUD, view);
    MINIMAP_MOVIE.observe(hash == MINIMAP, view);
    Some(())
}

unsafe extern "win64" fn build_detour(element: usize, item: usize) -> usize {
    // SAFETY: the host stores the original before the detour goes live; arguments pass through.
    let result = unsafe {
        std::mem::transmute::<usize, BuildFn>(BUILD_ORIGINAL.load(Ordering::Acquire))(element, item)
    };
    if item != 0 {
        let _ = observe_item(element, item);
    }
    result
}

unsafe extern "win64" fn draw_detour(item: usize) -> usize {
    if HUD_MOVIE.hide.load(Ordering::Relaxed) || MINIMAP_MOVIE.hide.load(Ordering::Relaxed) {
        // SAFETY: the title's own first access is a read of this same field.
        let view = unsafe { ((item + ITEM_VIEW) as *const usize).read() };
        if (HUD_MOVIE.hides(view) || MINIMAP_MOVIE.hides(view))
            && fresh(now_ms(), LAST_TICK_MS.load(Ordering::Relaxed))
        {
            return 0;
        }
    }
    // SAFETY: as in `build_detour`.
    unsafe { std::mem::transmute::<usize, DrawFn>(DRAW_ORIGINAL.load(Ordering::Acquire))(item) }
}

/// Both links, or none: hiding needs the pair.
#[derive(Debug, Default)]
pub struct DrawHooks {
    handles: Vec<u64>,
}

impl DrawHooks {
    pub fn install(host: Host) -> Self {
        let _ = HOST.set(host);
        let _ = CLOCK.set(Instant::now());
        let mut hooks = Self::default();
        let ok = hooks.link(
            host,
            "ui item build",
            ITEM_BUILD_RVA,
            &ITEM_BUILD_BYTES,
            build_detour as *const () as usize,
            &BUILD_ORIGINAL,
        ) && hooks.link(
            host,
            "ui item draw",
            ITEM_DRAW_RVA,
            &ITEM_DRAW_BYTES,
            draw_detour as *const () as usize,
            &DRAW_ORIGINAL,
        );
        if !ok {
            hooks.remove(host);
            host.log(
                LogLevel::Warn,
                "HUD and minimap hiding unavailable; vanilla drawing kept",
            );
        }
        hooks
    }

    fn link(
        &mut self,
        host: Host,
        name: &str,
        rva: usize,
        expected: &[u8],
        detour: usize,
        original: &'static AtomicUsize,
    ) -> bool {
        let target = host.title_base() + rva;
        if !host.memory().is_readable(target, expected.len()) {
            host.log(LogLevel::Warn, &format!("{name}: {rva:#x} is not readable"));
            return false;
        }
        let desc = DetourDesc {
            size: DetourDesc::SIZE_V1_6,
            flags: 0,
            target,
            expected: expected.as_ptr(),
            expected_len: expected.len(),
            detour,
            out_original: original.as_ptr(),
        };
        let api = &host.raw().detours;
        let mut handle = 0;
        // SAFETY: the host checks `expected` at `target`; the detour matches the target's Win64
        // signature and `original` is static.
        let code = unsafe { (api.install)(api.ctx, &raw const desc, &raw mut handle) };
        if code != HOOK_OK {
            host.log(
                LogLevel::Warn,
                &format!("{name}: detour refused (code {code})"),
            );
            return false;
        }
        self.handles.push(handle);
        host.log(LogLevel::Info, &format!("{name}: hooked at {rva:#x}"));
        true
    }

    pub fn active(&self) -> bool {
        !self.handles.is_empty()
    }

    /// Script tick: publishes what to hide and feeds the watchdog.
    pub fn set_hidden(&self, hud: bool, minimap: bool) {
        LAST_TICK_MS.store(now_ms(), Ordering::Relaxed);
        HUD_MOVIE.hide.store(hud, Ordering::Relaxed);
        MINIMAP_MOVIE.hide.store(minimap, Ordering::Relaxed);
    }

    /// Whether the title has drawn the `(hud, minimap)` movies since launch.
    pub fn seen(&self) -> (bool, bool) {
        let seen = |m: &Movie| m.view.load(Ordering::Relaxed) != 0;
        (seen(&HUD_MOVIE), seen(&MINIMAP_MOVIE))
    }

    pub fn remove(&mut self, host: Host) {
        self.set_hidden(false, false);
        let api = &host.raw().detours;
        for handle in self.handles.drain(..).rev() {
            // SAFETY: a live handle this mod installed.
            unsafe { (api.remove)(api.ctx, handle) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_observed_view_is_hidden() {
        let m = Movie::new();
        m.observe(true, 0x1000);
        assert!(!m.hides(0x1000));
        m.hide.store(true, Ordering::Relaxed);
        assert!(m.hides(0x1000));
        assert!(!m.hides(0x2000));
        assert!(!m.hides(0));
    }

    #[test]
    fn a_view_reused_by_another_movie_is_forgotten() {
        let m = Movie::new();
        m.hide.store(true, Ordering::Relaxed);
        m.observe(true, 0x1000);
        m.observe(false, 0x2000);
        assert!(m.hides(0x1000));
        m.observe(false, 0x1000);
        assert!(!m.hides(0x1000));
    }

    #[test]
    fn watchdog_expires() {
        assert!(fresh(1000, 1000));
        assert!(fresh(1500, 1000));
        assert!(!fresh(1501, 1000));
        assert!(fresh(999, 1000));
    }
}
