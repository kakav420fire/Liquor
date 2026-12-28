// Adapted from VODKA v0.8.0 / larp-more-better v0.7.0, GPL-3.0-or-later
//! Liquor's F10 in-game menu: tabs on top, the page's settings as a plain
//! list, and beside it the selected setting, the advisor and the live figures.
//!
//! Renders either:
//! - Live settings menus constructed by `larp_hle::settings::menu` (parsed from
//!   [`super::Panel`] via [`MenuModel::from_panel`] with zero changes to callers), or
//! - Interactive [`LiquorMenuState`] instances (tab switching, row selection,
//!   toggle switches, segmented pickers, sliders, mouse hover & hit-testing,
//!   keyboard/controller navigation, and zero work when closed).
//!
//! It looks like the launcher (`launcher/src/app.css`): flat panels, thin
//! lines, Segoe UI, and the logo's yellow-green for what is on or selected.
//! Every `LARP_OVERLAY_THEME` preset recolours it.

use std::sync::atomic::Ordering;
use std::sync::Mutex;

use super::liquor_perf::draw_text;
use super::canvas::{Canvas, FontStyle, Rect, TextAlign};
use super::theme::{GlassTheme, blend, glass_theme, metrics, rgba};
use super::{Band, Panel, Place, Row, Span, Tone};

/// Logical design size of the floating Liquor F10 menu shell (before outer
/// drop-shadow padding and resolution scaling).
pub(crate) const SHELL_W: f32 = 1140.0;
pub(crate) const SHELL_H: f32 = 680.0;
const SHADOW_PAD: f32 = 24.0;
const VISIBLE_ROWS: usize = 14;
/// The menu is less see-through than F9: it holds more text.
const MENU_OPACITY: f32 = 0.96;
/// Space at the panel's left and right edge (logical px).
const PAD: f32 = 20.0;
/// Space at the side column's edges.
const SIDE_PAD: f32 = 20.0;
/// Space at a row's edges.
const ROW_PAD: f32 = 12.0;
const LOGO_H: f32 = 26.0;
const TAB_FONT: f32 = 14.0;
/// The line over the list with the page's subject and the counter.
const LIST_HEAD_H: f32 = 38.0;

/// Live GPU/system telemetry displayed in the Liquor F10 top bar and ribbon.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct TelemetrySnapshot {
    pub(crate) fps: Option<f32>,
    pub(crate) frame_ms: Option<f32>,
    pub(crate) gpu_busy: Option<f32>,
    pub(crate) vram_used_gb: Option<f32>,
    pub(crate) vram_budget_gb: Option<f32>,
    pub(crate) output_label: Option<String>,
    pub(crate) upscaler_badge: Option<String>,
    pub(crate) fg_badge: Option<String>,
    pub(crate) rt_badge: Option<String>,
    pub(crate) hdr_badge: Option<String>,
}

impl TelemetrySnapshot {
    /// Captures live runtime telemetry from the GPU layer without blocking or
    /// issuing new heavy queries on the present thread.
    pub(crate) fn capture_live() -> Self {
        let sample = super::advisor::latest_sample();
        let perf_rate = super::perf::latest_rate();
        let (fps, frame_ms) = match perf_rate {
            Some((f, ms)) if f.is_finite() && f > 0.0 => (Some(f), Some(ms)),
            _ => match sample.and_then(|s| s.fps).filter(|f| f.is_finite() && *f > 0.0) {
                Some(f) => (Some(f), Some(1000.0 / f)),
                None => (None, None),
            },
        };
        let gpu_busy = sample
            .and_then(|s| s.gpu_busy)
            .or_else(super::perf::gpu_busy)
            .filter(|b| b.is_finite());

        let (vram_used_gb, vram_budget_gb) = match sample.and_then(|s| s.vram) {
            Some(u) if u.budget > 0 => (
                Some(u.used as f32 / (1u64 << 30) as f32),
                Some(u.budget as f32 / (1u64 << 30) as f32),
            ),
            _ => (None, None),
        };

        let output_label = crate::dlss::dispatch_sizes()
            .map(|[rw, rh, ow, oh]| {
                if rw == ow && rh == oh {
                    format!("Native {}", short_res(ow, oh))
                } else {
                    format!("{} -> {}", short_res(rw, rh), short_res(ow, oh))
                }
            })
            .or_else(|| crate::dlss::output_size().map(|(ow, oh)| short_res(ow, oh)));

        let upscaler_badge = crate::dlss::active_preset().map(|preset| format!("DLSS · {preset}"));

        let fg_badge = fg_badge(
            crate::xefg::badge(),
            crate::dlssfg::generated_each(),
            crate::dlssfg::running().map_or("FG", crate::dlssfg::Generator::name),
        );

        let rt_badge = if sample.is_some_and(|s| s.ray_reconstruction) {
            Some("RR ON".to_owned())
        } else if sample.is_some_and(|s| s.neural_rendering) {
            Some("NR ON".to_owned())
        } else {
            None
        };

        let hdr_badge = crate::hdr::hdr_active().then(|| "HDR10".to_owned());

        Self {
            fps,
            frame_ms,
            gpu_busy,
            vram_used_gb,
            vram_budget_gb,
            output_label,
            upscaler_badge,
            fg_badge,
            rt_badge,
            hdr_badge,
        }
    }
}

fn short_res(w: u32, h: u32) -> String {
    match (w, h) {
        (3840, 2160) => "4K".to_owned(),
        (2560, 1440) => "1440p".to_owned(),
        (3440, 1440) => "3440x1440".to_owned(),
        (1920, 1080) => "1080p".to_owned(),
        (1280, 720) => "720p".to_owned(),
        _ => format!("{w}x{h}"),
    }
}

/// Interactive visual control rendered on the right half of a setting row.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RowControl {
    /// Pill toggle switch (`ON` / `OFF`).
    Toggle { on: bool, is_default: bool },
    /// Recessed glass choice pill (`borderless`, `quality`, `DLSS`, etc.).
    Choice { value: String },
    /// Active inline segmented selector (`< value >`) with vector chevrons.
    SegmentedEdit { value: String },
    /// Tactile rounded slider with live value pill and clickable `[Reset]` pill.
    Slider {
        value_text: String,
        fraction: f32,
        start_col: u16,
        end_col: u16,
        reset_col: u16,
        reset_enabled: bool,
        editing: bool,
    },
    /// Environment-locked option (`LARP_*` override).
    EnvLocked { value: String },
    /// Live key/mouse rebind capture state.
    RebindListening { prompt: String },
}

/// One visible setting entry in the left Bento card.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MenuRowView {
    pub(crate) label: String,
    pub(crate) control: RowControl,
    pub(crate) when_text: String,
    pub(crate) when_tone: Tone,
    pub(crate) selected: bool,
    pub(crate) hovered: bool,
}

/// One keycap + label pair in the bottom hint footer bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HintItem {
    pub(crate) key: String,
    pub(crate) action: String,
}

/// Semantic, theme-independent model rendered by [`render_menu`].
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MenuModel {
    pub(crate) tabs: Vec<String>,
    pub(crate) active_tab: usize,
    pub(crate) hovered_tab: Option<usize>,
    pub(crate) page_subtitle: String,
    pub(crate) cursor_one_based: usize,
    pub(crate) total_items: usize,
    pub(crate) scroll_top: usize,
    pub(crate) rows: Vec<MenuRowView>,
    pub(crate) selected_about: String,
    pub(crate) selected_effect: String,
    pub(crate) effect_tone: Tone,
    pub(crate) status_note: String,
    pub(crate) status_tone: Tone,
    pub(crate) limiter_text: String,
    pub(crate) limiter_tone: Tone,
    pub(crate) hints: Vec<HintItem>,
    pub(crate) telemetry: TelemetrySnapshot,
}

/// Routes the middle slot to the glass renderer. Only F10 has a menu model.
pub(crate) fn is_settings_menu(panel: &Panel) -> bool {
    is_f10(panel) || is_screenshot_toast(panel)
}

pub(crate) fn is_f10(panel: &Panel) -> bool {
    panel.columns >= 70
        && panel.rows.first().is_some_and(|r| {
            r.band == Band::Title
                && r.spans.len() >= 2
                && r.spans[0].text.eq_ignore_ascii_case("Settings")
        })
        && panel.rows.iter().filter(|r| r.band == Band::Rule).count() >= 2
}

impl MenuModel {
    /// Parses a live [`Panel`] from `larp_hle::settings::menu` into a structured
    /// [`MenuModel`] enriched with `telemetry`.
    pub(crate) fn from_panel(panel: &Panel, telemetry: TelemetrySnapshot) -> Option<Self> {
        if !is_f10(panel) {
            return None;
        }
        // Row 0: Title bar with tabs.
        let mut tabs = Vec::new();
        let mut active_tab = 0usize;
        for span in panel.rows[0].spans.iter().skip(1) {
            let trimmed = span.text.trim();
            let is_active =
                (trimmed.starts_with('[') && trimmed.ends_with(']')) || span.tone == Tone::Value;
            let name = trimmed
                .strip_prefix('[')
                .and_then(|s| s.strip_suffix(']'))
                .unwrap_or(trimmed)
                .trim()
                .to_owned();
            if is_active {
                active_tab = tabs.len();
            }
            tabs.push(name);
        }
        if tabs.is_empty() {
            return None;
        }

        // Locate rule indices separating header, rows, inspector, and footer hints.
        let mut rules = panel
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| (r.band == Band::Rule).then_some(i));
        let r0 = rules.next()?;
        let r1 = rules.next()?;
        let r2 = rules.next().unwrap_or(panel.rows.len());

        // Header rows between title and first rule: Limiter + page subtitle/counter.
        let mut limiter_text = "measuring...".to_owned();
        let mut limiter_tone = Tone::Dim;
        let mut page_subtitle = String::new();
        let mut cursor_one_based = 1usize;
        let mut total_items = 0usize;

        for row in &panel.rows[1..r0] {
            if let Some(first) = row.spans.first() {
                if first.text.trim().eq_ignore_ascii_case("Limiter:") {
                    if let Some(val) = row.spans.get(1) {
                        limiter_text = val.text.trim().to_owned();
                        limiter_tone = val.tone;
                    }
                } else {
                    page_subtitle = first.text.trim().to_owned();
                    if let Some(counter) = row.spans.get(1)
                        && let Some((a, b)) = counter.text.trim().split_once('/')
                    {
                        cursor_one_based = a.trim().parse().unwrap_or(1);
                        total_items = b.trim().parse().unwrap_or(0);
                    }
                }
            }
        }

        // Visible setting rows between r0 and r1.
        let mut rows = Vec::with_capacity(VISIBLE_ROWS);
        let mut selected_in_view = 0usize;
        for row in &panel.rows[r0 + 1..r1] {
            match row.band {
                Band::Slider {
                    selected,
                    start,
                    end,
                    mark,
                } => {
                    let label = row
                        .spans
                        .first()
                        .map_or_else(String::new, |s| s.text.trim().to_owned());
                    let value_text = row
                        .spans
                        .get(1)
                        .map_or_else(String::new, |s| s.text.trim().to_owned());
                    let reset_span = row.spans.get(2);
                    let reset_col = reset_span.map_or(60, |s| s.column);
                    let reset_enabled = reset_span.is_some_and(|s| s.tone != Tone::Dim);
                    let (when_text, when_tone) = row
                        .spans
                        .get(3)
                        .map_or_else(|| ("now".to_owned(), Tone::Now), |s| {
                            (s.text.trim().to_owned(), s.tone)
                        });
                    if selected {
                        selected_in_view = rows.len();
                    }
                    rows.push(MenuRowView {
                        label,
                        control: RowControl::Slider {
                            value_text,
                            fraction: f32::from(mark) / f32::from(u16::MAX),
                            start_col: start,
                            end_col: end,
                            reset_col,
                            reset_enabled,
                            editing: selected,
                        },
                        when_text,
                        when_tone,
                        selected,
                        hovered: false,
                    });
                }
                Band::Plain | Band::Selected => {
                    if row.spans.is_empty() {
                        continue;
                    }
                    let selected = row.band == Band::Selected;
                    if selected {
                        selected_in_view = rows.len();
                    }
                    let label = row.spans[0].text.trim().to_owned();
                    let val_span = row.spans.get(1);
                    let when_span = row.spans.get(2);
                    let val_text = val_span.map_or("", |s| s.text.trim());
                    let val_tone = val_span.map_or(Tone::Value, |s| s.tone);
                    let when_text = when_span.map_or_else(String::new, |s| s.text.trim().to_owned());
                    let when_tone = when_span.map_or(Tone::Dim, |s| s.tone);

                    let control = classify_row_control(val_text, val_tone, &when_text);
                    rows.push(MenuRowView {
                        label,
                        control,
                        when_text,
                        when_tone,
                        selected,
                        hovered: false,
                    });
                }
                _ => {}
            }
        }

        if total_items == 0 {
            total_items = rows.len();
        }
        let scroll_top = cursor_one_based
            .saturating_sub(1)
            .saturating_sub(selected_in_view);

        // Inspector rows between r1 and r2: 2 about lines, 2 effect lines, 1 status line.
        let inspector = &panel.rows[r1 + 1..r2.min(panel.rows.len())];
        let join_lines = |slice: &[super::Row]| -> (String, Tone) {
            let mut out = String::new();
            let mut tone = Tone::Text;
            for r in slice {
                if let Some(s) = r.spans.first() {
                    let t = s.text.trim();
                    if !t.is_empty() {
                        if out.is_empty() {
                            tone = s.tone;
                        } else {
                            out.push(' ');
                        }
                        out.push_str(t);
                    }
                }
            }
            (out, tone)
        };
        let about_end = inspector.len().min(2);
        let effect_end = inspector.len().min(4);
        let (selected_about, _) = join_lines(&inspector[..about_end]);
        let (selected_effect, effect_tone) = join_lines(&inspector[about_end..effect_end]);
        let (status_note, status_tone) = if inspector.len() > 4 {
            join_lines(&inspector[4..])
        } else {
            (String::new(), Tone::Dim)
        };

        // Footer hints after r2.
        let hints_raw = panel
            .rows
            .get(r2 + 1)
            .and_then(|r| r.spans.first())
            .map_or("", |s| s.text.trim());
        let hints = parse_hints(hints_raw);

        Some(Self {
            tabs,
            active_tab,
            hovered_tab: None,
            page_subtitle,
            cursor_one_based,
            total_items,
            scroll_top,
            rows,
            selected_about,
            selected_effect,
            effect_tone,
            status_note,
            status_tone,
            limiter_text,
            limiter_tone,
            hints,
            telemetry,
        })
    }

    pub(crate) fn selected_row(&self) -> Option<&MenuRowView> {
        self.rows.iter().find(|r| r.selected).or_else(|| self.rows.first())
    }
}

