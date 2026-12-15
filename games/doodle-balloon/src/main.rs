#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use doodle_core::palette::{self, FG, MUTED};
use doodle_core::{
    alpha, doodle_meta, game_over_screen, highscore, seed_rng, text_centered, title_screen,
    GameTheme,
};
use macroquad::prelude::*;

doodle_meta!(
    "Doodle Balloon",
    "Steuere durch Wolken und Seilbarrieren und sammle Lichtkapseln",
    env!("CARGO_PKG_VERSION")
);

const ID: &str = "doodle-balloon";
const THEME: GameTheme = GameTheme::BALLOON;
const BLUE: Color = Color::from_rgba(144, 210, 253, 255);
const TEAL: Color = Color::from_rgba(121, 239, 211, 255);
const GOLD: Color = Color::from_rgba(255, 215, 124, 255);
const VIOLET: Color = Color::from_rgba(193, 159, 255, 255);
const BODY_RADIUS: f32 = 15.0;
const MAX_ASCENT: f32 = 286.0;
const STEER_SPEED: f32 = 320.0;
const START_ASCENT: f32 = 176.0;
const DRIFT_RANGE: f32 = 20.0;
const INTRO_ROWS: u32 = 2;
const SECTION_LEN: u32 = 4;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Barrier {
    Clouds,
    Ropes,
    Drift,
}

impl Barrier {
    fn color(self) -> Color {
        match self {
            Self::Clouds => BLUE,
            Self::Ropes => GOLD,
            Self::Drift => VIOLET,
        }
    }

