use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Painter, Pos2, Rect, Stroke, Vec2, Visuals};
use std::sync::Arc;

// Exact palette from style.css & v33.css
pub const INK: Color32 = Color32::from_rgb(0x1B, 0x23, 0x30);
pub const MUTED: Color32 = Color32::from_rgb(0x5B, 0x6B, 0x80);
pub const LINE: Color32 = Color32::from_rgb(0xC9, 0xD4, 0xE3);
pub const PANEL: Color32 = Color32::WHITE;
pub const BLUE: Color32 = Color32::from_rgb(0x2B, 0x5E, 0xA7);
pub const BLUE2: Color32 = Color32::from_rgb(0x3A, 0x74, 0xC4);
pub const BLUE3: Color32 = Color32::from_rgb(0x1F, 0x4E, 0x9C);
pub const LIGHT_BG: Color32 = Color32::from_rgb(0xE4, 0xEC, 0xF7);
pub const ROOM_BG: Color32 = Color32::from_rgb(0xE3, 0xEB, 0xF6);
pub const ACCENT: Color32 = Color32::from_rgb(0x25, 0x63, 0xEB);
pub const OK: Color32 = Color32::from_rgb(0x16, 0xA3, 0x4A);
pub const ONLINE_DOT: Color32 = Color32::from_rgb(0x22, 0xC5, 0x5E);
pub const DANGER: Color32 = Color32::from_rgb(0xDC, 0x26, 0x26);
pub const AMBER: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);
pub const PURPLE: Color32 = Color32::from_rgb(0x7C, 0x3A, 0xED);
pub const RIBBON_BG: Color32 = Color32::from_rgb(0xF5, 0xF8, 0xFC);

pub const SHIRTS: [Color32; 10] = [
    Color32::from_rgb(0x3B, 0x82, 0xF6),
    Color32::from_rgb(0xEF, 0x44, 0x44),
    Color32::from_rgb(0x10, 0xB9, 0x81),
    Color32::from_rgb(0xF5, 0x9E, 0x0B),
    Color32::from_rgb(0x8B, 0x5C, 0xF6),
    Color32::from_rgb(0xEC, 0x48, 0x99),
    Color32::from_rgb(0x14, 0xB8, 0xA6),
    Color32::from_rgb(0x63, 0x66, 0xF1),
    Color32::from_rgb(0xF9, 0x73, 0x16),
    Color32::from_rgb(0x0E, 0xA5, 0xE9),
];

pub const HAIRS: [Color32; 5] = [
    Color32::from_rgb(0x1F, 0x29, 0x37),
    Color32::from_rgb(0x3F, 0x2A, 0x1D),
    Color32::from_rgb(0x11, 0x18, 0x27),
    Color32::from_rgb(0x5B, 0x3A, 0x29),
    Color32::from_rgb(0x2D, 0x1B, 0x10),
];

pub const QUIZ_OPT_COLORS: [Color32; 4] = [
    Color32::from_rgb(0xE5, 0x39, 0x35),
    Color32::from_rgb(0x1E, 0x88, 0xE5),
    Color32::from_rgb(0xFB, 0x8C, 0x00),
    Color32::from_rgb(0x43, 0xA0, 0x47),
];

pub fn app_color(exe: &str) -> Color32 {
    match exe.to_lowercase().as_str() {
        "powerpnt.exe" => Color32::from_rgb(0xC4, 0x3E, 0x1C),
        "winword.exe" => Color32::from_rgb(0x2B, 0x57, 0x9A),
        "excel.exe" => Color32::from_rgb(0x21, 0x73, 0x46),
        "chrome.exe" => Color32::from_rgb(0x1A, 0x73, 0xE8),
        "msedge.exe" => Color32::from_rgb(0x0C, 0x7B, 0xD0),
        "browser.exe" => Color32::from_rgb(0x3A, 0xA7, 0x57),
        "firefox.exe" => Color32::from_rgb(0xE6, 0x60, 0x00),
        "explorer.exe" => Color32::from_rgb(0xD4, 0xA0, 0x17),
        "zalo.exe" => Color32::from_rgb(0x00, 0x68, 0xFF),
        "notepad.exe" => Color32::from_rgb(0x4B, 0x55, 0x63),
        "mspaint.exe" => Color32::from_rgb(0x93, 0x33, 0xEA),
        _ => Color32::from_rgb(0x33, 0x41, 0x55),
    }
}

