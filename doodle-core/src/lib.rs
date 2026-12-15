//! `doodle-core` – gemeinsame Basis für alle Spiele der Sammlung:
//! Bildschirme, Farben, Bestwert-Speicherung und Metadaten für den Launcher.
//!
//! Spiele hängen nur an diesem Crate (plus `macroquad` für den
//! `#[macroquad::main]`-Attribute-Makro).

pub use doodle_meta::{doodle_meta, GameMeta, META_ARG};
pub use macroquad::prelude::*;

/// Neutrale Farben für den schwarzen Hintergrund und Akzente für Spielfiguren.
pub mod palette {
    use super::{Color, BLACK};

    /// --background
    pub const BG: Color = BLACK;
    /// --card
    pub const CARD: Color = Color::from_rgba(15, 15, 15, 255);
    /// --border
    pub const BORDER: Color = Color::from_rgba(65, 65, 65, 255);
    /// --foreground
    pub const FG: Color = Color::from_rgba(246, 246, 246, 255);
    /// --muted-foreground (gedämpfter Text)
    pub const MUTED: Color = Color::from_rgba(185, 185, 185, 255);
    /// Helle neutrale Spielfigur oder Schläger.
    pub const PRIMARY: Color = Color::from_rgba(224, 224, 224, 255);
    /// --primary-foreground
    pub const PRIMARY_FG: Color = Color::from_rgba(18, 18, 18, 255);
    /// --secondary (gedämpfte Fläche)
    pub const SECONDARY: Color = Color::from_rgba(30, 30, 30, 255);
    /// --destructive
    pub const DESTRUCTIVE: Color = Color::from_rgba(0xef, 0x44, 0x44, 255);
    /// --ring
    pub const RING: Color = Color::from_rgba(0xa1, 0xa1, 0xaa, 255);
    /// --radius in Pixeln (0.5rem).
    pub const RADIUS: f32 = 8.0;

    // Sprites (Tailwind-Palette, passt zur neutralen UI)
    pub const GREEN: Color = Color::from_rgba(0x22, 0xc5, 0x5e, 255);
    pub const BLUE: Color = Color::from_rgba(0x3b, 0x82, 0xf6, 255);
    pub const ORANGE: Color = Color::from_rgba(0xf9, 0x73, 0x16, 255);
    pub const YELLOW: Color = Color::from_rgba(0xfa, 0xcc, 0x15, 255);
    pub const RED: Color = Color::from_rgba(0xef, 0x44, 0x44, 255);
    /// Akzent für Spielfiguren (blau-500).
    pub const ACCENT: Color = Color::from_rgba(0x3b, 0x82, 0xf6, 255);
}

/// Farbe mit neuem Alphawert (0.0–1.0).
pub fn alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a)
}

/// Horizontal zentrierter Text.
pub fn text_centered(text: &str, center_x: f32, baseline_y: f32, font_size: f32, color: Color) {
    let dim = measure_text(text, None, font_size as u16, 1.0);
    draw_text(
        text,
        center_x - dim.width * 0.5,
        baseline_y,
        font_size,
        color,
    );
}

/// Zufallsgenerator mit der Systemzeit beseeden.
///
/// Macroquad startet sonst **jedes Mal mit demselben festen Seed 0** – ohne
/// diesen Aufruf verhielte sich jedes Spiel bei jedem Start exakt gleich.
/// Einmal zu Beginn von `main` aufrufen.
pub fn seed_rng() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    rand::srand(nanos ^ nanos.rotate_left(29));
}

/// Die Akzentfarbe für ein Spiel und seine Menüs.
#[derive(Clone, Copy)]
pub struct GameTheme(Color);

impl GameTheme {
    pub const BREAKOUT: Self = Self::new(255, 155, 132);
    pub const FLAPPY: Self = Self::new(255, 211, 108);
    pub const JUMPER: Self = Self::new(199, 165, 255);
    pub const PONG: Self = Self::new(119, 213, 233);
    pub const ORBIT: Self = Self::new(244, 145, 190);
    pub const BALLOON: Self = Self::new(144, 210, 253);
    pub const SALVAGE: Self = Self::new(167, 193, 255);
    pub const ECHO: Self = Self::new(137, 224, 213);
    pub const SNAKE: Self = Self::new(121, 220, 159);
    const RECORD: Self = Self::SNAKE;

    const fn new(r: u8, g: u8, b: u8) -> Self {
        Self(Color::from_rgba(r, g, b, 255))
    }
}

/// Zeichenhelfer für Spielfelder und Menüs.
pub mod ui {
    use super::*;

    pub(super) fn mix(a: Color, b: Color, t: f32) -> Color {
        Color::new(
            a.r + (b.r - a.r) * t,
            a.g + (b.g - a.g) * t,
            a.b + (b.b - a.b) * t,
            a.a + (b.a - a.a) * t,
        )
    }

