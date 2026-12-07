//! Crisp supersampled SDF (Signed Distance Field) vector tray icon renderer for HopWay.
//!
//! Renders high-contrast 64×64 RGBA icons (exact 4×/2× integer multiple of 16px/32px OS tray slots)
//! with zero JPEG/PNG scaling blur, distinct full-body state colors, and cached `OnceLock` buffers:
//! - `Open`:      Emerald green squircle (`#10B981` → `#047857`)
//! - `OpenTun`:   Emerald green squircle + bright cyan-blue TUN corner badge (`#38BDF8`)
//! - `Verifying`: Amber gold squircle (`#F59E0B` → `#B45309`) for verifying / auto-failover recovery
//! - `Tripped`:   Crimson red squircle (`#EF4444` → `#B91C1C`) for link outage / IP drift kill-switch
//! - `DailyOnly`: Royal blue squircle (`#3B82F6` → `#1D4ED8`) when core runs without a static exit
//! - `Stopped`:   Slate gray squircle (`#64748B` → `#334155`) + red disconnected corner dot (`#EF4444`)

use std::sync::OnceLock;
use tauri::image::Image;

pub const ICON_SIZE: u32 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrayVisualState {
    Open,
    OpenTun,
    Verifying,
    Tripped,
    DailyOnly,
    Stopped,
}

impl TrayVisualState {
    pub fn from_runtime(gate_state: &str, core_running: bool, tun_active: bool) -> Self {
        if !core_running || gate_state == "core_stopped" {
            return Self::Stopped;
        }
        match gate_state {
            "open" if tun_active => Self::OpenTun,
            "open" => Self::Open,
            "tripped" => Self::Tripped,
            "verifying" | "recovering" => Self::Verifying,
            "unconfigured" => Self::DailyOnly,
            _ => Self::Stopped,
        }
    }

    fn palette(self) -> ([f32; 3], [f32; 3], Option<[f32; 3]>, f32) {
        match self {
            // (top_rgb, bottom_rgb, optional_corner_badge_rgb, glyph_opacity)
            Self::Open => ([16.0, 185.0, 129.0], [4.0, 120.0, 87.0], None, 1.0),
            Self::OpenTun => ([16.0, 185.0, 129.0], [4.0, 120.0, 87.0], Some([56.0, 189.0, 248.0]), 1.0),
            Self::Verifying => ([245.0, 158.0, 11.0], [180.0, 83.0, 9.0], None, 1.0),
            Self::Tripped => ([239.0, 68.0, 68.0], [185.0, 28.0, 28.0], None, 1.0),
            Self::DailyOnly => ([59.0, 130.0, 246.0], [29.0, 78.0, 216.0], None, 1.0),
            Self::Stopped => ([100.0, 116.0, 139.0], [51.0, 65.0, 85.0], Some([239.0, 68.0, 68.0]), 0.88),
        }
    }
}

/// Signed distance to an axis-aligned rounded rectangle centered at `(cx, cy)` with half-extents `(hx, hy)` and radius `r`.
#[inline]
fn sd_round_rect(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - r);
    let qy = (py - cy).abs() - (hy - r);
    let out_x = qx.max(0.0);
    let out_y = qy.max(0.0);
    (out_x * out_x + out_y * out_y).sqrt() + qx.max(qy).min(0.0) - r
}

/// Signed distance to a line segment `a -> b` with round caps of radius `r`.
#[inline]
fn sd_capsule(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, r: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = (bax * bax + bay * bay).max(1e-6);
    let h = ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0);
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt() - r
}

/// Minimum signed distance along a sampled quadratic Bezier curve with stroke radius `r`.
fn sd_quad_bezier(px: f32, py: f32, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), r: f32) -> f32 {
    const STEPS: usize = 16;
    let mut best = f32::MAX;
    let mut prev = p0;
    for i in 1..=STEPS {
        let t = (i as f32) / (STEPS as f32);
        let omt = 1.0 - t;
        let x = omt * omt * p0.0 + 2.0 * omt * t * p1.0 + t * t * p2.0;
        let y = omt * omt * p0.1 + 2.0 * omt * t * p1.1 + t * t * p2.1;
        let d = sd_capsule(px, py, prev.0, prev.1, x, y, r);
        if d < best {
            best = d;
        }
        prev = (x, y);
    }
    best
}

#[inline]
fn smooth_cov(sd: f32) -> f32 {
    // 1px smooth anti-aliasing ramp centered at boundary sd = 0
    (0.5 - sd).clamp(0.0, 1.0)
}