pub fn app_badge_letter(exe: &str) -> &'static str {
    match exe.to_lowercase().as_str() {
        "winword.exe" => "W",
        "excel.exe" => "X",
        "powerpnt.exe" => "P",
        "chrome.exe" => "C",
        "msedge.exe" => "E",
        "firefox.exe" => "F",
        "mspaint.exe" => "M",
        "notepad.exe" => "N",
        "explorer.exe" => "D",
        "zalo.exe" => "Z",
        _ => "A",
    }
}

pub fn setup_fonts_and_style(ctx: &egui::Context) {
    // Load Segoe UI (or Tahoma / Arial / DejaVu) for full Vietnamese diacritic support
    let mut fonts = FontDefinitions::default();
    let candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\tahoma.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/System/Library/Fonts/SFNS.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("vn_ui".to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "vn_ui".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push("vn_ui".to_owned());
            break;
        }
    }
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\seguisym.ttf") {
        fonts
            .font_data
            .insert("vn_sym".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("vn_sym".to_owned());
    }
    ctx.set_fonts(fonts);

    let mut visuals = Visuals::light();
    visuals.override_text_color = Some(INK);
    visuals.panel_fill = Color32::from_rgb(0xF3, 0xF6, 0xFA);
    visuals.window_fill = PANEL;
    visuals.window_stroke = Stroke::new(1.0_f32, LINE);
    visuals.window_corner_radius = CornerRadius::same(6);
    visuals.widgets.noninteractive.bg_fill = PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    visuals.widgets.inactive.bg_fill = PANEL;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, LINE);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(4);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(0xEE, 0xF4, 0xFC);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x9F, 0xB6, 0xD6));
    visuals.widgets.hovered.corner_radius = CornerRadius::same(4);
    visuals.widgets.active.bg_fill = Color32::from_rgb(0xCF, 0xE0, 0xF5);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, BLUE);
    visuals.selection.bg_fill = Color32::from_rgb(0xDB, 0xEA, 0xFE);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(6.0, 5.0);
    style.spacing.button_padding = Vec2::new(9.0, 4.0);
    ctx.set_style(style);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RibbonIcon {
    Map,
    Grid,
    Broadcast,
    Lock,
    Blank,
    InputLock,
    Launch,
    Clean,
    Refresh,
    Students,
    AiQuiz,
    QuizBank,
    Games,
    GroupWork,
    Poll,
    Exam,
    Files,
    Collect,
    WebApp,
    HelpReq,
    PowerOn,
    PowerOff,
    Restart,
    Tech,
    Settings,
    Update,
    Guide,
    About,
    Mute,
    UsbLock,
    Camera,
    Report,
}