    pub(super) fn rounded_rect(rect: Rect, radius: f32, fill: Color) {
        let radius = radius.min(rect.w.min(rect.h) * 0.5);
        let corners = [
            vec2(rect.x + rect.w - radius, rect.y + rect.h - radius),
            vec2(rect.x + radius, rect.y + rect.h - radius),
            vec2(rect.x + radius, rect.y + radius),
            vec2(rect.x + rect.w - radius, rect.y + radius),
        ];
        let vertex = |p: Vec2| Vertex::new(p.x, p.y, 0.0, 0.0, 0.0, fill);
        const ARC_STEPS: u16 = 8;
        const EDGE_COUNT: u16 = 4 * (ARC_STEPS + 1);
        let mut vertices = Vec::with_capacity(usize::from(EDGE_COUNT) + 1);
        vertices.push(vertex(rect.center()));
        for (corner, center) in corners.into_iter().enumerate() {
            for step in 0..=ARC_STEPS {
                let angle = (corner as f32 + f32::from(step) / f32::from(ARC_STEPS))
                    * std::f32::consts::FRAC_PI_2;
                vertices.push(vertex(center + vec2(angle.cos(), angle.sin()) * radius));
            }
        }
        let indices = (0..EDGE_COUNT)
            .flat_map(|edge| [0, edge + 1, (edge + 1) % EDGE_COUNT + 1])
            .collect();
        draw_mesh(&Mesh {
            vertices,
            indices,
            texture: None,
        });
    }

    pub fn card(x: f32, y: f32, w: f32, h: f32) {
        bordered_card(Rect::new(x, y, w, h), 10.0);
    }

    pub(super) fn bordered_card(rect: Rect, radius: f32) {
        rounded_rect(rect, radius, palette::BORDER);
        rounded_rect(
            Rect::new(rect.x + 1.0, rect.y + 1.0, rect.w - 2.0, rect.h - 2.0),
            radius - 1.0,
            palette::BG,
        );
    }

    pub fn badge(x: f32, y: f32, w: f32, h: f32, label: &str, font_size: f32) {
        rounded_rect(Rect::new(x, y, w, h), 7.0, palette::SECONDARY);
        text_centered(
            label,
            x + w * 0.5,
            y + h * 0.5 + font_size * 0.36,
            font_size,
            palette::FG,
        );
    }

    pub fn orb(x: f32, y: f32, r: f32, color: Color) {
        draw_circle(x, y, r, color);
        draw_circle_lines(x, y, r, 1.0, alpha(palette::FG, 0.35));
        draw_circle(x - r * 0.30, y - r * 0.35, r * 0.28, alpha(WHITE, 0.55));
    }
}

fn menu_panel(rect: Rect, theme: GameTheme) {
    ui::bordered_card(rect, 10.0);
    let mark = Rect::new(rect.center().x - 24.0, rect.y + 14.0, 48.0, 5.0);
    ui::rounded_rect(mark, 2.5, theme.0);
}

fn entrance_offset(elapsed: f32) -> f32 {
    let remaining = 1.0 - (elapsed / 0.28).clamp(0.0, 1.0);
    17.0 * remaining.powi(3)
}

fn menu_action(rect: Rect, label: &str, theme: GameTheme, hover: &mut f32) -> bool {
    let (mx, my) = mouse_position();
    let hovered = rect.contains(vec2(mx, my));
    let target = if hovered { 1.0 } else { 0.0 };
    *hover += (target - *hover) * (1.0 - (-14.0 * get_frame_time()).exp());
    let lift = 3.0 * *hover;
    let elevated = Rect::new(rect.x, rect.y - lift, rect.w, rect.h);
    let fill = ui::mix(theme.0, WHITE, 0.16 * *hover);
    ui::rounded_rect(elevated, 7.0, fill);
    text_centered(
        label,
        rect.center().x,
        elevated.y + 29.0,
        20.0,
        palette::PRIMARY_FG,
    );
    is_key_pressed(KeyCode::Space)
        || is_key_pressed(KeyCode::Enter)
        || (hovered && is_mouse_button_pressed(MouseButton::Left))
}

fn fit_font(text: &str, width: f32, preferred: u16) -> f32 {
    let measured = measure_text(text, None, preferred, 1.0).width;
    (preferred as f32 * (width / measured.max(1.0)).min(1.0)).floor()
}