fn classify_row_control(val_text: &str, val_tone: Tone, when_text: &str) -> RowControl {
    if when_text.eq_ignore_ascii_case("listening")
        || (val_text.starts_with('[') && val_text.contains("Press"))
    {
        return RowControl::RebindListening {
            prompt: val_text
                .trim_matches(|c| c == '[' || c == ']')
                .trim()
                .to_owned(),
        };
    }
    if let Some(inner) = val_text
        .strip_prefix('<')
        .and_then(|s| s.strip_suffix('>'))
    {
        return RowControl::SegmentedEdit {
            value: inner.trim().to_owned(),
        };
    }
    if val_tone == Tone::Fixed || when_text.eq_ignore_ascii_case("environment") {
        return RowControl::EnvLocked {
            value: val_text.to_owned(),
        };
    }
    if val_text.eq_ignore_ascii_case("on") {
        return RowControl::Toggle {
            on: true,
            is_default: false,
        };
    }
    if val_text.eq_ignore_ascii_case("off") {
        return RowControl::Toggle {
            on: false,
            is_default: false,
        };
    }
    if val_text.eq_ignore_ascii_case("default (on)") {
        return RowControl::Toggle {
            on: true,
            is_default: true,
        };
    }
    if val_text.eq_ignore_ascii_case("default (off)") {
        return RowControl::Toggle {
            on: false,
            is_default: true,
        };
    }
    RowControl::Choice {
        value: val_text.to_owned(),
    }
}

fn parse_hints(raw: &str) -> Vec<HintItem> {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("mouse1") || lower.contains("delete clear") {
        return vec![
            HintItem { key: "Key / Mouse".into(), action: "Bind".into() },
            HintItem { key: "Del".into(), action: "Clear".into() },
            HintItem { key: "Esc".into(), action: "Cancel".into() },
        ];
    }
    if lower.contains("down reset") {
        return vec![
            HintItem { key: "Left/Right".into(), action: "Adjust".into() },
            HintItem { key: "Down".into(), action: "Reset".into() },
            HintItem { key: "Enter / A".into(), action: "Save".into() },
            HintItem { key: "Esc / B".into(), action: "Cancel".into() },
        ];
    }
    if lower.contains("preview") && lower.contains("cancel") {
        return vec![
            HintItem {
                key: "Left/Right".into(),
                action: "Preview".into(),
            },
            HintItem {
                key: "Enter / A".into(),
                action: "Keep".into(),
            },
            HintItem {
                key: "Esc / B".into(),
                action: "Cancel".into(),
            },
        ];
    }
    if lower.contains("choose") && lower.contains("cancel") {
        return vec![
            HintItem { key: "Left/Right".into(), action: "Choose".into() },
            HintItem { key: "Enter / A".into(), action: "Apply".into() },
            HintItem { key: "Esc / B".into(), action: "Cancel".into() },
        ];
    }
    vec![
        HintItem { key: "Arrows / D-Pad".into(), action: "Navigate".into() },
        HintItem { key: "L/R / LB·RB".into(), action: "Tab".into() },
        HintItem { key: "Enter / A".into(), action: "Toggle / Edit".into() },
        HintItem { key: "Esc / B".into(), action: "Close".into() },
        HintItem { key: "F10".into(), action: "Hide".into() },
    ]
}

// ============================================================================
// Exact Layout Geometry & Hit-Testing (Single Source of Truth)
// ============================================================================

/// Exact slider pixel bounds in output-frame coordinates (used by
/// `overlay::menu_slider_column` so mouse dragging & `[Reset]` clicks align to
/// the exact painted Liquor slider!).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SliderHitBox {
    pub(crate) row_index: usize,
    pub(crate) row_rect: Rect,
    pub(crate) track_rect: Rect,
    pub(crate) reset_rect: Rect,
    pub(crate) start_col: f32,
    pub(crate) end_col: f32,
    pub(crate) reset_col: f32,
}

/// Interactive hit target inside the rendered Liquor F10 menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HitTarget {
    Tab(usize),
    Row(usize),
    Toggle(usize),
    SliderTrack(usize),
    SliderReset(usize),
}

/// Computed pixel layout of the Liquor F10 menu in both canvas-local and
/// output-screen coordinates.
#[derive(Debug, Clone, Default)]
pub(crate) struct MenuLayout {
    pub(crate) scale: f32,
    pub(crate) canvas_w: u32,
    pub(crate) canvas_h: u32,
    /// Top-left of the canvas when centered in the output frame.
    pub(crate) origin_x: f32,
    pub(crate) origin_y: f32,
    pub(crate) shell: Rect,
    pub(crate) header: Rect,
    pub(crate) left_card: Rect,
    pub(crate) right_inspector: Rect,
    pub(crate) right_advisor: Rect,
    pub(crate) right_status: Rect,
    pub(crate) footer: Rect,
    #[allow(dead_code)]
    pub(crate) tab_rail: Rect,
    pub(crate) tab_rects: smallvec::SmallVec<[Rect; 16]>,
    pub(crate) row_rects: smallvec::SmallVec<[Rect; 16]>,
    pub(crate) toggle_rects: smallvec::SmallVec<[Option<Rect>; 16]>,
    pub(crate) sliders: smallvec::SmallVec<[SliderHitBox; 16]>,
}

impl MenuLayout {
    /// Computes responsive layout scaling for output `(out_w, out_h)`.
    /// Returns `None` only for impossibly tiny outputs (< 640x360).
    pub(crate) fn compute(model: &MenuModel, out_w: u32, out_h: u32) -> Option<Self> {
        if out_w < 640 || out_h < 360 {
            return None;
        }
        // Full size at 1080p, scaling smoothly
        // up to 4K and gracefully down to 720p with zero clipping on ultrawide.
        let natural = (out_h as f32 / 1080.0).min(out_w as f32 / 1600.0);
        let max_fit_w = (out_w as f32 * 0.94) / (SHELL_W + 2.0 * SHADOW_PAD);
        let max_fit_h = (out_h as f32 * 0.94) / (SHELL_H + 2.0 * SHADOW_PAD);
        let min_fit = max_fit_w.min(max_fit_h);
        let scale = if natural > min_fit {
            min_fit
        } else {
            natural.max(min_fit.min(0.84))
        }
        .clamp(0.48, 2.25);

        let pad = (SHADOW_PAD * scale).round();
        let sw = (SHELL_W * scale).round();
        let sh = (SHELL_H * scale).round();
        let canvas_w = ((sw + 2.0 * pad).round() as u32).min(out_w);
        let canvas_h = ((sh + 2.0 * pad).round() as u32).min(out_h);
        let origin_x = ((out_w.saturating_sub(canvas_w)) / 2) as f32;
        let origin_y = ((out_h.saturating_sub(canvas_h)) / 2) as f32;

        let s = |v: f32| v * scale;
        let shell = Rect::new(pad, pad, sw, sh);
        let header_h = s(56.0);
        let header = Rect::new(shell.x, shell.y, shell.w, header_h);
        let footer_h = s(40.0);
        let footer = Rect::new(shell.x, shell.bottom() - footer_h, shell.w, footer_h);

        // The list on the left, the side column's three parts on the right.
        let body_y = header.bottom();
        let body_h = footer.y - body_y;
        let left_w = (shell.w * 0.665).round();
        let right_w = shell.w - left_w;
        let left_card = Rect::new(shell.x, body_y, left_w, body_h);
        let right_x = left_card.right();
        let inspector_h = (body_h * 0.425).round();
        let advisor_h = (body_h * 0.185).round();
        let right_inspector = Rect::new(right_x, body_y, right_w, inspector_h);
        let right_advisor = Rect::new(right_x, right_inspector.bottom(), right_w, advisor_h);
        let right_status =
            Rect::new(right_x, right_advisor.bottom(), right_w, body_h - inspector_h - advisor_h);

        // Tabs right after the logo, as in the launcher's header.
        let tab_gap = s(4.0);
        let tab_h = s(32.0);
        let tab_widths: smallvec::SmallVec<[f32; 16]> = model
            .tabs
            .iter()
            .map(|name| Canvas::measure_text(FontStyle::Ui, s(TAB_FONT), name).0 + s(28.0))
            .collect();
        let total_tabs_w: f32 = tab_widths.iter().sum::<f32>()
            + tab_gap * tab_widths.len().saturating_sub(1) as f32;
        let rail_x = shell.x + s(PAD) + super::liquor_perf::logo_width(s(LOGO_H)) + s(24.0);
        let rail_y = header.center_y() - tab_h * 0.5;
        let tab_rail = Rect::new(rail_x, rail_y, total_tabs_w, tab_h);
        let mut tab_rects = smallvec::SmallVec::new();
        let mut tx = rail_x;
        for w in tab_widths {
            tab_rects.push(Rect::new(tx, rail_y, w, tab_h));
            tx += w + tab_gap;
        }

        // Setting rows.
        let rows_top = left_card.y + s(LIST_HEAD_H);
        let rows_bottom = left_card.bottom() - s(8.0);
        let slot_h = (rows_bottom - rows_top) / VISIBLE_ROWS as f32;
        let row_h = (slot_h - s(2.0)).max(s(18.0));
        let row_x = left_card.x + s(PAD - ROW_PAD);
        let row_w = left_card.w - 2.0 * s(PAD - ROW_PAD) - s(4.0);

        let mut row_rects = smallvec::SmallVec::new();
        let mut toggle_rects = smallvec::SmallVec::new();
        let mut sliders = smallvec::SmallVec::new();

        for (i, row) in model.rows.iter().take(VISIBLE_ROWS).enumerate() {
            let ry = rows_top + i as f32 * slot_h + (slot_h - row_h) * 0.5;
            let r = Rect::new(row_x, ry, row_w, row_h);
            row_rects.push(r);

            let (ctrl_x0, ctrl_x1) = control_zone(r, scale);

            match &row.control {
                RowControl::Toggle { .. } => {
                    let sw_w = s(38.0);
                    let sw_h = s(20.0).min(r.h - s(6.0));
                    let sw_rect = Rect::new(ctrl_x1 - sw_w, r.center_y() - sw_h * 0.5, sw_w, sw_h);
                    toggle_rects.push(Some(sw_rect));
                }
                RowControl::Slider {
                    start_col,
                    end_col,
                    reset_col,
                    ..
                } => {
                    toggle_rects.push(None);
                    let val_w = s(84.0);
                    let reset_w = s(56.0);
                    let reset_h = s(22.0).min(r.h - s(6.0));
                    let gap = s(14.0);
                    let track_x = ctrl_x0 + val_w + gap;
                    let reset_x = ctrl_x1 - reset_w;
                    let track_w = (reset_x - gap - track_x).max(s(50.0));
                    let track_h = s(4.0).max(3.0);
                    let track_rect = Rect::new(
                        track_x,
                        r.center_y() - track_h * 0.5,
                        track_w,
                        track_h,
                    );
                    let reset_rect = Rect::new(
                        reset_x,
                        r.center_y() - reset_h * 0.5,
                        reset_w,
                        reset_h,
                    );
                    sliders.push(SliderHitBox {
                        row_index: i,
                        row_rect: r,
                        track_rect,
                        reset_rect,
                        start_col: f32::from(*start_col),
                        end_col: f32::from(*end_col),
                        reset_col: f32::from(*reset_col),
                    });
                }
                _ => {
                    toggle_rects.push(None);
                }
            }
        }

        Some(Self {
            scale,
            canvas_w,
            canvas_h,
            origin_x,
            origin_y,
            shell,
            header,
            left_card,
            right_inspector,
            right_advisor,
            right_status,
            footer,
            tab_rail,
            tab_rects,
            row_rects,
            toggle_rects,
            sliders,
        })
    }

    /// Converts normalized output cursor `[u, v]` in `[0, 1]` to canvas-local pixels.
    #[inline]
    pub(crate) fn cursor_to_local(&self, out_w: u32, out_h: u32, [u, v]: [f32; 2]) -> (f32, f32) {
        let px = u * out_w as f32;
        let py = v * out_h as f32;
        (px - self.origin_x, py - self.origin_y)
    }

    /// Hit-tests a normalized output cursor `[u, v]` against all interactive
    /// elements in the Liquor menu.
    pub(crate) fn hit_test(&self, out_w: u32, out_h: u32, cursor: [f32; 2]) -> Option<HitTarget> {
        let (lx, ly) = self.cursor_to_local(out_w, out_h, cursor);
        if !self.shell.contains(lx, ly) {
            return None;
        }
        for (i, rect) in self.tab_rects.iter().enumerate() {
            if rect.contains(lx, ly) {
                return Some(HitTarget::Tab(i));
            }
        }
        for slider in &self.sliders {
            if slider.reset_rect.contains(lx, ly) {
                return Some(HitTarget::SliderReset(slider.row_index));
            }
            let hit_track = Rect::new(
                slider.track_rect.x - 8.0 * self.scale,
                slider.row_rect.y,
                slider.track_rect.w + 16.0 * self.scale,
                slider.row_rect.h,
            );
            if hit_track.contains(lx, ly) {
                return Some(HitTarget::SliderTrack(slider.row_index));
            }
        }
        for (i, rect) in self.row_rects.iter().enumerate() {
            if rect.contains(lx, ly) {
                if self.toggle_rects.get(i).and_then(|o| *o).is_some_and(|t| t.contains(lx, ly)) {
                    return Some(HitTarget::Toggle(i));
                }
                return Some(HitTarget::Row(i));
            }
        }
        None
    }

    /// Maps normalized output cursor `[u, v]` onto the synthetic grid column
    /// expected by `larp_hle::settings::menu::fov` (`start_col..=end_col` for
    /// the slider track and `reset_col..reset_col+7` for the `[Reset]` pill).
    pub(crate) fn slider_column(
        &self,
        out_w: u32,
        out_h: u32,
        cursor: [f32; 2],
        dragging: bool,
    ) -> Option<f32> {
        let slider = self.sliders.first()?;
        let (lx, ly) = self.cursor_to_local(out_w, out_h, cursor);
        if !dragging && !(slider.row_rect.y..=slider.row_rect.bottom()).contains(&ly) {
            return None;
        }
        if !dragging && slider.reset_rect.contains(lx, ly) {
            return Some(slider.reset_col + 2.0);
        }
        let span = slider.track_rect.w.max(1.0);
        let t = (lx - slider.track_rect.x) / span;
        if !dragging {
            let pad_t = (8.0 * self.scale) / span;
            if t < -pad_t {
                return Some(slider.start_col - 4.0);
            }
            if t > 1.0 + pad_t {
                // In the gap between track and Reset pill (or past Reset): return
                // a value strictly outside both [start, end] and [reset, reset+7].
                return Some(if lx < slider.reset_rect.x {
                    (slider.end_col + slider.reset_col) * 0.5
                } else {
                    slider.reset_col + 12.0
                });
            }
            let clamped = t.clamp(0.0, 1.0);
            return Some(slider.start_col + clamped * (slider.end_col - slider.start_col));
        }
        Some(slider.start_col + t * (slider.end_col - slider.start_col))
    }
}

// ============================================================================
// Painter
// ============================================================================

/// Cached static backdrop (shadow, panel and the lines between its parts) keyed by canvas geometry & theme.
/// Avoids recomputing millions of per-pixel SDF / radial-glow math on every hover,
/// navigation, or telemetry tick at 4K.
#[derive(Clone)]
struct BackdropCache {
    canvas_w: u32,
    canvas_h: u32,
    scale_bits: u32,
    theme_name: &'static str,
    canvas: Canvas,
}

static BACKDROP_CACHE: std::sync::Mutex<Option<BackdropCache>> = std::sync::Mutex::new(None);