/// Crisp vector-painted ribbon icons (never renders tofu squares!)
pub fn paint_ribbon_icon(painter: &Painter, rect: Rect, icon: RibbonIcon, active: bool) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.44;
    let tint = if active { AMBER } else { BLUE };
    match icon {
        RibbonIcon::Map => {
            let bg = Rect::from_center_size(c, Vec2::new(s * 2.0, s * 1.55));
            painter.rect_filled(bg, 3.0, Color32::from_rgb(0xDB, 0xEA, 0xFE));
            painter.rect_stroke(bg, 3.0, Stroke::new(1.5_f32, BLUE), egui::StrokeKind::Inside);
            // Tiny board & 4 desks
            painter.rect_filled(
                Rect::from_min_size(bg.min + Vec2::new(5.0, 3.0), Vec2::new(bg.width() - 10.0, 3.5)),
                1.0,
                Color32::from_rgb(0x14, 0x53, 0x2D),
            );
            for r in 0..2 {
                for col in 0..2 {
                    let p = bg.min + Vec2::new(4.5 + col as f32 * 10.0, 9.0 + r as f32 * 5.5);
                    painter.rect_filled(Rect::from_min_size(p, Vec2::new(7.5, 3.8)), 1.0, Color32::from_rgb(0xC8, 0x95, 0x5A));
                }
            }
        }
        RibbonIcon::Grid => {
            let g = s * 0.85;
            for r in 0..2 {
                for col in 0..2 {
                    let p = Pos2::new(c.x - g + col as f32 * (g + 1.5), c.y - g * 0.82 + r as f32 * (g * 0.92));
                    let rct = Rect::from_min_size(p, Vec2::new(g - 1.5, g * 0.72));
                    painter.rect_filled(rct, 1.5, if (r + col) % 2 == 0 { BLUE2 } else { Color32::from_rgb(0x0E, 0xA5, 0xE9) });
                    painter.rect_stroke(rct, 1.5, Stroke::new(1.0_f32, BLUE3), egui::StrokeKind::Inside);
                }
            }
        }
        RibbonIcon::Broadcast => {
            let scr = Rect::from_center_size(c - Vec2::new(0.0, 2.0), Vec2::new(s * 2.0, s * 1.35));
            painter.rect_filled(scr, 2.5, if active { DANGER } else { Color32::from_rgb(0x02, 0x84, 0xC7) });
            painter.rect_stroke(scr, 2.5, Stroke::new(1.5_f32, INK), egui::StrokeKind::Inside);
            // Play triangle inside
            let tri = vec![
                Pos2::new(scr.center().x - 3.0, scr.center().y - 4.0),
                Pos2::new(scr.center().x + 4.5, scr.center().y),
                Pos2::new(scr.center().x - 3.0, scr.center().y + 4.0),
            ];
            painter.add(egui::Shape::convex_polygon(tri, Color32::WHITE, Stroke::NONE));
            painter.line_segment([Pos2::new(c.x - 5.0, scr.max.y + 3.0), Pos2::new(c.x + 5.0, scr.max.y + 3.0)], Stroke::new(2.0_f32, INK));
        }
        RibbonIcon::Lock => {
            let body = Rect::from_center_size(c + Vec2::new(0.0, 3.0), Vec2::new(s * 1.45, s * 1.15));
            painter.circle_stroke(c - Vec2::new(0.0, 3.5), s * 0.48, Stroke::new(2.2_f32, if active { DANGER } else { Color32::from_rgb(0xD9, 0x77, 0x06) }));
            painter.rect_filled(body, 2.5, if active { DANGER } else { AMBER });
            painter.rect_stroke(body, 2.5, Stroke::new(1.2_f32, Color32::from_rgb(0x92, 0x40, 0x0E)), egui::StrokeKind::Inside);
            painter.circle_filled(body.center(), 2.0, Color32::WHITE);
        }
        RibbonIcon::Blank => {
            let scr = Rect::from_center_size(c, Vec2::new(s * 1.9, s * 1.4));
            painter.rect_filled(scr, 2.5, if active { AMBER } else { Color32::from_rgb(0x1E, 0x29, 0x3B) });
            painter.rect_stroke(scr, 2.5, Stroke::new(1.5_f32, Color32::from_rgb(0x47, 0x55, 0x69)), egui::StrokeKind::Inside);
            painter.line_segment([scr.min + Vec2::new(3.0, 3.0), scr.max - Vec2::new(3.0, 3.0)], Stroke::new(1.8_f32, Color32::from_rgb(0x94, 0xA3, 0xB8)));
        }
        RibbonIcon::InputLock => {
            let kb = Rect::from_center_size(c + Vec2::new(0.0, 2.0), Vec2::new(s * 2.0, s * 1.1));
            painter.rect_filled(kb, 2.5, if active { Color32::from_rgb(0xFE, 0xE2, 0xE2) } else { Color32::from_rgb(0xE2, 0xE8, 0xF0) });
            painter.rect_stroke(kb, 2.5, Stroke::new(1.5_f32, if active { DANGER } else { Color32::from_rgb(0x47, 0x55, 0x69) }), egui::StrokeKind::Inside);
            for col in 0..4 {
                let p = kb.min + Vec2::new(3.0 + col as f32 * 5.0, 3.0);
                painter.rect_filled(Rect::from_min_size(p, Vec2::new(3.2, 2.6)), 0.5, MUTED);
            }
            painter.rect_filled(Rect::from_min_size(kb.min + Vec2::new(5.0, 7.5), Vec2::new(kb.width() - 10.0, 2.5)), 0.5, MUTED);
        }
        RibbonIcon::Launch => {
            let body = vec![
                Pos2::new(c.x, c.y - s * 0.95),
                Pos2::new(c.x + s * 0.55, c.y + s * 0.25),
                Pos2::new(c.x, c.y + s * 0.6),
                Pos2::new(c.x - s * 0.55, c.y + s * 0.25),
            ];
            painter.add(egui::Shape::convex_polygon(body, ACCENT, Stroke::new(1.2_f32, BLUE3)));
            painter.circle_filled(c - Vec2::new(0.0, 1.5), 2.6, Color32::WHITE);
            painter.circle_filled(Pos2::new(c.x, c.y + s * 0.8), 2.5, AMBER);
        }
        RibbonIcon::Clean => {
            painter.line_segment([c - Vec2::new(5.0, 8.0), c + Vec2::new(3.0, 2.0)], Stroke::new(2.6_f32, Color32::from_rgb(0xB4, 0x53, 0x09)));
            let head = vec![
                c + Vec2::new(-1.0, 1.0),
                c + Vec2::new(8.0, 2.0),
                c + Vec2::new(6.0, 9.0),
                c + Vec2::new(-5.0, 8.0),
            ];
            painter.add(egui::Shape::convex_polygon(head, Color32::from_rgb(0x14, 0xB8, 0xA6), Stroke::new(1.2_f32, Color32::from_rgb(0x0F, 0x76, 0x6E))));
        }
        RibbonIcon::Refresh => {
            painter.circle_stroke(c, s * 0.72, Stroke::new(2.2_f32, OK));
            let arr = vec![
                Pos2::new(c.x + s * 0.72, c.y - 3.5),
                Pos2::new(c.x + s * 0.72 + 4.0, c.y + 2.0),
                Pos2::new(c.x + s * 0.72 - 3.5, c.y + 2.0),
            ];
            painter.add(egui::Shape::convex_polygon(arr, OK, Stroke::NONE));
        }
        RibbonIcon::Students => {
            let bk = Rect::from_center_size(c, Vec2::new(s * 1.55, s * 1.85));
            painter.rect_filled(bk, 2.5, Color32::from_rgb(0xF5, 0x9E, 0x0B));
            painter.rect_filled(Rect::from_min_size(bk.min, Vec2::new(4.0, bk.height())), 1.0, Color32::from_rgb(0xB4, 0x53, 0x09));
            painter.rect_stroke(bk, 2.5, Stroke::new(1.2_f32, Color32::from_rgb(0x92, 0x40, 0x0E)), egui::StrokeKind::Inside);
            for i in 0..3 {
                let y = bk.min.y + 5.0 + i as f32 * 4.5;
                painter.line_segment([Pos2::new(bk.min.x + 6.5, y), Pos2::new(bk.max.x - 3.5, y)], Stroke::new(1.4_f32, Color32::WHITE));
            }
        }
        RibbonIcon::AiQuiz => {
            // Purple sparkle star
            let pts = vec![
                Pos2::new(c.x, c.y - s),
                Pos2::new(c.x + s * 0.28, c.y - s * 0.28),
                Pos2::new(c.x + s, c.y),
                Pos2::new(c.x + s * 0.28, c.y + s * 0.28),
                Pos2::new(c.x, c.y + s),
                Pos2::new(c.x - s * 0.28, c.y + s * 0.28),
                Pos2::new(c.x - s, c.y),
                Pos2::new(c.x - s * 0.28, c.y - s * 0.28),
            ];
            painter.add(egui::Shape::convex_polygon(pts, PURPLE, Stroke::new(1.0_f32, Color32::from_rgb(0x4C, 0x1D, 0x95))));
            painter.circle_filled(c, 2.8, Color32::from_rgb(0xFD, 0xE0, 0x47));
        }
        RibbonIcon::QuizBank => {
            let cols = [Color32::from_rgb(0xEF, 0x44, 0x44), BLUE2, OK];
            for (i, col) in cols.iter().enumerate() {
                let rct = Rect::from_min_size(Pos2::new(c.x - 9.0 + i as f32 * 6.5, c.y - 8.5 + (i % 2) as f32 * 2.0), Vec2::new(5.5, 16.0));
                painter.rect_filled(rct, 1.5, *col);
            }
        }
        RibbonIcon::Games => {
            let pad = Rect::from_center_size(c, Vec2::new(s * 2.0, s * 1.25));
            painter.rect_filled(pad, 6.0, Color32::from_rgb(0x63, 0x66, 0xF1));
            painter.line_segment([Pos2::new(c.x - 6.0, c.y), Pos2::new(c.x - 2.0, c.y)], Stroke::new(2.0_f32, Color32::WHITE));
            painter.line_segment([Pos2::new(c.x - 4.0, c.y - 2.0), Pos2::new(c.x - 4.0, c.y + 2.0)], Stroke::new(2.0_f32, Color32::WHITE));
            painter.circle_filled(Pos2::new(c.x + 4.0, c.y - 1.5), 1.7, Color32::from_rgb(0xFD, 0xE0, 0x47));
            painter.circle_filled(Pos2::new(c.x + 6.5, c.y + 1.5), 1.7, Color32::from_rgb(0x4A, 0xDE, 0x80));
        }
        RibbonIcon::GroupWork => {
            painter.circle_filled(c + Vec2::new(-4.5, -3.5), 3.6, BLUE2);
            painter.circle_filled(c + Vec2::new(4.5, -3.5), 3.6, Color32::from_rgb(0x10, 0xB9, 0x81));
            painter.rect_filled(Rect::from_center_size(c + Vec2::new(-4.5, 4.5), Vec2::new(8.5, 6.5)), 3.0, BLUE2);
            painter.rect_filled(Rect::from_center_size(c + Vec2::new(4.5, 4.5), Vec2::new(8.5, 6.5)), 3.0, Color32::from_rgb(0x10, 0xB9, 0x81));
        }
        RibbonIcon::Poll => {
            let heights = [8.0, 15.0, 11.0];
            let colors = [Color32::from_rgb(0xEF, 0x44, 0x44), ACCENT, OK];
            for i in 0..3 {
                let x = c.x - 8.5 + i as f32 * 6.5;
                let rct = Rect::from_min_max(Pos2::new(x, c.y + 8.0 - heights[i]), Pos2::new(x + 4.8, c.y + 8.0));
                painter.rect_filled(rct, 1.5, colors[i]);
            }
        }
        RibbonIcon::Exam => {
            let doc = Rect::from_center_size(c, Vec2::new(s * 1.5, s * 1.85));
            painter.rect_filled(doc, 2.0, Color32::WHITE);
            painter.rect_stroke(doc, 2.0, Stroke::new(1.5_f32, BLUE), egui::StrokeKind::Inside);
            for i in 0..3 {
                let y = doc.min.y + 4.5 + i as f32 * 4.2;
                painter.line_segment([Pos2::new(doc.min.x + 3.5, y), Pos2::new(doc.max.x - 3.5, y)], Stroke::new(1.5_f32, MUTED));
            }
            painter.circle_filled(doc.max - Vec2::new(3.0, 3.0), 3.5, OK);
        }
        RibbonIcon::Files => {
            let tab = Rect::from_min_size(c - Vec2::new(9.5, 7.5), Vec2::new(8.0, 4.0));
            let body = Rect::from_center_size(c + Vec2::new(0.0, 1.5), Vec2::new(s * 1.95, s * 1.3));
            painter.rect_filled(tab, 1.5, Color32::from_rgb(0xD9, 0x77, 0x06));
            painter.rect_filled(body, 2.5, AMBER);
            painter.rect_stroke(body, 2.5, Stroke::new(1.2_f32, Color32::from_rgb(0xB4, 0x53, 0x09)), egui::StrokeKind::Inside);
        }
        RibbonIcon::Collect => {
            let tray = Rect::from_center_size(c + Vec2::new(0.0, 4.0), Vec2::new(s * 1.9, s * 0.9));
            painter.rect_filled(tray, 2.5, Color32::from_rgb(0x02, 0x84, 0xC7));
            painter.line_segment([c - Vec2::new(0.0, 8.0), c + Vec2::new(0.0, 2.0)], Stroke::new(2.5_f32, OK));
            let arr = vec![c + Vec2::new(-4.5, -1.5), c + Vec2::new(4.5, -1.5), c + Vec2::new(0.0, 4.0)];
            painter.add(egui::Shape::convex_polygon(arr, OK, Stroke::NONE));
        }
        RibbonIcon::WebApp => {
            painter.circle_filled(c, s * 0.85, Color32::from_rgb(0x0E, 0xA5, 0xE9));
            painter.circle_stroke(c, s * 0.85, Stroke::new(1.4_f32, BLUE3));
            painter.line_segment([c - Vec2::new(s * 0.8, 0.0), c + Vec2::new(s * 0.8, 0.0)], Stroke::new(1.2_f32, Color32::WHITE));
            painter.line_segment([c - Vec2::new(0.0, s * 0.8), c + Vec2::new(0.0, s * 0.8)], Stroke::new(1.2_f32, Color32::WHITE));
        }
        RibbonIcon::HelpReq => {
            painter.circle_stroke(c, s * 0.82, Stroke::new(3.2_f32, DANGER));
            painter.circle_filled(c, s * 0.42, Color32::WHITE);
            painter.circle_stroke(c, s * 0.42, Stroke::new(1.2_f32, DANGER));
        }
        RibbonIcon::PowerOn => {
            let bolt = vec![
                c + Vec2::new(1.0, -9.0),
                c + Vec2::new(-6.0, 1.0),
                c + Vec2::new(0.0, 1.0),
                c + Vec2::new(-2.0, 9.0),
                c + Vec2::new(6.0, -1.5),
                c + Vec2::new(0.5, -1.5),
            ];
            painter.add(egui::Shape::convex_polygon(bolt, AMBER, Stroke::new(1.0_f32, Color32::from_rgb(0xB4, 0x53, 0x09))));
        }
        RibbonIcon::PowerOff => {
            painter.circle_stroke(c + Vec2::new(0.0, 1.0), s * 0.72, Stroke::new(2.4_f32, DANGER));
            painter.line_segment([c - Vec2::new(0.0, 8.5), c + Vec2::new(0.0, 1.0)], Stroke::new(2.6_f32, DANGER));
        }
        RibbonIcon::Restart => {
            painter.circle_stroke(c, s * 0.72, Stroke::new(2.3_f32, ACCENT));
            let arr = vec![c + Vec2::new(-s * 0.72, 3.0), c + Vec2::new(-s * 0.72 - 3.5, -2.5), c + Vec2::new(-s * 0.72 + 3.5, -2.5)];
            painter.add(egui::Shape::convex_polygon(arr, ACCENT, Stroke::NONE));
        }
        RibbonIcon::Tech => {
            painter.line_segment([c - Vec2::new(6.5, 6.5), c + Vec2::new(6.5, 6.5)], Stroke::new(3.2_f32, Color32::from_rgb(0x47, 0x55, 0x69)));
            painter.circle_filled(c - Vec2::new(5.5, 5.5), 4.0, BLUE2);
            painter.circle_filled(c + Vec2::new(5.5, 5.5), 3.0, PURPLE);
        }
        RibbonIcon::Settings => {
            painter.circle_stroke(c, s * 0.68, Stroke::new(3.2_f32, Color32::from_rgb(0x47, 0x55, 0x69)));
            painter.circle_filled(c, 2.5, Color32::from_rgb(0x47, 0x55, 0x69));
        }
        RibbonIcon::Update => {
            painter.circle_filled(c, s * 0.82, OK);
            painter.line_segment([c + Vec2::new(0.0, 5.0), c - Vec2::new(0.0, 4.0)], Stroke::new(2.4_f32, Color32::WHITE));
            let arr = vec![c + Vec2::new(-4.5, -1.0), c + Vec2::new(4.5, -1.0), c + Vec2::new(0.0, -6.0)];
            painter.add(egui::Shape::convex_polygon(arr, Color32::WHITE, Stroke::NONE));
        }
        RibbonIcon::Guide => {
            let l = Rect::from_min_max(c - Vec2::new(9.5, 7.0), c + Vec2::new(-0.5, 7.5));
            let r = Rect::from_min_max(c + Vec2::new(0.5, -7.0), c + Vec2::new(9.5, 7.5));
            painter.rect_filled(l, 1.5, Color32::from_rgb(0xDB, 0xEA, 0xFE));
            painter.rect_filled(r, 1.5, Color32::from_rgb(0xEF, 0xF6, 0xFF));
            painter.rect_stroke(l, 1.5, Stroke::new(1.3_f32, BLUE), egui::StrokeKind::Inside);
            painter.rect_stroke(r, 1.5, Stroke::new(1.3_f32, BLUE), egui::StrokeKind::Inside);
        }
        RibbonIcon::About => {
            painter.circle_filled(c, s * 0.82, tint);
            painter.circle_filled(c - Vec2::new(0.0, 4.0), 1.6, Color32::WHITE);
            painter.line_segment([c - Vec2::new(0.0, 1.0), c + Vec2::new(0.0, 5.5)], Stroke::new(2.2_f32, Color32::WHITE));
        }
        RibbonIcon::Mute => {
            let col = if active { DANGER } else { BLUE2 };
            let box_r = Rect::from_center_size(c - Vec2::new(4.5, 0.0), Vec2::new(4.5, 6.0));
            painter.rect_filled(box_r, 1.0, col);
            let cone = vec![
                Pos2::new(box_r.max.x, c.y - 3.0),
                Pos2::new(c.x + 2.5, c.y - 7.0),
                Pos2::new(c.x + 2.5, c.y + 7.0),
                Pos2::new(box_r.max.x, c.y + 3.0),
            ];
            painter.add(egui::Shape::convex_polygon(cone, col, Stroke::NONE));
            if active {
                painter.line_segment([c + Vec2::new(4.5, -4.0), c + Vec2::new(9.5, 4.0)], Stroke::new(2.0_f32, DANGER));
                painter.line_segment([c + Vec2::new(9.5, -4.0), c + Vec2::new(4.5, 4.0)], Stroke::new(2.0_f32, DANGER));
            } else {
                painter.line_segment([c + Vec2::new(5.5, -4.5), c + Vec2::new(7.5, 0.0)], Stroke::new(1.8_f32, OK));
                painter.line_segment([c + Vec2::new(7.5, 0.0), c + Vec2::new(5.5, 4.5)], Stroke::new(1.8_f32, OK));
            }
        }
        RibbonIcon::UsbLock => {
            let col = if active { DANGER } else { Color32::from_rgb(0x47, 0x55, 0x69) };
            let body = Rect::from_center_size(c + Vec2::new(0.0, 2.5), Vec2::new(11.0, 12.0));
            let plug = Rect::from_center_size(c - Vec2::new(0.0, 5.5), Vec2::new(7.5, 4.5));
            painter.rect_filled(plug, 1.0, Color32::from_rgb(0x94, 0xA3, 0xB8));
            painter.rect_stroke(plug, 1.0, Stroke::new(1.2_f32, INK), egui::StrokeKind::Inside);
            painter.rect_filled(body, 2.5, col);
            if active {
                painter.line_segment([body.min + Vec2::new(2.5, 2.5), body.max - Vec2::new(2.5, 2.5)], Stroke::new(2.0_f32, Color32::WHITE));
            }
        }
        RibbonIcon::Camera => {
            let body = Rect::from_center_size(c + Vec2::new(0.0, 1.0), Vec2::new(s * 1.9, s * 1.35));
            painter.rect_filled(body, 3.5, Color32::from_rgb(0x1E, 0x29, 0x3B));
            painter.rect_stroke(body, 3.5, Stroke::new(1.2_f32, BLUE3), egui::StrokeKind::Inside);
            // Webcam stand base
            painter.line_segment(
                [Pos2::new(c.x - 5.5, body.max.y + 2.5), Pos2::new(c.x + 5.5, body.max.y + 2.5)],
                Stroke::new(2.0_f32, Color32::from_rgb(0x47, 0x55, 0x69)),
            );
            // Outer & inner lens
            let lens_c = body.center();
            painter.circle_filled(lens_c, s * 0.48, Color32::from_rgb(0x38, 0xBD, 0xF8));
            painter.circle_filled(lens_c, s * 0.26, Color32::from_rgb(0x0F, 0x17, 0x2A));
            painter.circle_filled(lens_c - Vec2::new(1.2, 1.2), 1.3, Color32::WHITE);
            // Live indicator dot
            painter.circle_filled(
                Pos2::new(body.max.x - 3.5, body.min.y + 3.5),
                2.0,
                if active { DANGER } else { OK },
            );
        }
        RibbonIcon::Report => {
            let sheet = Rect::from_center_size(c + Vec2::new(0.0, 1.0), Vec2::new(s * 1.65, s * 1.9));
            painter.rect_filled(sheet, 2.5, Color32::WHITE);
            painter.rect_stroke(sheet, 2.5, Stroke::new(1.3_f32, BLUE3), egui::StrokeKind::Inside);
            // Top clip header
            let clip = Rect::from_center_size(Pos2::new(c.x, sheet.min.y + 1.5), Vec2::new(s * 0.85, 3.8));
            painter.rect_filled(clip, 1.5, if active { AMBER } else { BLUE2 });
            // 3 rising bar chart columns
            let bars = [
                (0, 0.35, Color32::from_rgb(0x38, 0xBD, 0xF8)),
                (1, 0.58, OK),
                (2, 0.82, PURPLE),
            ];
            let base_y = sheet.max.y - 3.0;
            for (bi, ratio, col) in bars {
                let bh = (sheet.height() - 8.0) * ratio;
                let bx = sheet.min.x + 3.2 + (bi as f32) * 4.4;
                painter.rect_filled(
                    Rect::from_min_max(Pos2::new(bx, base_y - bh), Pos2::new(bx + 3.1, base_y)),
                    0.8,
                    col,
                );
            }
        }
    }
}
