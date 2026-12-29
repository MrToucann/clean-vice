//! Per-movie draw suppression for title 1.0.2.1.
//!
//! The UI renderer rebuilds a list of `0x30`-byte draw items every frame, one per live movie:
//! - `ITEM_BUILD(element, item)`: `element+0x78` is the movie instance; its `+0xB0` points at the
//!   movie's name hash. The finished item holds the movie view at `+0x18`.
//! - `ITEM_DRAW(item)`: returns at once when `item+0x18` is null, otherwise draws the view.
//!
//! `ITEM_BUILD` tells us which view is the `hud` or `minimap` movie. Skipping `ITEM_DRAW` for one
//! is the title's own null-view path: no command is recorded, so no GPU state is left open.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

use pengvin_mod::detours::{DetourDesc, HOOK_OK};
use pengvin_mod::{Host, LogLevel};

/// PE timestamp and image size of title 1.0.2.1.
const TITLE_TIMESTAMP: u32 = 0x6AF7_83D4;
const TITLE_IMAGE_SIZE: u32 = 0x0B06_D000;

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
/// Long enough to ride out spawn and asset-load hitches.
const STALE_MS: u64 = 2000;

type BuildFn = unsafe extern "win64" fn(usize, usize) -> usize;
type DrawFn = unsafe extern "win64" fn(usize) -> usize;

const VIEW_SLOTS: usize = 8;
const HASH_SLOTS: usize = 16;

/// One title movie: the views it draws with, and whether the mod wants it hidden.
struct Movie {
    views: [AtomicUsize; VIEW_SLOTS],
    /// Ring index used once every slot is taken.
    next: AtomicUsize,
    hide: AtomicBool,
}

impl Movie {
    const fn new() -> Self {
        Self {
            views: [const { AtomicUsize::new(0) }; VIEW_SLOTS],
            next: AtomicUsize::new(0),
            hide: AtomicBool::new(false),
        }
    }

    fn holds(&self, view: usize) -> bool {
        self.views.iter().any(|v| v.load(Ordering::Acquire) == view)
    }

    /// Records the view of a built item, dropping a stale match when a view is reused elsewhere.
    fn observe(&self, is_this_movie: bool, view: usize) {
        if view == 0 {
            return;
        }
        if !is_this_movie {
            for slot in &self.views {
                let _ = slot.compare_exchange(view, 0, Ordering::Release, Ordering::Relaxed);
            }
        } else if !self.holds(view) {
            let free = self
                .views
                .iter()
                .position(|v| v.load(Ordering::Relaxed) == 0);
            let slot =
                free.unwrap_or_else(|| self.next.fetch_add(1, Ordering::Relaxed) % VIEW_SLOTS);
            self.views[slot].store(view, Ordering::Release);
        }
    }

    fn hides(&self, view: usize) -> bool {
        view != 0 && self.hide.load(Ordering::Relaxed) && self.holds(view)
    }

    fn seen(&self) -> bool {
        self.views.iter().any(|v| v.load(Ordering::Relaxed) != 0)
    }
}

/// Adds a movie hash to the table once; full tables drop new ones. Lock-free for the UI thread.
fn discover(table: &[AtomicU32; HASH_SLOTS], hash: u32) {
    if hash == 0 || hash == HUD || hash == MINIMAP {
        return;
    }
    for slot in table {
        match slot.compare_exchange(0, hash, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return,
            Err(held) if held == hash => return,
            Err(_) => {}
        }
    }
}

static OTHER_MOVIES: [AtomicU32; HASH_SLOTS] = [const { AtomicU32::new(0) }; HASH_SLOTS];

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

/// Whether this is the one title build the RVAs and layouts are valid for.
pub(crate) fn supported_build(host: &Host) -> bool {
    host.title_timestamp() == TITLE_TIMESTAMP && host.title_image_size() == TITLE_IMAGE_SIZE
}

pub(crate) fn read<T: Copy>(host: &Host, addr: usize) -> Option<T> {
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
    discover(&OTHER_MOVIES, hash);
    Some(())
}