fn backdrop_canvas(layout: &MenuLayout, theme: &GlassTheme) -> Canvas {
    let scale_bits = layout.scale.to_bits();
    let theme_name = theme.palette.name;
    {
        let guard = BACKDROP_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cached) = guard.as_ref()
            && cached.canvas_w == layout.canvas_w
            && cached.canvas_h == layout.canvas_h
            && cached.scale_bits == scale_bits
            && cached.theme_name == theme_name
        {
            return cached.canvas.clone();
        }
    }

    let mut canvas = Canvas::new(layout.canvas_w, layout.canvas_h);
    let s = layout.scale;

    // The same panel as F9's, with thin lines between its parts.
    super::liquor_perf::paint_shell(&mut canvas, layout.shell, s, theme, MENU_OPACITY);
    let line = rgba(theme.palette.border, 255);
    let (x, w) = (layout.shell.x + 1.0, layout.shell.w - 2.0);
    canvas.fill_hline(x, layout.header.bottom().round(), w, 1.0, line);
    canvas.fill_hline(x, layout.footer.y.round(), w, 1.0, line);
    let side = layout.right_inspector;
    canvas.fill_rounded_rect(Rect::new(side.x.round(), side.y, 1.0, layout.footer.y - side.y), 0.0, line);
    for part in [layout.right_advisor, layout.right_status] {
        canvas.fill_hline(part.x + SIDE_PAD * s, part.y.round(), part.w - 2.0 * SIDE_PAD * s, 1.0, line);
    }

    let mut guard = BACKDROP_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(BackdropCache {
        canvas_w: layout.canvas_w,
        canvas_h: layout.canvas_h,
        scale_bits,
        theme_name,
        canvas: canvas.clone(),
    });
    canvas
}

/// Paints the full Liquor F10 In-Game Menu into a premultiplied RGBA [`Canvas`]
/// along with its computed [`MenuLayout`].
pub(crate) fn render_menu(
    model: &MenuModel,
    out_w: u32,
    out_h: u32,
    theme: &GlassTheme,
) -> Option<(Canvas, MenuLayout)> {
    let layout = MenuLayout::compute(model, out_w, out_h)?;
    Some((paint_menu(model, &layout, theme), layout))
}

// Repeated telemetry refreshes can reuse the parsed panel and its hit boxes.
// Panel equality includes every span, tone and band (including restart notices).
struct LiveMenu {
    source: Panel,
    size: (u32, u32),
    model: MenuModel,
    layout: MenuLayout,
}

fn render_live_menu(
    panel: &Panel,
    w: u32,
    h: u32,
    theme: &GlassTheme,
    telemetry: TelemetrySnapshot,
) -> Option<(Canvas, MenuLayout)> {
    thread_local! {
        static LAST: std::cell::RefCell<Option<LiveMenu>> = const { std::cell::RefCell::new(None) };
    }
    LAST.with_borrow_mut(|slot| {
        if let Some(last) = slot.as_mut().filter(|last| last.source == *panel) {
            if last.size != (w, h) {
                last.layout = MenuLayout::compute(&last.model, w, h)?;
                last.size = (w, h);
            }
            last.model.telemetry = telemetry;
        } else {
            let model = MenuModel::from_panel(panel, telemetry)?;
            let layout = MenuLayout::compute(&model, w, h)?;
            *slot = Some(LiveMenu { source: panel.clone(), size: (w, h), model, layout });
        }
        let last = slot.as_ref()?;
        Some((paint_menu(&last.model, &last.layout, theme), last.layout.clone()))
    })
}

fn paint_menu(model: &MenuModel, layout: &MenuLayout, theme: &GlassTheme) -> Canvas {
    let mut canvas = backdrop_canvas(layout, theme);
    paint_header(&mut canvas, model, layout, theme);
    paint_settings_list(&mut canvas, model, layout, theme);
    paint_inspector(&mut canvas, model, layout, theme);
    paint_advisor(&mut canvas, model, layout, theme);
    paint_status(&mut canvas, model, layout, theme);
    paint_footer(&mut canvas, model, layout, theme);
    canvas
}

fn paint_header(canvas: &mut Canvas, model: &MenuModel, layout: &MenuLayout, theme: &GlassTheme) {
    let s = layout.scale;
    let p = &theme.palette;
    let cy = layout.header.center_y();
    super::liquor_perf::draw_logo(canvas, layout.shell.x + PAD * s, cy, LOGO_H * s);

    // Tabs as the launcher's: plain words, the open page in a thin box.
    let radius = metrics::RADIUS_CONTROL * s;
    for (i, (name, &rect)) in model.tabs.iter().zip(&layout.tab_rects).enumerate() {
        let active = i == model.active_tab;
        if active {
            canvas.fill_rounded_rect(rect, radius, rgba(p.surface, 255));
            canvas.stroke_rounded_rect(rect, radius, 1.0, rgba(p.border_strong, 255));
        }
        let fg = if active || model.hovered_tab == Some(i) { p.fg } else { p.fg_muted };
        text_at(canvas, rect.x + rect.w * 0.5, cy, FontStyle::Ui, TAB_FONT * s, fg, TextAlign::Center, name);
    }

    // Live FPS and frame time on the right.
    if let (Some(fps), Some(ms)) = (model.telemetry.fps, model.telemetry.frame_ms) {
        let right = layout.shell.right() - PAD * s;
        let font = 13.0 * s;
        let ms_txt = draw_text!("{ms:.1} ms");
        text_at(canvas, right, cy, FontStyle::Numeric, font, p.fg_muted, TextAlign::Right, &ms_txt);
        let (mw, _) = Canvas::measure_text(FontStyle::Numeric, font, &ms_txt);
        let fps_txt = draw_text!("{fps:.0} FPS");
        text_at(canvas, right - mw - 14.0 * s, cy, FontStyle::Numeric, font, p.fg, TextAlign::Right, &fps_txt);
    }
}

/// One line of text centred vertically on `cy`.
#[allow(clippy::too_many_arguments)]
fn text_at(
    canvas: &mut Canvas,
    x: f32,
    cy: f32,
    style: FontStyle,
    size: f32,
    rgb: [u8; 3],
    align: TextAlign,
    text: &str,
) {
    let (_, h) = Canvas::measure_text(style, size, text);
    canvas.draw_text(x, cy - h * 0.5, style, size, rgba(rgb, 255), align, text);
}

/// [`text_at`] from the left, cut short with an ellipsis at `max_w`.
#[allow(clippy::too_many_arguments)]
fn text_within(
    canvas: &mut Canvas,
    x: f32,
    cy: f32,
    max_w: f32,
    style: FontStyle,
    size: f32,
    rgb: [u8; 3],
    text: &str,
) {
    let (_, h) = Canvas::measure_text(style, size, text);
    canvas.draw_text_ellipsis(x, cy - h * 0.5, max_w, style, size, rgba(rgb, 255), text);
}

/// Text that ends at `right`, or fills `left..right` with an ellipsis when it
/// is longer than that.
#[allow(clippy::too_many_arguments)]
fn text_ending(
    canvas: &mut Canvas,
    left: f32,
    right: f32,
    cy: f32,
    style: FontStyle,
    size: f32,
    rgb: [u8; 3],
    text: &str,
) {
    if Canvas::measure_text(style, size, text).0 <= right - left {
        text_at(canvas, right, cy, style, size, rgb, TextAlign::Right, text);
    } else {
        text_within(canvas, left, cy, (right - left).max(8.0), style, size, rgb, text);
    }
}

/// The few apply times worth a word beside the setting's name. That a choice
/// applies at once is the rule, and the side column says it for the selected one.
fn row_tag<'a>(row: &'a MenuRowView, theme: &GlassTheme) -> Option<(&'a str, [u8; 3])> {
    if row.when_text.trim().is_empty() {
        return None;
    }
    let (short, rgb) = compact_when(&row.when_text, row.when_tone, theme);
    match short {
        "live" | "reset" | "rebind" | "listen" => None,
        // Fixed by a launch option, so it cannot be changed here.
        "env" => Some(("locked", rgb)),
        _ => Some((short, rgb)),
    }
}

fn paint_settings_list(canvas: &mut Canvas, model: &MenuModel, layout: &MenuLayout, theme: &GlassTheme) {
    let s = layout.scale;
    let p = &theme.palette;
    let card = layout.left_card;
    let radius = metrics::RADIUS_CONTROL * s;

    // What the page is about, and where in it the cursor stands.
    let head_cy = card.y + LIST_HEAD_H * s * 0.5 + 2.0 * s;
    let count_txt = draw_text!("{} / {}", model.cursor_one_based, model.total_items.max(1));
    let count_right = card.right() - PAD * s;
    text_at(canvas, count_right, head_cy, FontStyle::Numeric, 12.0 * s, p.fg_subtle, TextAlign::Right, &count_txt);
    let (cw, _) = Canvas::measure_text(FontStyle::Numeric, 12.0 * s, &count_txt);
    let sub_x = card.x + PAD * s;
    let sub_w = count_right - cw - 14.0 * s - sub_x;
    text_within(canvas, sub_x, head_cy, sub_w, FontStyle::Ui, 12.5 * s, p.fg_muted, &model.page_subtitle);

    let label_font = 14.0 * s;
    let val_font = 13.0 * s;
    let mut slider_iter = layout.sliders.iter();

    for (i, (row, &rect)) in model.rows.iter().zip(&layout.row_rects).enumerate() {
        if row.selected {
            canvas.fill_rounded_rect(rect, radius, rgba(p.surface, 255));
            let bar = Rect::new(rect.x, rect.y + 7.0 * s, 2.5 * s, rect.h - 14.0 * s);
            canvas.fill_rounded_rect(bar, bar.w * 0.5, rgba(theme.accent_primary, 255));
        } else if row.hovered {
            canvas.fill_rounded_rect(rect, radius, rgba(p.surface, 140));
        }
        // A thin line under each row, as in the launcher's settings.
        if i + 1 < layout.row_rects.len() {
            canvas.fill_hline(rect.x + ROW_PAD * s, rect.bottom().round(), rect.w - 2.0 * ROW_PAD * s, 1.0, rgba(p.border, 255));
        }

        let cy = rect.center_y();
        let (ctrl_x0, ctrl_x1) = control_zone(rect, s);
        let label_x = rect.x + ROW_PAD * s;
        let label_style = if row.selected { FontStyle::UiSemi } else { FontStyle::Ui };
        let tag = row_tag(row, theme);
        let tag_font = 11.5 * s;
        let tag_w = tag.map_or(0.0, |(t, _)| Canvas::measure_text(FontStyle::Ui, tag_font, t).0 + 10.0 * s);
        let label_max = (ctrl_x0 - label_x - 10.0 * s - tag_w).max(20.0);
        text_within(canvas, label_x, cy, label_max, label_style, label_font, p.fg, &row.label);
        if let Some((tag, rgb)) = tag {
            let (lw, _) = Canvas::measure_text(label_style, label_font, &row.label);
            let x = label_x + lw.min(label_max) + 10.0 * s;
            text_at(canvas, x, cy, FontStyle::Ui, tag_font, rgb, TextAlign::Left, tag);
        }

        match &row.control {
            RowControl::Toggle { on, is_default } => {
                if let Some(sw) = layout.toggle_rects.get(i).and_then(|o| *o) {
                    canvas.draw_pill_switch(sw, *on, row.selected, theme);
                    if *is_default {
                        text_at(canvas, sw.x - 10.0 * s, cy, FontStyle::Ui, 12.0 * s, p.fg_subtle, TextAlign::Right, "default");
                    }
                }
            }
            RowControl::Slider { value_text, fraction, reset_enabled, .. } => {
                if let Some(sl) = slider_iter.next() {
                    let value_right = sl.track_rect.x - 14.0 * s;
                    text_at(canvas, value_right, cy, FontStyle::Numeric, val_font, p.fg, TextAlign::Right, value_text);
                    canvas.draw_slider(sl.track_rect, *fraction, row.selected, theme);
                    let rr = sl.reset_rect;
                    let (line, ink) = if *reset_enabled { (p.border_strong, p.fg) } else { (p.border, p.fg_subtle) };
                    canvas.stroke_rounded_rect(rr, radius, 1.0, rgba(line, 255));
                    text_at(canvas, rr.x + rr.w * 0.5, cy, FontStyle::Ui, 12.0 * s, ink, TextAlign::Center, "Reset");
                }
            }
            RowControl::SegmentedEdit { value } => {
                // Being changed: a box in the accent, an arrow on each side.
                let (vw, _) = Canvas::measure_text(FontStyle::UiSemi, val_font, value);
                let w = (vw + 56.0 * s).clamp(112.0 * s, ctrl_x1 - ctrl_x0);
                let h = 25.0 * s;
                let pill = Rect::new(ctrl_x1 - w, cy - h * 0.5, w, h);
                canvas.fill_rounded_rect(pill, radius, rgba(p.bg, 255));
                canvas.stroke_rounded_rect(pill, radius, 1.0, rgba(theme.accent_primary, 255));
                for (x, right) in [(pill.x + 14.0 * s, false), (pill.right() - 14.0 * s, true)] {
                    canvas.draw_chevron(x, cy, 6.5 * s, right, 1.5 * s, rgba(theme.accent_primary, 255));
                }
                let inner = pill.w - 42.0 * s;
                if vw <= inner {
                    text_at(canvas, pill.x + pill.w * 0.5, cy, FontStyle::UiSemi, val_font, p.fg, TextAlign::Center, value);
                } else {
                    text_within(canvas, pill.x + 21.0 * s, cy, inner, FontStyle::UiSemi, val_font, p.fg, value);
                }
            }
            RowControl::RebindListening { prompt } => {
                text_ending(canvas, ctrl_x0, ctrl_x1, cy, FontStyle::UiSemi, val_font, p.warn, prompt);
            }
            RowControl::EnvLocked { value } => {
                text_ending(canvas, ctrl_x0, ctrl_x1, cy, FontStyle::Ui, val_font, p.warn, value);
            }
            RowControl::Choice { value } => {
                let (style, rgb) = if row.selected { (FontStyle::UiSemi, p.fg) } else { (FontStyle::Ui, p.fg_muted) };
                text_ending(canvas, ctrl_x0, ctrl_x1, cy, style, val_font, rgb, value);
            }
        }
    }

    // A slim scrollbar when the page has more rows than fit.
    if model.total_items > VISIBLE_ROWS {
        let track_w = 3.0 * s;
        let track_y = card.y + LIST_HEAD_H * s;
        let track = Rect::new(card.right() - 8.0 * s, track_y, track_w, card.bottom() - 8.0 * s - track_y);
        let thumb_h = (track.h * VISIBLE_ROWS as f32 / model.total_items as f32).max(24.0 * s);
        let max_scroll = (model.total_items - VISIBLE_ROWS) as f32;
        let at = (model.scroll_top as f32 / max_scroll).clamp(0.0, 1.0);
        let thumb = Rect::new(track.x, track.y + (track.h - thumb_h) * at, track_w, thumb_h);
        canvas.fill_rounded_rect(thumb, track_w * 0.5, rgba(p.border_strong, 255));
    }
}