#[inline]
fn blend_over(dst: &mut [f32; 4], src_rgb: [f32; 3], src_a: f32) {
    if src_a <= 0.0 {
        return;
    }
    let a = src_a.clamp(0.0, 1.0);
    let out_a = a + dst[3] * (1.0 - a);
    if out_a > 1e-6 {
        for c in 0..3 {
            dst[c] = (src_rgb[c] * a + dst[c] * dst[3] * (1.0 - a)) / out_a;
        }
    }
    dst[3] = out_a;
}

/// Distance to the HopWay `H` + hopping bridge glyph in 64×64 space (pixel-grid aligned for 16px/32px).
fn sd_hopway_glyph(px: f32, py: f32) -> f32 {
    // Left & right vertical pillars aligned to 4px grid (`x = 20` and `x = 44`) so 16×16 downscale lands cleanly
    let left_bar = sd_capsule(px, py, 20.0, 18.0, 20.0, 46.0, 4.2);
    let right_bar = sd_capsule(px, py, 44.0, 18.0, 44.0, 46.0, 4.2);
    // Signature HopWay curved two-hop bridge from lower-left pillar up to upper-right pillar
    let hop_arc = sd_quad_bezier(px, py, (20.0, 38.0), (30.5, 23.0), (44.0, 26.5), 3.3);
    left_bar.min(right_bar).min(hop_arc)
}