unsafe extern "win64" fn build_detour(element: usize, item: usize) -> usize {
    // SAFETY: the host stores the original before the detour goes live; arguments pass through.
    let result = unsafe {
        std::mem::transmute::<usize, BuildFn>(BUILD_ORIGINAL.load(Ordering::Acquire))(element, item)
    };
    // The original already ran; a panic in our bookkeeping must not unwind into the title.
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if item != 0 {
            let _ = observe_item(element, item);
        }
    }));
    result
}

unsafe extern "win64" fn draw_detour(item: usize) -> usize {
    // A panic here means "do not skip": the original below still draws the item.
    let skip = catch_unwind(AssertUnwindSafe(|| {
        if item == 0
            || !(HUD_MOVIE.hide.load(Ordering::Relaxed)
                || MINIMAP_MOVIE.hide.load(Ordering::Relaxed))
        {
            return false;
        }
        // SAFETY: the title's own first access is a read of this same field.
        let view = unsafe { ((item + ITEM_VIEW) as *const usize).read() };
        (HUD_MOVIE.hides(view) || MINIMAP_MOVIE.hides(view))
            && fresh(now_ms(), LAST_TICK_MS.load(Ordering::Relaxed))
    }))
    .unwrap_or(false);
    if skip {
        return 0;
    }
    // SAFETY: as in `build_detour`.
    unsafe { std::mem::transmute::<usize, DrawFn>(DRAW_ORIGINAL.load(Ordering::Acquire))(item) }
}

/// Both links, or none: hiding needs the pair.
#[derive(Debug, Default)]
pub struct DrawHooks {
    handles: Vec<u64>,
    /// How many entries of `OTHER_MOVIES` have been logged.
    logged: usize,
}

impl DrawHooks {
    pub fn install(host: Host) -> Self {
        let _ = HOST.set(host);
        let _ = CLOCK.set(Instant::now());
        let mut hooks = Self::default();
        // The RVAs and layouts above are only valid for this exact title build.
        if !supported_build(&host) {
            host.log(
                LogLevel::Warn,
                "unsupported title build; HUD and minimap hiding unavailable",
            );
            return hooks;
        }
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
        (HUD_MOVIE.seen(), MINIMAP_MOVIE.seen())
    }

    /// Script tick: logs movies first seen since the last call.
    pub fn log_discovered(&mut self, host: Host) {
        while let Some(slot) = OTHER_MOVIES.get(self.logged) {
            let hash = slot.load(Ordering::Relaxed);
            if hash == 0 {
                break;
            }
            host.log(LogLevel::Debug, &format!("ui movie seen: {hash:#010x}"));
            self.logged += 1;
        }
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
    fn several_views_hide_together() {
        let m = Movie::new();
        m.hide.store(true, Ordering::Relaxed);
        assert!(!m.seen());
        m.observe(true, 0x1000);
        m.observe(true, 0x2000);
        m.observe(true, 0x1000);
        assert!(m.seen() && m.hides(0x1000) && m.hides(0x2000));
        m.observe(false, 0x1000);
        assert!(!m.hides(0x1000) && m.hides(0x2000));
        // The freed slot is filled before any live view is evicted.
        for i in 0..VIEW_SLOTS - 1 {
            m.observe(true, 0x3000 + i);
        }
        assert!(m.hides(0x2000));
        m.observe(true, 0x9000);
        assert!(m.hides(0x9000));
    }

    #[test]
    fn other_movie_hashes_are_recorded_once() {
        let table = [const { AtomicU32::new(0) }; HASH_SLOTS];
        for hash in [HUD, 0, 5, 5, MINIMAP, 6] {
            discover(&table, hash);
        }
        let held: Vec<u32> = table.iter().map(|s| s.load(Ordering::Relaxed)).collect();
        assert_eq!(held[..3], [5, 6, 0]);
    }

    #[test]
    fn watchdog_expires() {
        assert!(fresh(1000, 1000));
        assert!(fresh(3000, 1000));
        assert!(!fresh(3001, 1000));
        assert!(fresh(999, 1000));
    }
}