/// Where a row's control lies: left and right edge.
fn control_zone(row: Rect, s: f32) -> (f32, f32) {
    (row.x + row.w * 0.44, row.right() - ROW_PAD * s)
}

/// The frame generation figure: XeSS's while it is in play (its rate, or what holds it), else the layer's
/// generator `name` at `extra` generated frames to each of the game's; none while nothing generates.
fn fg_badge(xess: Option<String>, extra: u32, name: &str) -> Option<String> {
    xess.or_else(|| (extra > 0).then(|| format!("{name} FG {}x", extra + 1)))
}

/// A status line a restart would change starts with this (`larp_gpu::xefg::menu_status`).
const RESTART_PREFIX: &str = "restart required";

/// The status card's heading for `note`, and whether it warns: a restart-required line is a banner, so F10 never
/// shows a choice as running that only a restart can start.
fn status_heading(note: &str) -> (&'static str, bool) {
    let note = note.trim();
    if note.is_empty() {
        ("Session", false)
    } else if note.get(..RESTART_PREFIX.len()).is_some_and(|head| head.eq_ignore_ascii_case(RESTART_PREFIX)) {
        ("Restart required", true)
    } else {
        ("Status", false)
    }
}

fn compact_when<'a>(raw: &'a str, tone: Tone, theme: &GlassTheme) -> (&'a str, [u8; 3]) {
    let p = &theme.palette;
    match raw.trim().to_ascii_lowercase().as_str() {
        "now" => ("live", p.ok),
        "now, resets" => ("reset", theme.accent_cool),
        "next start" => ("restart", p.warn),
        "environment" => ("env", p.warn),
        "rebind" => ("rebind", p.fg_muted),
        "listening" => ("listen", p.warn),
        _ => (raw.trim(), tone_rgb(tone, theme)),
    }
}

fn tone_rgb(t: Tone, theme: &GlassTheme) -> [u8; 3] {
    let p = &theme.palette;
    match t {
        Tone::Heading => p.fg,
        Tone::Text => p.text(),
        Tone::Dim => p.fg_muted,
        Tone::Value => theme.accent_primary,
        Tone::Fixed => p.warn,
        Tone::Now => p.ok,
        Tone::Later => p.warn,
        Tone::Rgb(rgb) => rgb,
    }
}

/// Paints `lines` from `y` on and gives the y under the last one.
#[allow(clippy::too_many_arguments)]
fn paint_lines(
    canvas: &mut Canvas,
    x: f32,
    mut y: f32,
    line_h: f32,
    style: FontStyle,
    size: f32,
    rgb: [u8; 3],
    lines: &[String],
) -> f32 {
    for line in lines {
        canvas.draw_text(x, y, style, size, rgba(rgb, 255), TextAlign::Left, line);
        y += line_h;
    }
    y
}

/// The side column's first part: the selected setting in full.
fn paint_inspector(canvas: &mut Canvas, model: &MenuModel, layout: &MenuLayout, theme: &GlassTheme) {
    let s = layout.scale;
    let p = &theme.palette;
    let Some(sel) = model.selected_row() else {
        return;
    };
    let area = layout.right_inspector;
    let x = area.x + SIDE_PAD * s;
    let w = area.w - 2.0 * SIDE_PAD * s;

    text_within(canvas, x, area.y + 24.0 * s, w, FontStyle::UiSemi, 17.0 * s, p.fg, &sel.label);

    let value: &str = match &sel.control {
        RowControl::Toggle { on: true, is_default: true } => "On (default)",
        RowControl::Toggle { on: false, is_default: true } => "Off (default)",
        RowControl::Toggle { on: true, .. } => "On",
        RowControl::Toggle { on: false, .. } => "Off",
        RowControl::Choice { value } | RowControl::SegmentedEdit { value } | RowControl::EnvLocked { value } => value,
        RowControl::Slider { value_text, .. } => value_text,
        RowControl::RebindListening { prompt } => prompt,
    };
    let when = match compact_when(&sel.when_text, sel.when_tone, theme) {
        ("live", _) => ("applies at once", p.fg_muted),
        ("reset", _) => ("applies at once, picture resets", p.fg_muted),
        ("restart", rgb) => ("applies at the next start", rgb),
        ("env", rgb) => ("set outside the game", rgb),
        // The value already says it.
        ("rebind" | "listen", _) => ("", p.fg_muted),
        other => other,
    };
    let line_cy = area.y + 47.0 * s;
    let font = 13.0 * s;
    let when_w = if when.0.is_empty() { 0.0 } else { Canvas::measure_text(FontStyle::Ui, font, when.0).0 + 10.0 * s };
    let value_max = (w - when_w).max(40.0 * s);
    text_within(canvas, x, line_cy, value_max, FontStyle::UiSemi, font, theme.accent_primary, value);
    if when_w > 0.0 {
        let vw = Canvas::measure_text(FontStyle::UiSemi, font, value).0.min(value_max);
        text_at(canvas, x + vw + 10.0 * s, line_cy, FontStyle::Ui, font, when.1, TextAlign::Left, when.0);
    }

    // What it does, then when it takes effect.
    let line_h = 18.5 * s;
    let about: &str = if model.selected_about.is_empty() { "" } else { &model.selected_about };
    let effect: &str = if model.selected_effect.is_empty() { "Saved to settings.ini." } else { &model.selected_effect };
    let y = area.y + 66.0 * s;
    let y = paint_lines(canvas, x, y, line_h, FontStyle::Ui, font, p.fg, &Canvas::wrap_text(FontStyle::Ui, font, about, w, 5));
    let effect_rgb = match model.effect_tone {
        Tone::Later | Tone::Fixed => p.warn,
        _ => p.fg_muted,
    };
    let left = ((area.bottom() - 8.0 * s - y - 6.0 * s) / line_h).floor().clamp(1.0, 3.0) as usize;
    let lines = Canvas::wrap_text(FontStyle::Ui, font, effect, w, left);
    paint_lines(canvas, x, y + 6.0 * s, line_h, FontStyle::Ui, font, effect_rgb, &lines);
}

/// The performance advisor: its verdict in a word, and what to do about it.
fn paint_advisor(canvas: &mut Canvas, model: &MenuModel, layout: &MenuLayout, theme: &GlassTheme) {
    let s = layout.scale;
    let p = &theme.palette;
    let area = layout.right_advisor;
    let x = area.x + SIDE_PAD * s;
    let w = area.w - 2.0 * SIDE_PAD * s;
    let head_cy = area.y + 20.0 * s;
    text_at(canvas, x, head_cy, FontStyle::UiSemi, 13.0 * s, p.fg, TextAlign::Left, "Advisor");
    let tag = super::liquor_perf::tag_title(advisor_tag(&model.limiter_text));
    let rgb = match model.limiter_tone {
        Tone::Value | Tone::Text | Tone::Heading | Tone::Dim => p.fg_muted,
        tone => tone_rgb(tone, theme),
    };
    text_at(canvas, x + w, head_cy, FontStyle::Ui, 12.5 * s, rgb, TextAlign::Right, &tag);
    let text = model.limiter_text.replace(" - ", ": ");
    let font = 13.0 * s;
    let lines = Canvas::wrap_text(FontStyle::Ui, font, &text, w, 3);
    paint_lines(canvas, x, area.y + 34.0 * s, 18.5 * s, FontStyle::Ui, font, p.fg_muted, &lines);
}

fn advisor_tag(summary: &str) -> &'static str {
    let up = summary.to_ascii_uppercase();
    if up.contains("VRAM") {
        "VRAM FULL"
    } else if up.contains("SHARED GPU MEMORY") {
        "SHARED FULL"
    } else if up.contains("VIRTUAL MEMORY") {
        "LOW MEMORY"
    } else if up.contains("COMPILING") {
        "SHADERS"
    } else if up.contains("CAP") {
        "FPS CAP"
    } else if up.starts_with("GPU") {
        "GPU BOUND"
    } else if up.starts_with("CPU") {
        "CPU BOUND"
    } else if up.starts_with("NO PROBLEM") {
        "OK"
    } else {
        "LIVE"
    }
}

/// The side column's last part: what the engine reports, then the figures.
fn paint_status(canvas: &mut Canvas, model: &MenuModel, layout: &MenuLayout, theme: &GlassTheme) {
    let s = layout.scale;
    let p = &theme.palette;
    let area = layout.right_status;
    let x = area.x + SIDE_PAD * s;
    let w = area.w - 2.0 * SIDE_PAD * s;

    let (heading, restart) = status_heading(&model.status_note);
    let head_rgb = if restart { p.warn } else { p.fg };
    text_at(canvas, x, area.y + 20.0 * s, FontStyle::UiSemi, 13.0 * s, head_rgb, TextAlign::Left, heading);
    let mut y = area.y + 34.0 * s;
    if !model.status_note.trim().is_empty() {
        let font = 12.5 * s;
        let lines = Canvas::wrap_text(FontStyle::UiSemi, font, &model.status_note, w, 3);
        let rgb = if restart { p.fg } else { p.fg_muted };
        y = paint_lines(canvas, x, y, 17.5 * s, FontStyle::Ui, font, rgb, &lines);
    }

    let t = &model.telemetry;
    // "RR ON" beside the upscaler, HDR beside the output it is on.
    let join = |a: &Option<String>, b: &Option<String>| match (a, b) {
        (Some(a), Some(b)) => Some(format!("{a} \u{00B7} {}", b.trim_end_matches(" ON"))),
        (Some(one), None) | (None, Some(one)) => Some(one.trim_end_matches(" ON").to_owned()),
        (None, None) => None,
    };
    let rows = [
        ("GPU", t.gpu_busy.map(|v| format!("{v:.0}%"))),
        ("VRAM", t.vram_used_gb.zip(t.vram_budget_gb).map(|(used, budget)| format!("{used:.1} of {budget:.1} GB"))),
        ("Output", join(&t.output_label, &t.hdr_badge).map(|v| v.replace("->", "\u{2192}"))),
        ("Upscaler", join(&t.upscaler_badge, &t.rt_badge)),
        ("Frame generation", t.fg_badge.clone()),
    ];
    let step = 20.0 * s;
    let count = rows.iter().filter(|(_, v)| v.is_some()).count() as f32;
    // On the bottom of the column, unless a long note needs the room.
    let mut cy = (area.bottom() - 14.0 * s - count * step).max(y + 4.0 * s) + step * 0.5;
    for (label, value) in rows {
        let Some(value) = value else { continue };
        if cy + step * 0.5 > area.bottom() {
            break;
        }
        let font = 12.5 * s;
        text_at(canvas, x, cy, FontStyle::Ui, font, p.fg_muted, TextAlign::Left, label);
        let (lw, _) = Canvas::measure_text(FontStyle::Ui, font, label);
        text_ending(canvas, x + lw + 12.0 * s, x + w, cy, FontStyle::Numeric, font, p.fg, &value);
        cy += step;
    }
}

fn paint_footer(canvas: &mut Canvas, model: &MenuModel, layout: &MenuLayout, theme: &GlassTheme) {
    let s = layout.scale;
    let p = &theme.palette;
    let foot = layout.footer;
    let cy = foot.center_y();
    let font = 12.0 * s;

    let version = concat!("v", env!("CARGO_PKG_VERSION"));
    let right = foot.right() - PAD * s;
    text_at(canvas, right, cy, FontStyle::Ui, font, p.fg_muted, TextAlign::Right, version);
    let limit = right - Canvas::measure_text(FontStyle::Ui, font, version).0 - 20.0 * s;

    let mut x = foot.x + PAD * s;
    for hint in &model.hints {
        let (kw, _) = Canvas::measure_text(FontStyle::UiSemi, font, &hint.key);
        let (aw, _) = Canvas::measure_text(FontStyle::Ui, font, &hint.action);
        let w = kw + 7.0 * s + aw;
        if x + w > limit {
            break;
        }
        text_at(canvas, x, cy, FontStyle::UiSemi, font, p.fg, TextAlign::Left, &hint.key);
        text_at(canvas, x + kw + 7.0 * s, cy, FontStyle::Ui, font, p.fg_muted, TextAlign::Left, &hint.action);
        x += w + 24.0 * s;
    }
}

// Adapted from larp-more-better v0.7.0, GPL-3.0-or-later (862f596).
// The middle slot is the only public, alpha-blended panel path. Use a
// two-row panel so the legacy renderer also has a readable fallback. F10
// takes precedence, including when it replaces an already visible toast.
const SCREENSHOT_TOAST_COLUMNS: u16 = 56;
const TOAST_W: f32 = 560.0;

fn is_screenshot_toast(panel: &Panel) -> bool {
    panel.columns == SCREENSHOT_TOAST_COLUMNS
        && matches!(&panel.rows[..], [header, body]
            if header.band == Band::Title && header.spans.len() == 2
            && header.spans[1].column == 48 && body.band == Band::Plain
            && body.spans.len() == 1)
}

struct ToastGuard(u64);

impl Drop for ToastGuard {
    fn drop(&mut self) {
        let slot = &super::SLOTS[Place::Middle as usize];
        let current = slot.panel.lock().unwrap_or_else(|e| e.into_inner());
        if current
            .as_ref()
            .is_some_and(|(number, _)| *number == self.0)
        {
            super::hide();
        }
        drop(current);
        let mut cached = TOAST_CARD.lock().unwrap_or_else(|e| e.into_inner());
        if cached.as_ref().is_some_and(|card| card.number == self.0) {
            *cached = None;
        }
    }
}

struct ToastCard {
    number: u64,
    panel: Panel,
    compact: Canvas,
    first_upload: Option<Canvas>,
}

static TOAST_CARD: Mutex<Option<ToastCard>> = Mutex::new(None);

impl Panel {
    fn screenshot(heading: &str, path: &str, badge: &str, hdr: bool) -> Self {
        Self {
            columns: SCREENSHOT_TOAST_COLUMNS,
            rows: vec![
                Row {
                    band: Band::Title,
                    spans: vec![
                        Span {
                            column: 0,
                            text: heading.into(),
                            tone: Tone::Heading,
                        },
                        Span {
                            column: 48,
                            text: badge.into(),
                            tone: if hdr { Tone::Later } else { Tone::Value },
                        },
                    ],
                },
                Row {
                    band: Band::Plain,
                    spans: vec![Span {
                        column: 0,
                        text: path.into(),
                        tone: Tone::Text,
                    }],
                },
            ],
        }
    }

    /// Shows a brief top-centered glass notification with the saved PNG path.
    /// Does not disturb an open F10 menu or another active toast.
    pub fn try_show_screenshot(
        heading: &str,
        path: &str,
        badge: &str,
        hdr: bool,
    ) -> Option<impl Drop + use<>> {
        let panel = Self::screenshot(heading, path, badge, hdr);
        Self::try_show_toast(panel)
    }