/// `true` startet das Spiel, `false` schließt es.
pub async fn title_screen(title: &str, subtitle: &str, lines: &[&str], theme: GameTheme) -> bool {
    // Dieselbe skalierbare Schriftfamilie wie im Launcher, auch für den HUD.
    let mut font = load_ttf_font_from_bytes(epaint_default_fonts::UBUNTU_LIGHT)
        .expect("Eingebettete Ubuntu-Schrift konnte nicht geladen werden");
    font.set_filter(FilterMode::Linear);
    set_default_font(font);

    let w = screen_width();
    let h = screen_height();
    let pw = (w - 36.0).min(510.0);
    let ph = 218.0 + lines.len() as f32 * 25.0;
    let title_size = fit_font(title, pw - 36.0, 43);
    let subtitle_size = fit_font(subtitle, pw - 36.0, 20);
    let instructions: Vec<_> = lines
        .iter()
        .map(|&line| (line, fit_font(line, pw - 66.0, 18)))
        .collect();
    let hint = "Leertaste / Enter: Spielen    Esc: Beenden";

    // Glyphen vorbereiten, bevor der erste Frame Text zeichnet. Wenn der Atlas
    // erst beim Zeichnen wächst, verweisen frühere Zeichen auf seine alte Textur.
    measure_text(title, None, title_size as u16, 1.0);
    measure_text(subtitle, None, subtitle_size as u16, 1.0);
    for &(line, size) in &instructions {
        measure_text(line, None, size as u16, 1.0);
    }
    measure_text("Spielen", None, 20, 1.0);
    measure_text(hint, None, 16, 1.0);

    let opened = get_time();
    let mut hover = 0.0;
    loop {
        let elapsed = (get_time() - opened) as f32;
        clear_background(palette::BG);
        let x = (w - pw) * 0.5;
        let y = (h - ph) * 0.5 + entrance_offset(elapsed);
        menu_panel(Rect::new(x, y, pw, ph), theme);
        text_centered(title, w * 0.5, y + 57.0, title_size, palette::FG);
        text_centered(subtitle, w * 0.5, y + 88.0, subtitle_size, palette::MUTED);
        draw_line(
            x + 24.0,
            y + 108.0,
            x + pw - 24.0,
            y + 108.0,
            1.0,
            palette::BORDER,
        );
        for (index, &(line, size)) in instructions.iter().enumerate() {
            let baseline = y + 135.0 + index as f32 * 25.0;
            draw_circle(x + 29.0, baseline - 5.0, 3.0, theme.0);
            draw_text(line, x + 43.0, baseline, size, palette::FG);
        }

        let start = menu_action(
            Rect::new(x + 24.0, y + ph - 83.0, pw - 48.0, 44.0),
            "Spielen",
            theme,
            &mut hover,
        );
        text_centered(hint, w * 0.5, y + ph - 19.0, 16.0, palette::MUTED);
        if is_key_pressed(KeyCode::Escape) {
            return false;
        }
        if start {
            next_frame().await;
            return true;
        }
        next_frame().await;
    }
}

/// `best` ist der Bestwert vor dieser Runde.
/// `true` startet eine neue Runde, `false` schließt das Spiel.
pub async fn game_over_screen(score: u32, best: u32, theme: GameTheme) -> bool {
    let record = score > best;
    let theme = if record { GameTheme::RECORD } else { theme };
    let w = screen_width();
    let h = screen_height();
    let pw = (w - 36.0).min(412.0);
    let ph = 274.0;
    let title = if record {
        "Neuer Bestwert!"
    } else {
        "Runde beendet"
    };
    let score_text = score.to_string();
    let result = format!(
        "{} · Bestwert {}",
        if score == 1 { "Punkt" } else { "Punkte" },
        best.max(score)
    );
    let hint = "Leertaste / Enter: Nochmal    Esc: Beenden";
    for (text, size) in [
        (title, 32),
        (&score_text, 47),
        (&result, 18),
        ("Nochmal spielen", 20),
        (hint, 16),
    ] {
        measure_text(text, None, size, 1.0);
    }

    let opened = get_time();
    let mut hover = 0.0;
    loop {
        let elapsed = (get_time() - opened) as f32;
        clear_background(palette::BG);
        let x = (w - pw) * 0.5;
        let y = (h - ph) * 0.5 + entrance_offset(elapsed);
        menu_panel(Rect::new(x, y, pw, ph), theme);
        text_centered(title, w * 0.5, y + 55.0, 32.0, palette::FG);
        text_centered(&score_text, w * 0.5, y + 111.0, 47.0, theme.0);
        text_centered(&result, w * 0.5, y + 142.0, 18.0, palette::MUTED);
        let restart = menu_action(
            Rect::new(x + 24.0, y + ph - 91.0, pw - 48.0, 44.0),
            "Nochmal spielen",
            theme,
            &mut hover,
        );
        text_centered(hint, w * 0.5, y + ph - 24.0, 16.0, palette::MUTED);
        if is_key_pressed(KeyCode::Escape) {
            return false;
        }
        if restart {
            next_frame().await;
            return true;
        }
        next_frame().await;
    }
}

/// Bestwerte im Benutzerordner (`%LOCALAPPDATA%/doodle-box` bzw. XDG data home).
pub mod highscore {
    use std::path::PathBuf;

    fn file_for(id: &str) -> Option<PathBuf> {
        let base = if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("doodle-box"))?
        } else {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
                .map(|p| p.join("doodle-box"))?
        };
        std::fs::create_dir_all(&base).ok()?;
        Some(base.join(format!("{id}.txt")))
    }

    /// Bestwert lesen (0, wenn keiner existiert).
    pub fn load(id: &str) -> u32 {
        file_for(id)
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0)
    }

    /// Bestwert speichern (Best-Effort, Fehler werden ignoriert).
    pub fn save(id: &str, score: u32) {
        if let Some(p) = file_for(id) {
            let _ = std::fs::write(p, score.to_string());
        }
    }
}