fn render_rgba(state: TrayVisualState) -> Vec<u8> {
    let (top_rgb, bot_rgb, badge_opt, glyph_opacity) = state.palette();
    let size = ICON_SIZE as usize;
    let mut out = vec![0u8; size * size * 4];

    // 2×2 supersampling inside each 64×64 pixel + analytic SDF ramp = ultra-clean edges
    const SUB: usize = 2;
    let sub_f = SUB as f32;

    for y in 0..size {
        for x in 0..size {
            let mut acc = [0.0f32; 4];
            for sy in 0..SUB {
                for sx in 0..SUB {
                    let px = (x as f32) + ((sx as f32) + 0.5) / sub_f;
                    let py = (y as f32) + ((sy as f32) + 0.5) / sub_f;
                    let mut pix = [0.0f32; 4];

                    // 1. Full-bleed rounded squircle `[2..62]` (`hx = hy = 30`, `r = 15.5`)
                    let sd_bg = sd_round_rect(px, py, 32.0, 32.0, 30.0, 30.0, 15.5);
                    let bg_cov = smooth_cov(sd_bg);
                    if bg_cov > 0.0 {
                        let t = ((py - 2.0) / 60.0 * 0.78 + (px - 2.0) / 60.0 * 0.22).clamp(0.0, 1.0);
                        let mut bg_rgb = [
                            top_rgb[0] + (bot_rgb[0] - top_rgb[0]) * t,
                            top_rgb[1] + (bot_rgb[1] - top_rgb[1]) * t,
                            top_rgb[2] + (bot_rgb[2] - top_rgb[2]) * t,
                        ];
                        // Subtle top inner rim highlight for crisp separation on both dark & light taskbars
                        let inner_rim = (1.6 - sd_bg.abs()).clamp(0.0, 1.0) * (1.0 - ((py - 2.0) / 34.0).clamp(0.0, 1.0));
                        for c in &mut bg_rgb {
                            *c = (*c + inner_rim * 34.0).min(255.0);
                        }
                        blend_over(&mut pix, bg_rgb, bg_cov);

                        // 2. Subtle drop-shadow under glyph for extra depth at 16px–24px
                        let sd_shadow = sd_hopway_glyph(px, py - 1.6);
                        let sh_cov = smooth_cov(sd_shadow) * 0.22 * bg_cov;
                        blend_over(&mut pix, [0.0, 0.0, 0.0], sh_cov);

                        // 3. Crisp pure-white HopWay glyph (`H` + curved hop bridge)
                        let sd_glyph = sd_hopway_glyph(px, py);
                        let gl_cov = smooth_cov(sd_glyph) * glyph_opacity * bg_cov;
                        blend_over(&mut pix, [255.0, 255.0, 255.0], gl_cov);
                    }

                    // 4. Optional high-contrast bottom-right status badge (`Stopped` red dot / `OpenTun` cyan dot)
                    if let Some(badge_rgb) = badge_opt {
                        let bx = 51.5f32;
                        let by = 51.5f32;
                        let dist = ((px - bx) * (px - bx) + (py - by) * (py - by)).sqrt();
                        // Dark-slate cutout halo (`r = 11.2`) + crisp colored core (`r = 8.4`)
                        let ring_cov = smooth_cov(dist - 11.2);
                        blend_over(&mut pix, [15.0, 23.0, 42.0], ring_cov * 0.92);
                        let dot_cov = smooth_cov(dist - 8.4);
                        blend_over(&mut pix, badge_rgb, dot_cov);
                    }

                    // Accumulate premultiplied RGBA for clean edge averaging
                    acc[0] += pix[0] * pix[3];
                    acc[1] += pix[1] * pix[3];
                    acc[2] += pix[2] * pix[3];
                    acc[3] += pix[3];
                }
            }

            let samples = (SUB * SUB) as f32;
            let final_a = (acc[3] / samples).clamp(0.0, 1.0);
            let idx = (y * size + x) * 4;
            if final_a > 1e-5 {
                out[idx] = (acc[0] / acc[3]).round().clamp(0.0, 255.0) as u8;
                out[idx + 1] = (acc[1] / acc[3]).round().clamp(0.0, 255.0) as u8;
                out[idx + 2] = (acc[2] / acc[3]).round().clamp(0.0, 255.0) as u8;
                out[idx + 3] = (final_a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

pub fn icon_for_state(state: TrayVisualState) -> Image<'static> {
    struct CachedIcons {
        open: Vec<u8>,
        open_tun: Vec<u8>,
        verifying: Vec<u8>,
        tripped: Vec<u8>,
        daily_only: Vec<u8>,
        stopped: Vec<u8>,
    }
    static CACHE: OnceLock<CachedIcons> = OnceLock::new();
    let cached = CACHE.get_or_init(|| CachedIcons {
        open: render_rgba(TrayVisualState::Open),
        open_tun: render_rgba(TrayVisualState::OpenTun),
        verifying: render_rgba(TrayVisualState::Verifying),
        tripped: render_rgba(TrayVisualState::Tripped),
        daily_only: render_rgba(TrayVisualState::DailyOnly),
        stopped: render_rgba(TrayVisualState::Stopped),
    });
    let bytes = match state {
        TrayVisualState::Open => &cached.open,
        TrayVisualState::OpenTun => &cached.open_tun,
        TrayVisualState::Verifying => &cached.verifying,
        TrayVisualState::Tripped => &cached.tripped,
        TrayVisualState::DailyOnly => &cached.daily_only,
        TrayVisualState::Stopped => &cached.stopped,
    };
    Image::new_owned(bytes.clone(), ICON_SIZE, ICON_SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel_at(rgba: &[u8], x: usize, y: usize) -> [u8; 4] {
        let idx = (y * (ICON_SIZE as usize) + x) * 4;
        [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]]
    }

    #[test]
    fn renders_distinct_colors_and_crisp_white_glyph_for_each_tray_state() {
        let open = render_rgba(TrayVisualState::Open);
        let tripped = render_rgba(TrayVisualState::Tripped);
        let verifying = render_rgba(TrayVisualState::Verifying);
        let stopped = render_rgba(TrayVisualState::Stopped);
        let open_tun = render_rgba(TrayVisualState::OpenTun);

        // Background sample at top-center (32, 10): green vs red vs amber vs slate
        let p_open = pixel_at(&open, 32, 10);
        let p_trip = pixel_at(&tripped, 32, 10);
        let p_ver = pixel_at(&verifying, 32, 10);
        let p_stop = pixel_at(&stopped, 32, 10);

        assert!(p_open[1] > p_open[0] + 80, "Open state should be predominantly green: {p_open:?}");
        assert!(p_trip[0] > p_trip[1] + 100, "Tripped state should be predominantly red: {p_trip:?}");
        assert!(p_ver[0] > 180 && p_ver[1] > 100 && p_ver[2] < 50, "Verifying should be amber: {p_ver:?}");
        assert!(p_stop[3] == 255 && (p_stop[0] as i16 - p_stop[1] as i16).abs() < 30, "Stopped background should be neutral slate: {p_stop:?}");

        // Left `H` pillar center (20, 32) should be crisp white
        let glyph = pixel_at(&open, 20, 32);
        assert!(glyph[0] > 245 && glyph[1] > 245 && glyph[2] > 245 && glyph[3] == 255);

        // Corner badge center (52, 52): Stopped = red dot, OpenTun = cyan-blue dot
        let stop_badge = pixel_at(&stopped, 52, 52);
        let tun_badge = pixel_at(&open_tun, 52, 52);
        assert!(stop_badge[0] > stop_badge[2] + 120, "Stopped corner badge should be red: {stop_badge:?}");
        assert!(tun_badge[2] > tun_badge[0] + 120, "OpenTun corner badge should be cyan-blue: {tun_badge:?}");
    }
}