    fn try_show_toast(panel: Panel) -> Option<impl Drop + use<>> {
        if super::menu_shown() {
            return None;
        }
        let slot = &super::SLOTS[Place::Middle as usize];
        let previous = slot
            .panel
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|(number, _)| *number);
        // Rasterize text, gradients and shadows before publishing to Present.
        let height = crate::dlss::output_size()
            .map(|(_, h)| h)
            .or_else(|| crate::host::shown_dpi().map(|(_, h)| h))
            .filter(|h| (360..=16384).contains(h))
            .unwrap_or(1080);
        let scale = toast_scale(height);
        let compact = draw_screenshot(&panel, scale, glass_theme());
        let first_upload = (!super::legacy_menu_forced())
            .then(|| top_centered(compact.clone(), height, TOAST_W));
        let mut current = slot.panel.lock().unwrap_or_else(|e| e.into_inner());
        if super::menu_shown() || current.as_ref().map(|(n, _)| *n) != previous {
            return None;
        }
        let number = super::NUMBER.fetch_add(1, Ordering::Relaxed) + 1;
        *TOAST_CARD.lock().unwrap_or_else(|e| e.into_inner()) = Some(ToastCard {
            number,
            panel: panel.clone(),
            compact,
            first_upload,
        });
        *current = Some((number, panel));
        super::mark_shown(Place::Middle);
        Some(ToastGuard(number))
    }
}

fn draw_screenshot(panel: &Panel, s: f32, theme: &GlassTheme) -> Canvas {
    let header = &panel.rows[0].spans;
    let badge = &header[1];
    let accent = if badge.tone == Tone::Later {
        theme.accent_warm
    } else {
        theme.accent_primary
    };
    let mut canvas = Canvas::new((TOAST_W * s).round() as u32, (108.0 * s).ceil() as u32);
    let r = |x, y, w, h| Rect::new(x * s, y * s, w * s, h * s);
    let card = r(12.0, 10.0, 536.0, 84.0);
    let radius = 22.0 * s;
    canvas.drop_shadow_rounded_rect(
        card,
        radius,
        11.0 * s,
        3.0 * s,
        theme.shadow_rgb,
        theme.shadow_alpha,
    );
    canvas.fill_rounded_rect_grad_v(card, radius, theme.shell_top, theme.shell_bottom);
    canvas.fill_radial_glow(
        50.0 * s,
        28.0 * s,
        180.0 * s,
        102.0 * s,
        rgba(accent, 45),
        card,
        radius,
    );
    canvas.fill_rounded_rect_stops_h(r(35.0, 10.0, 490.0, 2.0), s, &theme.horizon_stops);

    // Camera silhouette inside a tinted medal.
    let ink = rgba(blend(accent, theme.palette.fg, 0.32), 255);
    canvas.fill_circle(58.0 * s, 52.0 * s, 27.0 * s, rgba(accent, 34));
    canvas.stroke_circle(58.0 * s, 52.0 * s, 27.0 * s, s, rgba(accent, 120));
    canvas.fill_rounded_rect(r(43.0, 44.0, 30.0, 20.0), 4.0 * s, ink);
    canvas.fill_rounded_rect(r(50.0, 40.0, 12.0, 6.0), 2.0 * s, ink);
    canvas.fill_circle(58.0 * s, 54.0 * s, 6.0 * s, rgba(theme.palette.bg, 255));
    canvas.stroke_circle(58.0 * s, 54.0 * s, 6.0 * s, 1.5 * s, rgba(theme.palette.fg, 220));
    canvas.fill_circle(58.0 * s, 54.0 * s, 2.5 * s, ink);

    canvas.draw_text_ellipsis(
        101.0 * s,
        28.0 * s,
        345.0 * s,
        FontStyle::UiSemi,
        14.0 * s,
        ink,
        &header[0].text,
    );
    canvas.draw_text_ellipsis(
        100.0 * s,
        50.0 * s,
        345.0 * s,
        FontStyle::UiBold,
        15.0 * s,
        rgba(theme.palette.fg, 255),
        &panel.rows[1].spans[0].text,
    );
    let chip = r(459.0, 35.0, 72.0, 34.0);
    canvas.fill_rounded_rect(chip, 17.0 * s, rgba(accent, 34));
    let font = if badge.text.len() > 4 { 14.0 } else { 17.0 };
    let (_, h) = Canvas::measure_text(FontStyle::Numeric, font * s, &badge.text);
    canvas.draw_text(
        495.0 * s,
        chip.center_y() - h * 0.5,
        FontStyle::Numeric,
        font * s,
        rgba(theme.palette.fg, 255),
        TextAlign::Center,
        &badge.text,
    );
    canvas
}

fn toast_scale(height: u32) -> f32 {
    (height as f32 / 1080.0).clamp(0.75, 1.75)
}

// The compositor centers its upload. Extend only the narrow transparent
// strip below the card to anchor it at the top, clear of the reticle.
// Never add padding to the opaque copy fallback.
fn top_centered(mut card: Canvas, out_h: u32, card_w: f32) -> Canvas {
    let scale = card.width as f32 / card_w;
    card.height = out_h - 2 * (24.0 * scale).round() as u32;
    card.pixels
        .resize(card.width as usize * card.height as usize, [0; 4]);
    card
}

fn toast_canvas(
    panel: &Panel,
    out_w: u32,
    out_h: u32,
    blended: bool,
) -> Option<(Canvas, MenuLayout)> {
    if out_w < 640 || out_h < 360 {
        return None;
    }
    let scale = toast_scale(out_h).min(out_w as f32 / TOAST_W);
    // Move the prebuilt upload into the first present. Repaints on the F10
    // telemetry worker reuse the small card without rasterizing text.
    let ready = TOAST_CARD
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
        .filter(|c| c.panel == *panel && c.compact.width == (TOAST_W * scale).round() as u32)
        .map(|c| {
            if blended && let Some(upload) = c.first_upload.take() {
                return upload;
            }
            c.compact.clone()
        });
    let mut canvas = ready.unwrap_or_else(|| draw_screenshot(panel, scale, glass_theme()));
    if blended {
        canvas = top_centered(canvas, out_h, TOAST_W);
    }
    let layout = MenuLayout {
        scale,
        canvas_w: canvas.width,
        canvas_h: canvas.height,
        origin_x: ((out_w - canvas.width) / 2) as f32,
        origin_y: ((out_h - canvas.height) / 2) as f32,
        ..MenuLayout::default()
    };
    Some((canvas, layout))
}

/// Fast premultiplied RGBA render for hardware alpha-blended presentation:
/// skips both CPU un-premultiply division AND the unused opaque RGB fallback.
pub(crate) fn paint_settings_panel_premul(
    panel: &Panel,
    out_w: u32,
    out_h: u32,
) -> Option<(u32, u32, Vec<[u8; 4]>, MenuLayout)> {
    if is_screenshot_toast(panel) {
        let (canvas, layout) = toast_canvas(panel, out_w, out_h, true)?;
        return Some((canvas.width, canvas.height, canvas.pixels, layout));
    }
    let theme = glass_theme();
    let (canvas, layout) = render_live_menu(panel, out_w, out_h, theme, TelemetrySnapshot::capture_live())?;
    Some((canvas.width, canvas.height, canvas.pixels, layout))
}

/// Renders a live [`Panel`] using the Liquor Glassmorphism Bento renderer if
/// it is a settings menu, returning straight-alpha RGBA pixels, solid fallback
/// RGB pixels, and its computed [`MenuLayout`].
#[allow(dead_code)]
pub(crate) fn paint_settings_panel(
    panel: &Panel,
    out_w: u32,
    out_h: u32,
) -> Option<(u32, u32, Vec<[u8; 4]>, Vec<[u8; 3]>, MenuLayout)> {
    let theme = glass_theme();
    let (canvas, layout) = render_live_menu(panel, out_w, out_h, theme, TelemetrySnapshot::capture_live())?;
    let rgba = canvas.to_straight_rgba();
    let rgb = canvas.composite_over_rgb(theme.palette.bg);
    Some((canvas.width, canvas.height, rgba, rgb, layout))
}

/// Solid-RGB fallback render when the D3D12 alpha-blend pipeline is unavailable.
pub(crate) fn paint_settings_panel_solid(
    panel: &Panel,
    out_w: u32,
    out_h: u32,
) -> Option<(u32, u32, Vec<[u8; 3]>, MenuLayout)> {
    if is_screenshot_toast(panel) {
        let (canvas, layout) = toast_canvas(panel, out_w, out_h, false)?;
        let rgb = canvas.composite_over_rgb(glass_theme().palette.bg);
        return Some((canvas.width, canvas.height, rgb, layout));
    }
    let theme = glass_theme();
    let (canvas, layout) = render_live_menu(panel, out_w, out_h, theme, TelemetrySnapshot::capture_live())?;
    let rgb = canvas.composite_over_rgb(theme.palette.bg);
    Some((canvas.width, canvas.height, rgb, layout))
}

// ============================================================================
// Standalone Interactive State Machine (Keyboard, Controller & Mouse Support)
// ============================================================================

/// High-level navigation / edit actions from keyboard or controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum MenuAction {
    Up,
    Down,
    Left,
    Right,
    PrevTab,
    NextTab,
    Confirm,
    Back,
    ResetDefault,
}

/// Interactive setting control value inside [`LiquorMenuState`].
#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub(crate) enum SettingControl {
    Toggle { value: bool, default: bool },
    Segmented { choices: Vec<String>, index: usize, default: usize },
    Slider {
        value: f32,
        min: f32,
        max: f32,
        step: f32,
        default: f32,
        unit: String,
    },
}

/// Interactive setting item inside a [`MenuPage`].
#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub(crate) struct MenuItem {
    pub(crate) label: String,
    pub(crate) about: String,
    pub(crate) effect: String,
    pub(crate) when_text: String,
    pub(crate) when_tone: Tone,
    pub(crate) control: SettingControl,
}

/// One tab page inside [`LiquorMenuState`].
#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub(crate) struct MenuPage {
    pub(crate) name: String,
    pub(crate) subtitle: String,
    pub(crate) items: Vec<MenuItem>,
}

/// Full interactive Liquor F10 menu state machine with zero work when closed.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub(crate) struct LiquorMenuState {
    open: bool,
    pub(crate) pages: Vec<MenuPage>,
    pub(crate) active_tab: usize,
    pub(crate) cursors: Vec<usize>,
    pub(crate) scroll_tops: Vec<usize>,
    pub(crate) editing: bool,
    pub(crate) hovered: Option<HitTarget>,
    pub(crate) dragging_slider: Option<usize>,
    pub(crate) telemetry: TelemetrySnapshot,
    pub(crate) limiter_text: String,
    pub(crate) limiter_tone: Tone,
    pub(crate) status_note: String,
    pub(crate) status_tone: Tone,
    generation: u64,
}

#[allow(dead_code)]
impl LiquorMenuState {
    pub(crate) fn new(pages: Vec<MenuPage>) -> Self {
        let n = pages.len();
        Self {
            open: false,
            pages,
            active_tab: 0,
            cursors: vec![0; n],
            scroll_tops: vec![0; n],
            editing: false,
            hovered: None,
            dragging_slider: None,
            telemetry: TelemetrySnapshot::default(),
            limiter_text: "measuring...".to_owned(),
            limiter_tone: Tone::Dim,
            status_note: String::new(),
            status_tone: Tone::Dim,
            generation: 0,
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    pub(crate) fn open(&mut self) {
        if !self.open {
            self.open = true;
            self.generation += 1;
        }
    }

    pub(crate) fn close(&mut self) {
        if self.open {
            self.open = false;
            self.editing = false;
            self.hovered = None;
            self.dragging_slider = None;
            self.generation += 1;
        }
    }

    pub(crate) fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open();
        }
    }

    pub(crate) fn current_cursor(&self) -> usize {
        self.cursors.get(self.active_tab).copied().unwrap_or(0)
    }

    /// Paints the menu ONLY when open; returns `None` immediately with zero
    /// allocations when hidden.
    pub(crate) fn paint_if_open(
        &self,
        out_w: u32,
        out_h: u32,
        theme: &GlassTheme,
    ) -> Option<(Canvas, MenuLayout)> {
        if !self.open {
            return None;
        }
        let model = self.to_model();
        render_menu(&model, out_w, out_h, theme)
    }

    pub(crate) fn handle_action(&mut self, action: MenuAction) -> bool {
        if !self.open || self.pages.is_empty() {
            return false;
        }
        let page_count = self.pages.len();
        let tab = self.active_tab.min(page_count - 1);
        let item_count = self.pages[tab].items.len();

        if self.editing {
            if item_count == 0 {
                self.editing = false;
                return true;
            }
            let cur = self.cursors[tab].min(item_count - 1);
            match action {
                MenuAction::Left => self.adjust_item(tab, cur, -1),
                MenuAction::Right => self.adjust_item(tab, cur, 1),
                MenuAction::ResetDefault => self.reset_item(tab, cur),
                MenuAction::Confirm | MenuAction::Back => {
                    self.editing = false;
                }
                _ => return false,
            }
            self.generation += 1;
            return true;
        }

        match action {
            MenuAction::Up if item_count > 0 => {
                let c = &mut self.cursors[tab];
                *c = (*c + item_count - 1) % item_count;
                self.ensure_visible(tab);
            }
            MenuAction::Down if item_count > 0 => {
                let c = &mut self.cursors[tab];
                *c = (*c + 1) % item_count;
                self.ensure_visible(tab);
            }
            MenuAction::PrevTab | MenuAction::Left => {
                self.active_tab = (tab + page_count - 1) % page_count;
            }
            MenuAction::NextTab | MenuAction::Right => {
                self.active_tab = (tab + 1) % page_count;
            }
            MenuAction::Confirm if item_count > 0 => {
                let cur = self.cursors[tab].min(item_count - 1);
                if let SettingControl::Toggle { value, .. } = &mut self.pages[tab].items[cur].control {
                    *value = !*value;
                } else {
                    self.editing = true;
                }
            }
            MenuAction::ResetDefault if item_count > 0 => {
                let cur = self.cursors[tab].min(item_count - 1);
                self.reset_item(tab, cur);
            }
            MenuAction::Back => {
                self.close();
                return true;
            }
            _ => return false,
        }
        self.generation += 1;
        true
    }

    pub(crate) fn handle_pointer_move(
        &mut self,
        out_w: u32,
        out_h: u32,
        cursor: [f32; 2],
    ) -> Option<HitTarget> {
        if !self.open {
            return None;
        }
        let model = self.to_model();
        let layout = MenuLayout::compute(&model, out_w, out_h)?;
        if let Some(vis_idx) = self.dragging_slider {
            self.drag_slider_at(&layout, out_w, out_h, cursor, vis_idx);
            return Some(HitTarget::SliderTrack(vis_idx));
        }
        let hit = layout.hit_test(out_w, out_h, cursor);
        if self.hovered != hit {
            self.hovered = hit;
            self.generation += 1;
        }
        hit
    }

