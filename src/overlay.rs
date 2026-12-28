//! Mode-switch toast: a small pill at top-center.

use pengvin_mod::overlay::Overlay;

pub fn draw_toast(surface: &Overlay, text: &str, alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    let ui = (surface.height / 1080.0).max(0.5);
    let scale = ui;
    let (tw, th) = surface.measure(text, scale);
    let (w, h) = (tw + 36.0 * ui, th + 18.0 * ui);
    let (x, y) = ((surface.width - w) * 0.5, 36.0 * ui);
    surface.rect(x, y, w, h, [0.05, 0.06, 0.08, 0.78 * alpha], h * 0.5);
    surface.outline(x, y, w, h, [1.0, 1.0, 1.0, 0.16 * alpha], h * 0.5, ui);
    surface.text(
        x + (w - tw) * 0.5,
        y + (h - th) * 0.5,
        text,
        scale,
        [0.96, 0.97, 0.98, alpha],
        0,
    );
}