    fn height(self) -> f32 {
        match self {
            Self::Clouds => 32.0,
            Self::Ropes => 12.0,
            Self::Drift => 24.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Section {
    Start,
    CloudBend,
    Switchback,
    Crosswind,
}

impl Section {
    fn label(self) -> &'static str {
        match self {
            Self::Start => "Aufstieg",
            Self::CloudBend => "Wolkenbogen",
            Self::Switchback => "Seilslalom",
            Self::Crosswind => "Wandernde Lücken",
        }
    }
}

struct Row {
    y: f32,
    base_x: f32,
    gap: f32,
    phase: f32,
    kind: Barrier,
    section: Section,
    passed: bool,
    pickup: Option<Pickup>,
}

#[derive(Clone, Copy, PartialEq)]
enum Pickup {
    Light,
    Shield,
}

struct Course {
    index: u32,
    section: Section,
    side: f32,
}

impl Course {
    fn new() -> Self {
        Self {
            index: 0,
            section: Section::Start,
            side: 1.0,
        }
    }

    fn next(&mut self, previous: Option<&Row>, first_y: f32, width: f32) -> Row {
        let offset = self.index.saturating_sub(INTRO_ROWS) % SECTION_LEN;
        if self.index >= INTRO_ROWS && offset == 0 {
            let options = [Section::CloudBend, Section::Switchback, Section::Crosswind];
            self.section = match options.iter().position(|&section| section == self.section) {
                Some(index) => options[(index + rand::gen_range(1, options.len())) % options.len()],
                None => options[rand::gen_range(0, options.len())],
            };
            self.side = if rand::gen_range(0, 2) == 0 {
                -1.0
            } else {
                1.0
            };
        }

        let (kind, spacing, shift, gap) = match self.section {
            Section::Start => (Barrier::Clouds, 190.0, rand::gen_range(-42.0, 42.0), 158.0),
            Section::CloudBend => (
                Barrier::Clouds,
                rand::gen_range(190.0, 222.0),
                self.side * rand::gen_range(65.0, 98.0),
                rand::gen_range(132.0, 157.0),
            ),
            Section::Switchback => {
                self.side = -self.side;
                (
                    Barrier::Ropes,
                    if offset % 2 == 0 { 207.0 } else { 123.0 },
                    self.side * rand::gen_range(62.0, 96.0),
                    rand::gen_range(118.0, 144.0),
                )
            }
            Section::Crosswind => (
                Barrier::Drift,
                rand::gen_range(167.0, 204.0),
                rand::gen_range(-72.0, 72.0),
                rand::gen_range(126.0, 151.0),
            ),
        };
        let margin = gap * 0.5 + 44.0;
        let (y, base_x) = if let Some(last) = previous {
            // Zwischen zwei Hindernissen muss selbst beim Höchsttempo genug
            // Zeit zum Bahnwechsel bleiben, auch wenn beide Lücken wandern.
            let occupied = (last.kind.height() + kind.height()) * 0.5 + 2.0 * BODY_RADIUS;
            let drift = DRIFT_RANGE
                * (u8::from(last.kind == Barrier::Drift) + u8::from(kind == Barrier::Drift)) as f32;
            let limit = ((spacing - occupied) * STEER_SPEED / MAX_ASCENT - drift - 25.0).max(0.0);
            let mut direction = shift;
            if self.section == Section::CloudBend
                && !(margin..=width - margin).contains(&(last.base_x + shift))
            {
                self.side = -self.side;
                direction = -shift;
            }
            let x = (last.base_x + direction.clamp(-limit, limit)).clamp(margin, width - margin);
            (last.y - spacing, x)
        } else {
            (first_y, width * 0.5)
        };
        let pickup =
            if self.index >= INTRO_ROWS && offset == 0 && self.section == Section::Crosswind {
                Pickup::Shield
            } else {
                Pickup::Light
            };
        self.index += 1;
        Row {
            y,
            base_x,
            gap,
            kind,
            phase: rand::gen_range(0.0, std::f32::consts::TAU),
            section: self.section,
            passed: false,
            pickup: Some(pickup),
        }
    }
}

impl Row {
    fn center(&self, time: f32) -> f32 {
        if self.kind == Barrier::Drift {
            self.base_x + DRIFT_RANGE * (time * 1.85 + self.phase).sin()
        } else {
            self.base_x
        }
    }

    fn bounds(&self, width: f32, time: f32) -> [Rect; 2] {
        let center = self.center(time);
        let left = center - self.gap * 0.5;
        let right = center + self.gap * 0.5;
        let height = self.kind.height();
        [
            Rect::new(0.0, self.y - height * 0.5, left, height),
            Rect::new(right, self.y - height * 0.5, width - right, height),
        ]
    }
}

fn conf() -> Conf {
    Conf {
        window_title: "Doodle Balloon".into(),
        window_width: 500,
        window_height: 670,
        window_resizable: false,
        high_dpi: true,
        ..Default::default()
    }
}

fn collides(balloon: Vec2, rect: Rect) -> bool {
    let edge = balloon.clamp(vec2(rect.x, rect.y), vec2(rect.x + rect.w, rect.y + rect.h));
    balloon.distance_squared(edge) < BODY_RADIUS * BODY_RADIUS
}

fn draw_row(row: &Row, width: f32, time: f32) {
    let color = row.kind.color();
    for rect in row.bounds(width, time) {
        draw_rectangle(rect.x, rect.y, rect.w, rect.h, alpha(color, 0.29));
        draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 1.3, color);
        let middle = rect.y + rect.h * 0.5;
        match row.kind {
            Barrier::Clouds => {
                for i in 1..(rect.w / 28.0) as usize {
                    draw_circle(rect.x + i as f32 * 28.0, middle, 8.0, alpha(color, 0.28));
                }
            }
            Barrier::Ropes => draw_line(rect.x, middle, rect.x + rect.w, middle, 1.3, color),
            Barrier::Drift => {
                for i in 1..(rect.w / 22.0) as usize {
                    let x = rect.x + i as f32 * 22.0;
                    draw_line(x - 5.0, middle + 4.0, x + 5.0, middle - 4.0, 1.15, color);
                }
            }
        }
    }
    let center = row.center(time);
    match row.pickup {
        Some(Pickup::Light) => draw_poly(center, row.y, 4, 8.0, 0.0, GOLD),
        Some(Pickup::Shield) => {
            draw_poly(center, row.y, 6, 9.0, 0.0, TEAL);
            draw_circle_lines(center, row.y, 13.0, 1.0, TEAL);
        }
        None => {}
    }
}

#[macroquad::main(conf)]
async fn main() {
    seed_rng();
    if !title_screen(
        "Doodle Balloon",
        "Durch die Wolken nach oben",
        &[
            "Pfeiltasten oder A/D lenken, alternativ Maus ziehen",
            "Wolkenbögen, Seilslalom und wandernde Lücken",
            "Türkise Schilde halten eine Kollision aus",
        ],
        THEME,
    )
    .await
    {
        return;
    }
    loop {
        let Some(score) = play().await else { return };
        let best = highscore::load(ID);
        if score > best {
            highscore::save(ID, score);
        }
        if !game_over_screen(score, best, THEME).await {
            return;
        }
    }
}

fn steer(x: f32, direction: f32, pointer: Option<f32>, width: f32, dt: f32) -> f32 {
    let step = STEER_SPEED * dt;
    let offset = pointer.map_or(direction * step, |target| (target - x).clamp(-step, step));
    (x + offset).clamp(BODY_RADIUS, width - BODY_RADIUS)
}

async fn play() -> Option<u32> {
    let w = screen_width();
    let h = screen_height();
    let mut pos = vec2(w * 0.5, h * 0.69);
    let mut runtime = 0.0;
    let mut distance = 0.0;
    let mut course = Course::new();
    let mut rows = vec![course.next(None, h * 0.29, w)];
    let mut score = 0;
    let mut passed = 0;
    let mut shield = false;
    let mut protection = 0.0_f32;
    let best = highscore::load(ID);

    loop {
        let dt = get_frame_time().min(0.04);
        if is_key_pressed(KeyCode::Escape) {
            return None;
        }
        runtime += dt;
        protection = (protection - dt).max(0.0);
        let left = is_key_down(KeyCode::Left) || is_key_down(KeyCode::A);
        let right = is_key_down(KeyCode::Right) || is_key_down(KeyCode::D);
        let direction = (i32::from(right) - i32::from(left)) as f32;
        let pointer = is_mouse_button_down(MouseButton::Left).then(|| mouse_position().0);
        pos.x = steer(pos.x, direction, pointer, w, dt);

        let ascent = START_ASCENT + (MAX_ASCENT - START_ASCENT) * (passed as f32 / 27.0).min(1.0);
        distance += ascent * dt;
        for row in &mut rows {
            row.y += ascent * dt;
            if protection == 0.0
                && row
                    .bounds(w, runtime)
                    .into_iter()
                    .any(|rect| collides(pos, rect))
            {
                if !shield {
                    return Some(score);
                }
                shield = false;
                protection = 0.90;
            }
            let pickup_at = vec2(row.center(runtime), row.y);
            if pos.distance_squared(pickup_at) <= 23.0 * 23.0 {
                match row.pickup.take() {
                    Some(Pickup::Light) => score += 2,
                    Some(Pickup::Shield) => shield = true,
                    None => {}
                }
            }
            if !row.passed && row.y - row.kind.height() * 0.5 > pos.y + BODY_RADIUS {
                row.passed = true;
                passed += 1;
                score += 1;
            }
        }
        while let Some(last) = rows.last().filter(|last| last.y > -70.0) {
            rows.push(course.next(Some(last), 0.0, w));
        }
        rows.retain(|row| row.y < h + 40.0);

        clear_background(palette::BG);
        for i in 0..27 {
            let x = (i as f32 * 89.2).rem_euclid(w);
            let y = (i as f32 * 117.1 + distance * 0.42).rem_euclid(h);
            draw_line(x, y, x, y + 9.0, 1.1, alpha(BLUE, 0.24));
        }
        for row in &rows {
            draw_row(row, w, runtime);
        }

        if shield || protection > 0.0 {
            draw_circle_lines(pos.x, pos.y, 23.0, 1.9, TEAL);
        }
        draw_ellipse(pos.x, pos.y - 2.0, 17.0, 19.0, 0.0, BLUE);
        draw_ellipse(pos.x - 4.0, pos.y - 4.0, 7.0, 15.0, 0.0, alpha(WHITE, 0.68));
        draw_line(
            pos.x - 5.0,
            pos.y + 13.0,
            pos.x - 4.0,
            pos.y + 24.0,
            1.4,
            FG,
        );
        draw_line(
            pos.x + 5.0,
            pos.y + 13.0,
            pos.x + 4.0,
            pos.y + 24.0,
            1.4,
            FG,
        );
        draw_rectangle(pos.x - 6.0, pos.y + 23.0, 12.0, 7.0, GOLD);
        draw_rectangle(0.0, 0.0, w, 51.0, palette::BG);
        draw_text(&format!("Punkte {score}"), 17.0, 32.0, 23.0, FG);
        if let Some(next) = rows.iter().find(|row| !row.passed) {
            text_centered(next.section.label(), w * 0.5, 31.0, 18.0, next.kind.color());
        }
        let record = format!("Bestwert {}", best.max(score));
        let size = measure_text(&record, None, 18, 1.0);
        draw_text(&record, w - size.width - 17.0, 31.0, 18.0, MUTED);
        next_frame().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_sections_vary_and_remain_reachable_at_maximum_speed() {
        let width = 500.0;
        for seed in 0..32 {
            rand::srand(seed);
            let mut course = Course::new();
            let mut previous = course.next(None, 100.0, width);
            let mut sections = Vec::new();
            for index in 1..160 {
                let row = course.next(Some(&previous), 0.0, width);
                if index >= INTRO_ROWS && (index - INTRO_ROWS) % SECTION_LEN == 0 {
                    assert_ne!(row.section, previous.section);
                }
                let space = previous.y
                    - row.y
                    - (previous.kind.height() + row.kind.height()) * 0.5
                    - 2.0 * BODY_RADIUS;
                let drift = DRIFT_RANGE
                    * (u8::from(previous.kind == Barrier::Drift)
                        + u8::from(row.kind == Barrier::Drift)) as f32;
                assert!(
                    (row.base_x - previous.base_x).abs() + drift + 18.0
                        < space * STEER_SPEED / MAX_ASCENT
                );
                for time in [0.0, 0.85, 2.0, 7.0] {
                    let [left, right] = row.bounds(width, time);
                    assert!(left.w >= 20.0 && right.w >= 20.0);
                    assert!(!collides(vec2(row.center(time), row.y), left));
                    assert!(!collides(vec2(row.center(time), row.y), right));
                }
                if !sections.contains(&row.section) {
                    sections.push(row.section);
                }
                previous = row;
            }
            assert_eq!(sections.len(), 4);
        }
    }

    #[test]
    fn steering_reverses_immediately_and_pointer_stops_at_target() {
        let right = steer(250.0, 1.0, None, 500.0, 0.025);
        assert_eq!(right, 258.0);
        assert_eq!(steer(right, 0.0, None, 500.0, 0.025), right);
        assert_eq!(steer(right, -1.0, None, 500.0, 0.025), 250.0);
        assert_eq!(steer(250.0, 0.0, Some(253.0), 500.0, 0.025), 253.0);
        assert_eq!(
            steer(481.0, 0.0, Some(550.0), 500.0, 0.025),
            500.0 - BODY_RADIUS
        );
    }
}