    pub(crate) fn handle_pointer_down(
        &mut self,
        out_w: u32,
        out_h: u32,
        cursor: [f32; 2],
    ) -> Option<HitTarget> {
        if !self.open {
            return None;
        }
        let model = self.to_model();
        let layout = MenuLayout::compute(&model, out_w, out_h)?;
        let hit = layout.hit_test(out_w, out_h, cursor)?;
        let tab = self.active_tab;
        let top = self.scroll_tops.get(tab).copied().unwrap_or(0);
        match hit {
            HitTarget::Tab(idx) => {
                if idx < self.pages.len() {
                    self.active_tab = idx;
                    self.editing = false;
                }
            }
            HitTarget::Toggle(vis_idx) => {
                let idx = top + vis_idx;
                if idx < self.pages[tab].items.len() {
                    self.cursors[tab] = idx;
                    self.editing = false;
                    if let SettingControl::Toggle { value, .. } = &mut self.pages[tab].items[idx].control {
                        *value = !*value;
                    }
                }
            }
            HitTarget::Row(vis_idx) => {
                let idx = top + vis_idx;
                if idx < self.pages[tab].items.len() {
                    let already = self.cursors[tab] == idx;
                    self.cursors[tab] = idx;
                    if already {
                        if let SettingControl::Toggle { value, .. } = &mut self.pages[tab].items[idx].control {
                            *value = !*value;
                        } else {
                            self.editing = !self.editing;
                        }
                    } else {
                        self.editing = false;
                    }
                }
            }
            HitTarget::SliderReset(vis_idx) => {
                let idx = top + vis_idx;
                if idx < self.pages[tab].items.len() {
                    self.cursors[tab] = idx;
                    self.reset_item(tab, idx);
                }
            }
            HitTarget::SliderTrack(vis_idx) => {
                let idx = top + vis_idx;
                if idx < self.pages[tab].items.len() {
                    self.cursors[tab] = idx;
                    self.dragging_slider = Some(vis_idx);
                    self.drag_slider_at(&layout, out_w, out_h, cursor, vis_idx);
                }
            }
        }
        self.hovered = Some(hit);
        self.generation += 1;
        Some(hit)
    }

    pub(crate) fn handle_pointer_up(&mut self) {
        if self.dragging_slider.take().is_some() {
            self.generation += 1;
        }
    }

    fn drag_slider_at(
        &mut self,
        layout: &MenuLayout,
        out_w: u32,
        out_h: u32,
        cursor: [f32; 2],
        vis_idx: usize,
    ) {
        let Some(sl) = layout.sliders.iter().find(|s| s.row_index == vis_idx) else {
            return;
        };
        let (lx, _) = layout.cursor_to_local(out_w, out_h, cursor);
        let frac = ((lx - sl.track_rect.x) / sl.track_rect.w.max(1.0)).clamp(0.0, 1.0);
        let tab = self.active_tab;
        let idx = self.scroll_tops.get(tab).copied().unwrap_or(0) + vis_idx;
        if let Some(item) = self.pages.get_mut(tab).and_then(|p| p.items.get_mut(idx))
            && let SettingControl::Slider {
                value,
                min,
                max,
                step,
                ..
            } = &mut item.control
        {
            let raw = *min + frac * (*max - *min);
            let snapped = if *step > 0.0 {
                (*min + ((raw - *min) / *step).round() * *step).clamp(*min, *max)
            } else {
                raw.clamp(*min, *max)
            };
            if (*value - snapped).abs() > 1e-4 {
                *value = snapped;
                self.generation += 1;
            }
        }
    }

    fn adjust_item(&mut self, tab: usize, cur: usize, delta: i32) {
        match &mut self.pages[tab].items[cur].control {
            SettingControl::Toggle { value, .. } => *value = !*value,
            SettingControl::Segmented { choices, index, .. } if !choices.is_empty() => {
                let n = choices.len() as i32;
                *index = ((*index as i32 + delta).rem_euclid(n)) as usize;
            }
            SettingControl::Slider {
                value,
                min,
                max,
                step,
                ..
            } => {
                *value = (*value + *step * delta as f32).clamp(*min, *max);
            }
            _ => {}
        }
    }

    fn reset_item(&mut self, tab: usize, cur: usize) {
        match &mut self.pages[tab].items[cur].control {
            SettingControl::Toggle { value, default } => *value = *default,
            SettingControl::Segmented { index, default, .. } => *index = *default,
            SettingControl::Slider { value, default, .. } => *value = *default,
        }
    }

    fn ensure_visible(&mut self, tab: usize) {
        let at = self.cursors[tab];
        let top = &mut self.scroll_tops[tab];
        if at < *top {
            *top = at;
        } else if at >= *top + VISIBLE_ROWS {
            *top = at + 1 - VISIBLE_ROWS;
        }
    }

    pub(crate) fn to_model(&self) -> MenuModel {
        let tabs: Vec<String> = self.pages.iter().map(|p| p.name.clone()).collect();
        let tab = self.active_tab.min(self.pages.len().saturating_sub(1));
        let page = self.pages.get(tab);
        let top = self.scroll_tops.get(tab).copied().unwrap_or(0);
        let cursor = self.cursors.get(tab).copied().unwrap_or(0);
        let hovered_tab = match self.hovered {
            Some(HitTarget::Tab(t)) => Some(t),
            _ => None,
        };
        let hovered_row = match self.hovered {
            Some(HitTarget::Row(r) | HitTarget::Toggle(r) | HitTarget::SliderTrack(r) | HitTarget::SliderReset(r)) => {
                Some(r)
            }
            _ => None,
        };

        let mut rows = Vec::new();
        let mut selected_about = String::new();
        let mut selected_effect = String::new();
        let mut effect_tone = Tone::Now;
        let mut total_items = 0usize;
        let mut page_subtitle = String::new();

        if let Some(page) = page {
            total_items = page.items.len();
            page_subtitle = page.subtitle.clone();
            if let Some(sel) = page.items.get(cursor) {
                selected_about = sel.about.clone();
                selected_effect = sel.effect.clone();
                effect_tone = sel.when_tone;
            }
            for (slot, item) in page.items.iter().skip(top).take(VISIBLE_ROWS).enumerate() {
                let selected = top + slot == cursor;
                let hovered = hovered_row == Some(slot);
                let control = match &item.control {
                    SettingControl::Toggle { value, default } => RowControl::Toggle {
                        on: *value,
                        is_default: *value == *default,
                    },
                    SettingControl::Segmented { choices, index, .. } => {
                        let text = choices
                            .get(*index)
                            .cloned()
                            .unwrap_or_else(|| "default".to_owned());
                        if selected && self.editing {
                            RowControl::SegmentedEdit { value: text }
                        } else {
                            RowControl::Choice { value: text }
                        }
                    }
                    SettingControl::Slider {
                        value,
                        min,
                        max,
                        default,
                        unit,
                        ..
                    } => {
                        let frac = if *max > *min {
                            ((*value - *min) / (*max - *min)).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let value_text = if unit.is_empty() {
                            format!("{value:.0}")
                        } else {
                            format!("{value:.0} {unit}")
                        };
                        RowControl::Slider {
                            value_text,
                            fraction: frac,
                            start_col: 34,
                            end_col: 57,
                            reset_col: 60,
                            reset_enabled: (*value - *default).abs() > 1e-3,
                            editing: selected && self.editing,
                        }
                    }
                };
                rows.push(MenuRowView {
                    label: item.label.clone(),
                    control,
                    when_text: item.when_text.clone(),
                    when_tone: item.when_tone,
                    selected,
                    hovered,
                });
            }
        }

        let hints = if self.editing {
            vec![
                HintItem { key: "Left/Right".into(), action: "Adjust".into() },
                HintItem { key: "Enter / A".into(), action: "Apply".into() },
                HintItem { key: "Esc / B".into(), action: "Cancel".into() },
            ]
        } else {
            vec![
                HintItem { key: "Arrows / D-Pad".into(), action: "Navigate".into() },
                HintItem { key: "L/R / LB·RB".into(), action: "Tab".into() },
                HintItem { key: "Enter / A".into(), action: "Toggle / Edit".into() },
                HintItem { key: "Esc / B".into(), action: "Close".into() },
                HintItem { key: "F10".into(), action: "Hide".into() },
            ]
        };

        MenuModel {
            tabs,
            active_tab: tab,
            hovered_tab,
            page_subtitle,
            cursor_one_based: if total_items == 0 { 0 } else { cursor + 1 },
            total_items,
            scroll_top: top,
            rows,
            selected_about,
            selected_effect,
            effect_tone,
            status_note: self.status_note.clone(),
            status_tone: self.status_tone,
            limiter_text: self.limiter_text.clone(),
            limiter_tone: self.limiter_tone,
            hints,
            telemetry: self.telemetry.clone(),
        }
    }
}

/// Pure-Rust PNG encoder (`zlib_rs` + CRC32) for test visual previews.
#[cfg(test)]
pub(crate) fn encode_png_rgb(width: u32, height: u32, rgb: &[[u8; 3]]) -> Vec<u8> {
    assert_eq!(rgb.len(), (width * height) as usize);
    let mut raw = Vec::with_capacity((height as usize) * (1 + width as usize * 3));
    for y in 0..height as usize {
        raw.push(0u8); // Filter type 0 (None)
        for &[r, g, b] in &rgb[y * width as usize..(y + 1) * width as usize] {
            raw.extend_from_slice(&[r, g, b]);
        }
    }
    let mut compressed = vec![0u8; raw.len() + raw.len() / 16 + 128];
    let config = zlib_rs::DeflateConfig::new(6);
    let (out_slice, rc) = zlib_rs::compress_slice(&mut compressed, &raw, config);
    assert_eq!(rc, zlib_rs::ReturnCode::Ok, "zlib compress failed: {rc:?}");
    let idat = out_slice.to_vec();

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in bytes {
            crc ^= u32::from(b);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }
    fn push_chunk(dst: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
        dst.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = dst.len();
        dst.extend_from_slice(&kind);
        dst.extend_from_slice(data);
        let crc = crc32(&dst[start..]);
        dst.extend_from_slice(&crc.to_be_bytes());
    }

    let mut png = Vec::with_capacity(idat.len() + 128);
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 2; // color type: Truecolor RGB
    push_chunk(&mut png, *b"IHDR", &ihdr);
    push_chunk(&mut png, *b"IDAT", &idat);
    push_chunk(&mut png, *b"IEND", &[]);
    png
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::theme::OverlayPalette;
    use crate::overlay::{Row, Span};

    fn sample_panel_picture_page() -> Panel {
        let span = |column: u16, text: &str, tone: Tone| Span {
            column,
            text: text.to_owned(),
            tone,
        };
        let row = |band: Band, spans: Vec<Span>| Row { band, spans };
        Panel {
            columns: 76,
            rows: vec![
                row(
                    Band::Title,
                    vec![
                        span(1, "Settings", Tone::Heading),
                        span(34, "[Picture]", Tone::Value),
                        span(44, " HDR & FX ", Tone::Dim),
                        span(55, " Untested ", Tone::Dim),
                        span(66, " Controls ", Tone::Dim),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(1, "Limiter:", Tone::Dim),
                        span(
                            10,
                            "GPU (96% busy) - enable Frame Gen or lower DLSS mode",
                            Tone::Value,
                        ),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(1, "Display, performance, upscaling, and world density.", Tone::Dim),
                        span(66, "3/19", Tone::Dim),
                    ],
                ),
                row(Band::Rule, vec![]),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Display mode", Tone::Text),
                        span(34, "borderless", Tone::Value),
                        span(60, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Frame-rate cap", Tone::Text),
                        span(34, "60 fps", Tone::Value),
                        span(60, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Selected,
                    vec![
                        span(2, "Upscaler mode", Tone::Heading),
                        span(34, "< quality >", Tone::Value),
                        span(60, "now, resets", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Upscaler", Tone::Text),
                        span(34, "DLSS", Tone::Value),
                        span(60, "now, resets", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Ray Reconstruction", Tone::Text),
                        span(34, "on", Tone::Value),
                        span(60, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Neural Rendering", Tone::Text),
                        span(34, "default (off)", Tone::Value),
                        span(60, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Frame generation", Tone::Text),
                        span(34, "2x", Tone::Value),
                        span(60, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "NVIDIA Reflex", Tone::Text),
                        span(34, "on + boost", Tone::Value),
                        span(60, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Reflex 2 Frame Warp", Tone::Text),
                        span(34, "off", Tone::Value),
                        span(60, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Slider {
                        selected: false,
                        start: 34,
                        end: 57,
                        mark: 41_000,
                    },
                    vec![
                        span(2, "First-person FOV", Tone::Text),
                        span(21, "96 deg", Tone::Value),
                        span(60, "[Reset]", Tone::Text),
                        span(70, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Texture detail", Tone::Text),
                        span(34, "high", Tone::Value),
                        span(60, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Sharpening", Tone::Text),
                        span(34, "0.25", Tone::Value),
                        span(60, "now", Tone::Now),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Reflection quality", Tone::Text),
                        span(34, "ultra", Tone::Fixed),
                        span(60, "environment", Tone::Fixed),
                    ],
                ),
                row(
                    Band::Plain,
                    vec![
                        span(2, "Crowd density", Tone::Text),
                        span(34, "100%", Tone::Value),
                        span(60, "next start", Tone::Later),
                    ],
                ),
                row(Band::Rule, vec![]),
                row(
                    Band::Plain,
                    vec![span(
                        1,
                        "Render scale fed into DLSS, FSR, or XeSS before upscaling to output size.",
                        Tone::Text,
                    )],
                ),
                row(
                    Band::Plain,
                    vec![span(
                        1,
                        "Quality delivers crisp 4K detail while freeing significant GPU headroom.",
                        Tone::Text,
                    )],
                ),
                row(
                    Band::Plain,
                    vec![span(
                        1,
                        "Takes effect at once via the layer's live frame reset on confirmation.",
                        Tone::Now,
                    )],
                ),
                row(Band::Plain, vec![span(1, "", Tone::Now)]),
                row(
                    Band::Plain,
                    vec![span(
                        1,
                        "Active: DLSS 4.0 Super Resolution (Preset K) + Ray Reconstruction.",
                        Tone::Later,
                    )],
                ),
                row(Band::Rule, vec![]),
                row(
                    Band::Plain,
                    vec![span(
                        1,
                        "Up/Down move   Left/Right page   A/Enter change   B/Esc close   F10 hide",
                        Tone::Dim,
                    )],
                ),
            ],
        }
    }

    fn sample_telemetry() -> TelemetrySnapshot {
        TelemetrySnapshot {
            fps: Some(39.2),
            frame_ms: Some(25.5),
            gpu_busy: Some(96.0),
            vram_used_gb: Some(12.8),
            vram_budget_gb: Some(16.0),
            output_label: Some("Native 4K".to_owned()),
            upscaler_badge: Some("DLSS · Preset K".to_owned()),
            fg_badge: Some("FG 2x".to_owned()),
            rt_badge: Some("RT ON".to_owned()),
            hdr_badge: Some("HDR10".to_owned()),
        }
    }

    fn sample_interactive_state() -> LiquorMenuState {
        let pages = vec![
            MenuPage {
                name: "Performance".to_owned(),
                subtitle: "Frame pacing, latency, and world density.".to_owned(),
                items: vec![
                    MenuItem {
                        label: "Frame-rate cap".to_owned(),
                        about: "Limits presented frames per second for consistent frame times.".to_owned(),
                        effect: "Takes effect immediately and saves to settings.ini.".to_owned(),
                        when_text: "now".to_owned(),
                        when_tone: Tone::Now,
                        control: SettingControl::Segmented {
                            choices: vec!["30 fps".into(), "40 fps".into(), "60 fps".into(), "uncapped".into()],
                            index: 2,
                            default: 2,
                        },
                    },
                    MenuItem {
                        label: "Ray Reconstruction".to_owned(),
                        about: "AI denoiser replacing hand-tuned ray-tracing filters.".to_owned(),
                        effect: "Takes effect immediately.".to_owned(),
                        when_text: "now".to_owned(),
                        when_tone: Tone::Now,
                        control: SettingControl::Toggle { value: true, default: false },
                    },
                    MenuItem {
                        label: "First-person FOV".to_owned(),
                        about: "Horizontal field of view in degrees at 16:9.".to_owned(),
                        effect: "Previews live and saves on confirm.".to_owned(),
                        when_text: "now".to_owned(),
                        when_tone: Tone::Now,
                        control: SettingControl::Slider {
                            value: 95.0,
                            min: 65.0,
                            max: 120.0,
                            step: 1.0,
                            default: 80.0,
                            unit: "deg".to_owned(),
                        },
                    },
                ],
            },
            MenuPage {
                name: "Upscaling & FG".to_owned(),
                subtitle: "DLSS, FSR, XeSS, and multi-frame generation.".to_owned(),
                items: vec![MenuItem {
                    label: "Frame generation".to_owned(),
                    about: "Multiplies presented frame rate via Streamline or FSR FG.".to_owned(),
                    effect: "Takes effect immediately.".to_owned(),
                    when_text: "now".to_owned(),
                    when_tone: Tone::Now,
                    control: SettingControl::Segmented {
                        choices: vec!["off".into(), "2x".into(), "3x".into(), "4x".into()],
                        index: 1,
                        default: 0,
                    },
                }],
            },
            MenuPage {
                name: "Display & HDR".to_owned(),
                subtitle: "HDR10 mastering, paper white, and screen effects.".to_owned(),
                items: vec![MenuItem {
                    label: "HDR10 Output".to_owned(),
                    about: "Enables BT.2020 PQ output on HDR displays.".to_owned(),
                    effect: "Takes effect at next start.".to_owned(),
                    when_text: "next start".to_owned(),
                    when_tone: Tone::Later,
                    control: SettingControl::Toggle { value: true, default: false },
                }],
            },
        ];
        let mut st = LiquorMenuState::new(pages);
        st.telemetry = sample_telemetry();
        st.limiter_text = "GPU (96% busy) - enable Frame Gen or lower DLSS mode".to_owned();
        st.limiter_tone = Tone::Value;
        st
    }

    #[test]
    fn the_advisors_chip_names_a_problem_only_when_there_is_one() {
        use crate::overlay::advisor::{Diagnosis, GpuFix, Usage, VramFix};
        let usage = Usage { used: 16 << 30, budget: 15 << 30 };
        for (d, tag) in [
            (Diagnosis::Measuring, "LIVE"),
            (Diagnosis::Fine { busy: 78.0 }, "OK"),
            (Diagnosis::GpuBound { busy: 97.0, fix: GpuFix::Resolution }, "GPU BOUND"),
            (Diagnosis::CpuBound { busy: 40.0, frame_generation: true }, "CPU BOUND"),
            (Diagnosis::FrameCap { cap: 30 }, "FPS CAP"),
            (Diagnosis::FrameCap { cap: 60 }, "FPS CAP"),
            (Diagnosis::VramFull { usage, fix: VramFix::RayReconstruction }, "VRAM FULL"),
            (Diagnosis::LowMemory { left: 1 << 30, shared: false }, "LOW MEMORY"),
            (Diagnosis::LowMemory { left: 1 << 30, shared: true }, "SHARED FULL"),
            (Diagnosis::CompilingShaders { left: 42 }, "SHADERS"),
        ] {
            assert_eq!(advisor_tag(&d.summary()), tag, "{d:?}");
        }
    }

    #[test]
    fn canvas_primitives_clip_blend_and_stay_bounds_safe() {
        let theme = GlassTheme::from_palette(OverlayPalette::SUNSET);
        let mut canvas = Canvas::new(240, 140);

        // SDF rounded rect interior/boundary/exterior sign check.
        let box_r = Rect::new(20.0, 20.0, 100.0, 60.0);
        assert!(crate::overlay::canvas::sdf_rounded_rect(70.0, 50.0, box_r, 12.0) < -10.0);
        assert!(crate::overlay::canvas::sdf_rounded_rect(5.0, 5.0, box_r, 12.0) > 10.0);
        // Corner outside rounded radius must have positive distance even inside AABB.
        assert!(crate::overlay::canvas::sdf_rounded_rect(20.5, 20.5, box_r, 12.0) > 0.0);

        // Clip rect strictly prevents drawing outside the clip window.
        canvas.push_clip(Rect::new(40.0, 30.0, 60.0, 40.0));
        canvas.fill_rounded_rect(Rect::new(0.0, 0.0, 240.0, 140.0), 8.0, [255, 116, 190, 255]);
        canvas.pop_clip();
        assert_eq!(canvas.pixels[0], [0, 0, 0, 0], "pixel outside clip must remain transparent");
        assert_eq!(
            canvas.pixels[(45 * 240 + 60) as usize],
            [255, 116, 190, 255],
            "pixel inside clip must be painted"
        );

        // Gradients, glass borders, pill switch, slider, and out-of-bounds coords.
        canvas.fill_rounded_rect_grad_v(Rect::new(10.0, 10.0, 220.0, 120.0), 14.0, [10, 20, 48, 220], [5, 12, 28, 235]);
        canvas.draw_pill_switch(Rect::new(150.0, 24.0, 44.0, 22.0), true, true, &theme);
        canvas.draw_pill_switch(Rect::new(150.0, 54.0, 44.0, 22.0), false, false, &theme);
        canvas.draw_slider(Rect::new(30.0, 96.0, 140.0, 6.0), 0.65, true, &theme);

        // Degenerate / negative / NaN / huge bounds must never panic.
        canvas.fill_rounded_rect(Rect::new(-500.0, -500.0, 10.0, 10.0), 4.0, [255, 0, 0, 255]);
        canvas.fill_rounded_rect(Rect::new(f32::NAN, 0.0, 50.0, 50.0), 4.0, [255, 0, 0, 255]);
        canvas.fill_rounded_rect(Rect::new(0.0, 0.0, 0.0, 0.0), 4.0, [255, 0, 0, 255]);
        canvas.drop_shadow_rounded_rect(Rect::new(10.0, 10.0, 50.0, 50.0), 8.0, 0.0, 0.0, [0, 0, 0], 0.5);

        // Straight-alpha roundtrip and opaque RGB compositing preserve bounds.
        let straight = canvas.to_straight_rgba();
        assert_eq!(straight.len(), 240 * 140);
        let solid = canvas.composite_over_rgb([7, 20, 43]);
        assert_eq!(solid.len(), 240 * 140);
    }

    #[test]
    fn the_frame_generation_pill_never_claims_xess_while_it_does_not_generate() {
        // XeSS is in play: its own word, whatever the layer's generator says.
        assert_eq!(fg_badge(Some("XeSS FG 2x".into()), 0, "DLSS"), Some("XeSS FG 2x".into()));
        assert_eq!(fg_badge(Some("XeSS FG waiting".into()), 0, "FG"), Some("XeSS FG waiting".into()));
        assert_eq!(fg_badge(Some("XeSS FG failed".into()), 0, "FG"), Some("XeSS FG failed".into()));
        // Not in play (or FSR stands in for it): the layer's generator at its rate, none at 1x.
        assert_eq!(fg_badge(None, 1, "FSR"), Some("FSR FG 2x".into()));
        assert_eq!(fg_badge(None, 3, "DLSS"), Some("DLSS FG 4x".into()));
        assert_eq!(fg_badge(None, 0, "DLSS"), None);
        // In a test run XeSS never presents: its pill is none.
        assert_eq!(crate::xefg::badge(), None);
    }

    #[test]
    fn live_menu_tracks_telemetry_resize_and_restart_changes() {
        let mut panel = sample_panel_picture_page();
        let theme = GlassTheme::from_palette(OverlayPalette::SUNSET);
        let check = |panel: &Panel, w, h, telemetry: TelemetrySnapshot| {
            let model = MenuModel::from_panel(panel, telemetry.clone()).unwrap();
            let (expected, _) = render_menu(&model, w, h, &theme).unwrap();
            let (actual, layout) = render_live_menu(panel, w, h, &theme, telemetry).unwrap();
            assert!(actual.pixels == expected.pixels);
            assert!(!layout.row_rects.spilled());
        };
        check(&panel, 1280, 720, TelemetrySnapshot::default());
        check(&panel, 1280, 720, sample_telemetry());
        check(&panel, 1600, 900, sample_telemetry());
        let rule = panel.rows.iter().rposition(|r| r.band == Band::Rule).unwrap();
        panel.rows[rule - 1].spans[0].text = "Restart required: XeSS FG 2x".into();
        check(&panel, 1600, 900, sample_telemetry());
    }

    #[test]
    fn a_restart_required_status_is_a_banner() {
        assert_eq!(status_heading(""), ("Session", false));
        assert_eq!(status_heading("   "), ("Session", false));
        assert_eq!(status_heading("DLSS Preset K, 2x."), ("Status", false));
        assert_eq!(status_heading("XeSS FG 3.0.2 generates 2x"), ("Status", false));
        for note in [
            "Restart required: XeSS FG 2x starts with the game.",
            "  restart required: XeSS FG could not start this session (initialization (-3)).",
            "RESTART REQUIRED",
        ] {
            assert_eq!(status_heading(note), ("Restart required", true), "{note}");
        }
        // Multi-byte text shorter than the prefix never panics.
        assert_eq!(status_heading("Ré"), ("Status", false));
        assert_eq!(status_heading("Restart"), ("Status", false));

        // The F10 report: XeSS picked, the status line says why it is not running; the card renders it.
        let mut panel = sample_panel_picture_page();
        let note = "Restart required: XeSS FG could not start this session (initialization (-3)). FSR frame generation stands in until then.";
        let rule = panel.rows.iter().rposition(|r| r.band == Band::Rule).unwrap();
        panel.rows[rule - 1] = Row { band: Band::Plain, spans: vec![Span { column: 1, text: note.into(), tone: Tone::Later }] };
        let model = MenuModel::from_panel(&panel, sample_telemetry()).unwrap();
        assert_eq!(model.status_note, note);
        assert_eq!(status_heading(&model.status_note), ("Restart required", true));
        let theme = GlassTheme::from_palette(OverlayPalette::SUNSET);
        assert!(render_menu(&model, 1920, 1080, &theme).is_some());
    }

    #[test]
    fn panel_parser_extracts_tabs_controls_slider_inspector_and_hints() {
        let panel = sample_panel_picture_page();
        assert!(is_settings_menu(&panel));
        let model = MenuModel::from_panel(&panel, sample_telemetry()).expect("valid menu model");
        assert_eq!(model.tabs, vec!["Picture", "HDR & FX", "Untested", "Controls"]);
        assert_eq!(model.active_tab, 0);
        assert_eq!(model.cursor_one_based, 3);
        assert_eq!(model.total_items, 19);
        assert_eq!(model.rows.len(), 14);
        assert!(matches!(model.rows[2].control, RowControl::SegmentedEdit { ref value } if value == "quality"));
        assert!(matches!(model.rows[4].control, RowControl::Toggle { on: true, is_default: false }));
        assert!(matches!(model.rows[5].control, RowControl::Toggle { on: false, is_default: true }));
        assert!(matches!(model.rows[9].control, RowControl::Slider { reset_enabled: true, .. }));
        assert!(matches!(model.rows[12].control, RowControl::EnvLocked { ref value } if value == "ultra"));
        assert!(model.selected_about.contains("DLSS"));
        assert!(model.selected_effect.contains("frame reset"));
        assert!(model.status_note.contains("Preset K"));
        assert!(model.limiter_text.contains("GPU (96% busy)"));
        assert!(!model.hints.is_empty());

        // Minimal non-menu panels must NOT be hijacked by the Liquor menu parser.
        let minimal = Panel {
            columns: 76,
            rows: vec![
                Row { band: Band::Title, spans: vec![] },
                Row { band: Band::Rule, spans: vec![] },
            ],
        };
        assert!(!is_settings_menu(&minimal));
    }

    #[test]
    fn live_visual_choices_keep_the_glass_controls_and_preview_hints() {
        for value in [
            "+0.25 EV",
            "D",
            "E",
            "F",
            "1000 nits",
            "RenoDX",
            "Follow upscaler",
        ] {
            let edit = format!("< {value} >");
            assert_eq!(
                classify_row_control(&edit, Tone::Value, "now"),
                RowControl::SegmentedEdit {
                    value: value.to_owned()
                }
            );
            assert_eq!(
                classify_row_control(value, Tone::Value, "now"),
                RowControl::Choice {
                    value: value.to_owned()
                }
            );
        }
        let hints = parse_hints("Left/Right preview   A/Enter keep   B/Esc cancel");
        assert_eq!(
            hints.iter().map(|h| h.action.as_str()).collect::<Vec<_>>(),
            ["Preview", "Keep", "Cancel"]
        );
    }

    #[test]
    fn the_screenshot_card_is_top_centered_premultiplied_and_has_no_controls() {
        let toast = Panel::screenshot("PHOTO SAVED", "Sunset Over Vice.png", "HDR", true);
        assert!(is_settings_menu(&toast));
        assert!(MenuModel::from_panel(&toast, TelemetrySnapshot::default()).is_none());
        assert!(!is_screenshot_toast(&sample_panel_picture_page()));
        for (w, h) in [
            (640, 360),
            (647, 2160),
            (1920, 1080),
            (3440, 1440),
            (3840, 2160),
        ] {
            let (pw, ph, pixels, layout) = paint_settings_panel_premul(&toast, w, h).unwrap();
            assert_eq!(pixels.len(), (pw * ph) as usize);
            assert!(layout.sliders.is_empty() && layout.tab_rects.is_empty());
            assert_eq!(layout.origin_x as u32, (w - pw) / 2);
            assert!(layout.origin_y > 0.0 && layout.origin_y < h as f32 * 0.1);
            assert!(pixels.iter().all(|&[r, g, b, a]| r.max(g).max(b) <= a));
            assert!(pixels.iter().any(|pixel| pixel[3] > 220));
            assert!(
                pixels[(pw * ph / 2) as usize..]
                    .iter()
                    .all(|&p| p == [0; 4])
            );
            let (sw, sh, rgb, _) = paint_settings_panel_solid(&toast, w, h).unwrap();
            assert!(sw <= w && sh < h / 2);
            assert_eq!(rgb.len(), (sw * sh) as usize);
        }
        assert!(paint_settings_panel_premul(&toast, 320, 180).is_none());
    }

    #[test]
    fn a_toast_that_ends_cannot_hide_f10_or_claim_an_open_menu() {
        use crate::overlay;
        let show = || Panel::try_show_screenshot("PHOTO SAVED", "Daredevil Circuit.png", "PNG", false);
        let active = show().expect("vacant middle slot");
        assert!(overlay::menu_shown());
        let panel = Panel::screenshot("PHOTO SAVED", "Daredevil Circuit.png", "PNG", false);
        let first = paint_settings_panel_premul(&panel, 1920, 1080).unwrap();
        let repaint = paint_settings_panel_premul(&panel, 1920, 1080).unwrap();
        assert_eq!(first.2, repaint.2);
        overlay::show(sample_panel_picture_page());
        drop(active);
        assert!(overlay::menu_shown());
        assert!(show().is_none());
        overlay::hide();
        drop(show().expect("menu closed"));
        assert!(!overlay::menu_shown());
        assert!(TOAST_CARD.lock().unwrap().is_none());

        let shot = Panel::try_show_screenshot(
            "PHOTO SAVED",
            r"Pictures\Grand Theft Auto VI\2026-12-22_08-48-50-011.png",
            "PNG",
            false,
        )
        .expect("vacant middle slot for screenshot toast");
        assert!(overlay::menu_shown());
        drop(shot);
        assert!(!overlay::menu_shown());
        assert!(TOAST_CARD.lock().unwrap().is_none());
    }

    #[test]
    fn screenshot_toast_renders_cleanly() {
        let toast = Panel::screenshot(
            "PHOTO SAVED",
            r"Pictures\Grand Theft Auto VI\2026-12-22_08-48-50-011.png",
            "HDR",
            true,
        );
        assert!(is_screenshot_toast(&toast));
        assert!(is_settings_menu(&toast));
        assert!(MenuModel::from_panel(&toast, TelemetrySnapshot::default()).is_none());
        let (pw, ph, pixels, layout) = paint_settings_panel_premul(&toast, 1920, 1080).unwrap();
        assert_eq!(pixels.len(), (pw * ph) as usize);
        assert_eq!(layout.origin_x as u32, (1920 - pw) / 2);
        assert!(pixels.iter().all(|&[r, g, b, a]| r.max(g).max(b) <= a));
        assert!(pixels.iter().any(|pixel| pixel[3] > 220));
    }

    #[test]
    fn renders_cleanly_across_resolutions_and_all_theme_presets() {
        let panel = sample_panel_picture_page();
        let model = MenuModel::from_panel(&panel, sample_telemetry()).unwrap();

        for (w, h) in [(1280, 720), (1920, 1080), (2560, 1440), (3440, 1440), (3840, 2160)] {
            let theme = GlassTheme::from_palette(OverlayPalette::SUNSET);
            let (canvas, layout) = render_menu(&model, w, h, &theme)
                .unwrap_or_else(|| panic!("menu must fit {w}x{h}"));
            assert!(canvas.width <= w && canvas.height <= h, "{w}x{h}");
            assert!(layout.left_card.right() <= layout.right_inspector.x);
            assert!(layout.header.bottom() <= layout.left_card.y);
            assert!(layout.left_card.bottom() <= layout.footer.y + 0.01);
            assert!(layout.right_status.bottom() <= layout.footer.y + 0.01);
            assert_eq!(layout.tab_rects.len(), 4);
            assert_eq!(layout.row_rects.len(), 14);
            assert_eq!(layout.sliders.len(), 1);
            // Every tab pill is non-overlapping and inside the header.
            for pair in layout.tab_rects.windows(2) {
                assert!(pair[0].right() <= pair[1].x);
            }
            // Non-empty painted pixels with translucent drop-shadow corners.
            assert_eq!(canvas.pixels[0][3], 0, "outer corner stays transparent for smooth shadow");
            let center = canvas.pixels[((canvas.height / 2) * canvas.width + canvas.width / 2) as usize];
            assert!(center[3] > 180, "menu body must have rich readable opacity");
        }

        // Tiny resolutions refuse cleanly instead of panicking or overflowing.
        let sunset = GlassTheme::from_palette(OverlayPalette::SUNSET);
        assert!(render_menu(&model, 320, 200, &sunset).is_none());

        // Every LARP_OVERLAY_THEME preset renders cleanly.
        for preset in ["liquor", "sunset", "ember", "obsidian", "paper", "zinc", "chalk", "ink"] {
            let p = OverlayPalette::parse(preset);
            let theme = GlassTheme::from_palette(p);
            let (canvas, _) = render_menu(&model, 1280, 720, &theme)
                .unwrap_or_else(|| panic!("preset {preset} failed"));
            assert!(canvas.width > 0 && canvas.height > 0);
        }
    }

    #[test]
    fn menu_state_navigation_pointer_hit_testing_and_zero_work_when_closed() {
        let theme = GlassTheme::from_palette(OverlayPalette::SUNSET);
        let mut state = sample_interactive_state();

        // Closed state performs zero work and ignores actions/pointer.
        assert!(!state.is_open());
        assert!(state.paint_if_open(1920, 1080, &theme).is_none());
        assert!(!state.handle_action(MenuAction::Down));
        assert!(state.handle_pointer_move(1920, 1080, [0.5, 0.5]).is_none());
        assert!(state.handle_pointer_down(1920, 1080, [0.5, 0.5]).is_none());
        assert_eq!(state.generation(), 0);

        // Open and navigate with keyboard / controller.
        state.open();
        assert!(state.is_open());
        assert_eq!(state.active_tab, 0);
        assert_eq!(state.current_cursor(), 0);

        // Edit segmented option ("Frame-rate cap").
        assert!(state.handle_action(MenuAction::Confirm));
        assert!(state.editing);
        assert!(state.handle_action(MenuAction::Right));
        assert!(state.handle_action(MenuAction::Confirm));
        assert!(!state.editing);
        assert!(matches!(
            state.pages[0].items[0].control,
            SettingControl::Segmented { index: 3, .. }
        ));

        // Move down to toggle ("Ray Reconstruction") and toggle it directly.
        assert!(state.handle_action(MenuAction::Down));
        assert_eq!(state.current_cursor(), 1);
        assert!(state.handle_action(MenuAction::Confirm));
        assert!(matches!(
            state.pages[0].items[1].control,
            SettingControl::Toggle { value: false, .. }
        ));

        // Move down to slider ("First-person FOV"), adjust, then reset to default.
        assert!(state.handle_action(MenuAction::Down));
        assert_eq!(state.current_cursor(), 2);
        assert!(state.handle_action(MenuAction::Confirm));
        assert!(state.handle_action(MenuAction::Right));
        assert!(matches!(
            state.pages[0].items[2].control,
            SettingControl::Slider { value, .. } if (value - 96.0).abs() < 0.01
        ));
        assert!(state.handle_action(MenuAction::ResetDefault));
        assert!(matches!(
            state.pages[0].items[2].control,
            SettingControl::Slider { value, .. } if (value - 80.0).abs() < 0.01
        ));
        assert!(state.handle_action(MenuAction::Confirm));

        // Compute layout and test exact pointer hover, tab click, toggle click, slider drag, and reset click.
        let model = state.to_model();
        let layout = MenuLayout::compute(&model, 1920, 1080).unwrap();
        let to_uv = |rx: f32, ry: f32| -> [f32; 2] {
            [(layout.origin_x + rx) / 1920.0, (layout.origin_y + ry) / 1080.0]
        };

        // Hover & click tab 1 ("Upscaling & FG").
        let t1 = layout.tab_rects[1];
        let uv_t1 = to_uv(t1.x + t1.w * 0.5, t1.center_y());
        assert_eq!(state.handle_pointer_move(1920, 1080, uv_t1), Some(HitTarget::Tab(1)));
        assert_eq!(state.handle_pointer_down(1920, 1080, uv_t1), Some(HitTarget::Tab(1)));
        assert_eq!(state.active_tab, 1);

        // Switch back to tab 0 via PrevTab.
        assert!(state.handle_action(MenuAction::PrevTab));
        assert_eq!(state.active_tab, 0);

        // Click toggle pill on row 1 ("Ray Reconstruction": false -> true).
        let tog = layout.toggle_rects[1].unwrap();
        let uv_tog = to_uv(tog.x + tog.w * 0.5, tog.center_y());
        assert_eq!(state.handle_pointer_down(1920, 1080, uv_tog), Some(HitTarget::Toggle(1)));
        assert!(matches!(
            state.pages[0].items[1].control,
            SettingControl::Toggle { value: true, .. }
        ));

        // Drag slider to far right (max = 120 deg), release, then click Reset pill (back to 80 deg).
        let sl = layout.sliders[0];
        let uv_max = to_uv(sl.track_rect.right(), sl.track_rect.center_y());
        assert_eq!(state.handle_pointer_down(1920, 1080, uv_max), Some(HitTarget::SliderTrack(2)));
        assert!(matches!(
            state.pages[0].items[2].control,
            SettingControl::Slider { value, .. } if (value - 120.0).abs() < 0.01
        ));
        state.handle_pointer_up();
        let uv_reset = to_uv(sl.reset_rect.x + sl.reset_rect.w * 0.5, sl.reset_rect.center_y());
        assert_eq!(state.handle_pointer_down(1920, 1080, uv_reset), Some(HitTarget::SliderReset(2)));
        assert!(matches!(
            state.pages[0].items[2].control,
            SettingControl::Slider { value, .. } if (value - 80.0).abs() < 0.01
        ));

        // Closing via Back stops all rendering again.
        assert!(state.handle_action(MenuAction::Back));
        assert!(!state.is_open());
        assert!(state.paint_if_open(1920, 1080, &theme).is_none());
    }

    #[test]
    fn painted_fov_slider_hit_testing_maps_exact_grid_columns() {
        let panel = sample_panel_picture_page();
        let model = MenuModel::from_panel(&panel, sample_telemetry()).unwrap();
        for (w, h) in [(1280u32, 720u32), (1920, 1080), (2560, 1440), (3840, 2160)] {
            let layout = MenuLayout::compute(&model, w, h).unwrap();
            let sl = layout.sliders[0];
            let to_uv = |lx: f32, ly: f32| -> [f32; 2] {
                [(layout.origin_x + lx) / w as f32, (layout.origin_y + ly) / h as f32]
            };
            // Left end -> start_col (34.0), right end -> end_col (57.0), reset pill -> 62.0 (in 60..67).
            let left_col = layout
                .slider_column(w, h, to_uv(sl.track_rect.x, sl.track_rect.center_y()), false)
                .unwrap();
            let right_col = layout
                .slider_column(w, h, to_uv(sl.track_rect.right(), sl.track_rect.center_y()), false)
                .unwrap();
            let reset_col = layout
                .slider_column(
                    w,
                    h,
                    to_uv(sl.reset_rect.x + sl.reset_rect.w * 0.5, sl.reset_rect.center_y()),
                    false,
                )
                .unwrap();
            assert!((left_col - 34.0).abs() < 0.05, "{w}x{h}: {left_col}");
            assert!((right_col - 57.0).abs() < 0.05, "{w}x{h}: {right_col}");
            assert!((60.0..67.0).contains(&reset_col), "{w}x{h}: {reset_col}");
            // Outside row returns None when not dragging, Some when dragging.
            assert!(layout.slider_column(w, h, [0.5, 0.02], false).is_none());
            assert!(layout.slider_column(w, h, [0.5, 0.02], true).is_some());
        }
    }

    #[test]
    fn liquor_logo_decodes_and_blits_cleanly() {
        // At every size the panels draw it, through each of its levels.
        for h in [14.0, 20.0, 40.0, 100.0] {
            let mut canvas = Canvas::new(400, 120);
            let rect = crate::overlay::liquor_perf::draw_logo(&mut canvas, 10.0, 60.0, h);
            assert_eq!(rect.w, crate::overlay::liquor_perf::logo_width(h));
            assert!(canvas.pixels.iter().all(|&[r, g, b, a]| r <= a && g <= a && b <= a), "premultiplied");
            let ink = canvas.pixels.iter().map(|p| f32::from(p[3]) / 255.0).sum::<f32>();
            assert!(ink > rect.w * rect.h * 0.15, "{h}: the logo is all but empty");
            assert_eq!(canvas.pixels[(60.0 - h * 0.5) as usize * 400 + 10][3], 0, "no box around the logo");
        }
    }

    /// Generates a crisp 1920x1080 PNG preview of the Liquor F10 In-Game Menu
    /// composited over a twilight Vice-City-inspired backdrop whenever
    /// `LIQUOR_MENU_PREVIEW_OUT` is set.
    #[test]
    fn render_1080p_preview_png_when_requested() {
        let Some(out_path) = std::env::var_os("LIQUOR_MENU_PREVIEW_OUT") else {
            return;
        };
        let (w, h) = (1920u32, 1080u32);
        let mut scene = Canvas::new(w, h);
        // Paint a moody Vice-City twilight city-horizon backdrop so translucent
        // glassmorphism, rounded corners, and drop shadow are clearly visible.
        scene.fill_rounded_rect_grad_v(
            Rect::new(0.0, 0.0, w as f32, h as f32),
            0.0,
            [12, 18, 44, 255],
            [28, 16, 48, 255],
        );
        // Warm sunset glow near the horizon band.
        scene.fill_radial_glow(
            w as f32 * 0.22,
            h as f32 * 0.62,
            780.0,
            340.0,
            [255, 110, 172, 118],
            Rect::new(0.0, 0.0, w as f32, h as f32),
            0.0,
        );
        scene.fill_radial_glow(
            w as f32 * 0.78,
            h as f32 * 0.56,
            720.0,
            320.0,
            [255, 168, 76, 92],
            Rect::new(0.0, 0.0, w as f32, h as f32),
            0.0,
        );
        scene.fill_radial_glow(
            w as f32 * 0.52,
            h as f32 * 0.16,
            840.0,
            300.0,
            [56, 132, 246, 84],
            Rect::new(0.0, 0.0, w as f32, h as f32),
            0.0,
        );
        // Distant neon skyline silhouettes + reflections along the bottom third.
        let horizon_y = 690.0f32;
        scene.fill_rounded_rect_grad_v(
            Rect::new(0.0, horizon_y, w as f32, h as f32 - horizon_y),
            0.0,
            [11, 18, 38, 255],
            [5, 9, 20, 255],
        );
        let buildings = [
            (40.0, 180.0, 90.0),
            (145.0, 250.0, 110.0),
            (270.0, 160.0, 82.0),
            (1540.0, 240.0, 108.0),
            (1660.0, 310.0, 120.0),
            (1795.0, 210.0, 96.0),
        ];
        for (bx, bh, bw) in buildings {
            scene.fill_rounded_rect(
                Rect::new(bx, horizon_y - bh, bw, bh),
                2.0,
                [9, 15, 34, 245],
            );
            // Subtle neon rooftop trim.
            scene.fill_hline(bx + 4.0, horizon_y - bh + 2.0, bw - 8.0, 2.0, [255, 116, 190, 140]);
        }

        let panel = sample_panel_picture_page();
        let model = MenuModel::from_panel(&panel, sample_telemetry()).unwrap();
        let theme = GlassTheme::from_palette(OverlayPalette::LIQUOR);
        let (menu_canvas, layout) = render_menu(&model, w, h, &theme).unwrap();
        menu_canvas.composite_onto(&mut scene, layout.origin_x as i32, layout.origin_y as i32);

        let rgb = scene.composite_over_rgb([0, 0, 0]);
        let png = encode_png_rgb(w, h, &rgb);
        let path = std::path::PathBuf::from(out_path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create preview dir");
        }
        std::fs::write(&path, png).expect("write preview PNG");
        assert!(path.is_file());
    }
}
