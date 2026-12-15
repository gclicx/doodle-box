#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

doodle_meta!(
    "Doodle Flappy",
    "Flattere zwischen den Röhren durch – wechselnde Röhrenmuster und bewegliche Lücken",
    env!("CARGO_PKG_VERSION")
);

use doodle_core::palette::{self, BLUE, BORDER, FG, GREEN, MUTED, ORANGE, SECONDARY, YELLOW};
use doodle_core::{alpha, doodle_meta, game_over_screen, seed_rng, text_centered, title_screen};
use doodle_core::{highscore, GameTheme};
use macroquad::prelude::*;

const THEME: GameTheme = GameTheme::FLAPPY;
const HIGHSCORE_ID: &str = "doodle-flappy";
const BIRD_X: f32 = 130.0;
const BIRD_R: f32 = 14.0;
const HIT_R: f32 = 11.0;
const FLAP_V: f32 = -380.0;
const GRAVITY: f32 = 1300.0;
const PIPE_W: f32 = 64.0;
const CAP_OVERHANG: f32 = 4.0;
const CAP_HEIGHT: f32 = 16.0;
const SECTION_LEN: u32 = 5;
const INTRO_LEN: u32 = 3;

fn conf() -> Conf {
    Conf {
        window_title: "Doodle Flappy".to_owned(),
        window_width: 480,
        window_height: 640,
        window_resizable: false,
        high_dpi: true,
        ..Default::default()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Pattern {
    Intro,
    Climb,
    Drop,
    Slalom,
    Drift,
}

impl Pattern {
    fn label(self) -> &'static str {
        match self {
            Self::Intro => "Anflug",
            Self::Climb => "Steigflug",
            Self::Drop => "Sinkflug",
            Self::Slalom => "Slalom",
            Self::Drift => "Wandernde Lücken",
        }
    }

    fn color(self) -> Color {
        match self {
            Self::Intro => GREEN,
            Self::Climb => YELLOW,
            Self::Drop => ORANGE,
            Self::Slalom => Color::from_rgba(199, 165, 255, 255),
            Self::Drift => BLUE,
        }
    }
}

struct Pipe {
    x: f32,
    base_y: f32,
    gap: f32,
    amplitude: f32,
    phase: f32,
    pattern: Pattern,
    scored: bool,
}

impl Pipe {
    fn rects(&self, ground: f32, time: f32) -> [Rect; 4] {
        let center = self.base_y + self.amplitude * (1.8 * time + self.phase).sin();
        let top = center - self.gap * 0.5;
        let bottom = center + self.gap * 0.5;
        [
            Rect::new(self.x, 0.0, PIPE_W, top),
            Rect::new(self.x, bottom, PIPE_W, ground - bottom),
            Rect::new(
                self.x - CAP_OVERHANG,
                top - CAP_HEIGHT,
                PIPE_W + CAP_OVERHANG * 2.0,
                CAP_HEIGHT,
            ),
            Rect::new(
                self.x - CAP_OVERHANG,
                bottom,
                PIPE_W + CAP_OVERHANG * 2.0,
                CAP_HEIGHT,
            ),
        ]
    }
}

fn next_pipe(last: Option<&Pipe>, index: u32, first_x: f32, ground: f32) -> Pipe {
    let difficulty = (index.saturating_sub(INTRO_LEN) as f32 / 22.0).min(1.0);
    let offset = index.saturating_sub(INTRO_LEN) % SECTION_LEN;
    let previous_pattern = last.map_or(Pattern::Intro, |p| p.pattern);
    let pattern = if index < INTRO_LEN {
        Pattern::Intro
    } else if offset == 0 {
        let options: Vec<_> = [
            Pattern::Climb,
            Pattern::Drop,
            Pattern::Slalom,
            Pattern::Drift,
        ]
        .into_iter()
        .filter(|pattern| *pattern != previous_pattern)
        .collect();
        options[rand::gen_range(0, options.len())]
    } else {
        previous_pattern
    };

    let amplitude = if pattern == Pattern::Drift && offset != 0 {
        rand::gen_range(14.0, 25.0)
    } else {
        0.0
    };
    let gap = if pattern == Pattern::Intro {
        178.0 - 8.0 * index as f32
    } else {
        rand::gen_range(148.0, 164.0) - 22.0 * difficulty + amplitude * 0.85
    };
    let spacing = rand::gen_range(224.0, 271.0) - 19.0 * difficulty;
    let direction = if offset % 2 == 0 { 1.0 } else { -1.0 };
    let rise = rand::gen_range(46.0, 68.0) + difficulty * 13.0;
    let shift = match pattern {
        Pattern::Intro => rand::gen_range(-53.0, 53.0),
        Pattern::Climb => -rise,
        Pattern::Drop => rise,
        Pattern::Slalom => direction * (rise + 18.0),
        Pattern::Drift => rand::gen_range(-56.0, 56.0),
    };
    let margin = gap * 0.5 + amplitude + 26.0;
    let center = last.map_or(ground * 0.45, |last| {
        // Auch bei entgegengesetztem Ausschlag bleibt ein gemeinsamer Flugkorridor.
        let safe_shift = (last.gap + gap) * 0.5 - last.amplitude - amplitude - 2.0 * HIT_R - 16.0;
        last.base_y + shift.clamp(-safe_shift, safe_shift)
    });
    Pipe {
        x: last.map_or(first_x, |last| last.x + spacing),
        base_y: center.clamp(margin, ground - margin),
        gap,
        amplitude,
        phase: rand::gen_range(0.0, std::f32::consts::TAU),
        pattern,
        scored: false,
    }
}

fn hits_rect(point: Vec2, r: f32, rect: Rect) -> bool {
    let closest = point.clamp(vec2(rect.x, rect.y), vec2(rect.x + rect.w, rect.y + rect.h));
    point.distance_squared(closest) <= r * r
}

fn scroll_speed(score: u32) -> f32 {
    158.0 + 74.0 * (score as f32 / 25.0).min(1.0)
}

#[macroquad::main(conf)]
async fn main() {
    seed_rng();

    if !title_screen(
        "Doodle Flappy",
        "Zwischen den Röhren durch",
        &[
            "Pfeil hoch, Leertaste oder Klick zum Flattern",
            "Aufstieg, Abstieg und Slalom wechseln sich ab",
            "Blaue Lücken bewegen sich, das Tempo steigt",
        ],
        THEME,
    )
    .await
    {
        return;
    }

    loop {
        let Some(score) = run_game().await else {
            return;
        };

        let best = highscore::load(HIGHSCORE_ID);
        if score > best {
            highscore::save(HIGHSCORE_ID, score);
        }

        if !game_over_screen(score, best, THEME).await {
            return;
        }
    }
}

async fn run_game() -> Option<u32> {
    let w = screen_width();
    let h = screen_height();
    let ground_y = h - 60.0;

    let mut bird_y = h * 0.4;
    let mut bird_vy = FLAP_V;
    let mut started = false;
    let mut pipe_count = 1;
    let mut pipes = vec![next_pipe(None, 0, w - 26.0, ground_y)];
    let mut time = 0.0;
    let mut score = 0_u32;
    let best = highscore::load(HIGHSCORE_ID);

    loop {
        let dt = get_frame_time().min(0.033);

        if is_key_pressed(KeyCode::Escape) {
            return None;
        }
        if is_key_pressed(KeyCode::Up)
            || is_key_pressed(KeyCode::Space)
            || is_mouse_button_pressed(MouseButton::Left)
        {
            bird_vy = FLAP_V;
            started = true;
        }

        let dt = if started { dt } else { 0.0 };
        time += dt;
        bird_y += bird_vy * dt + 0.5 * GRAVITY * dt * dt;
        bird_vy += GRAVITY * dt;

        let scroll = scroll_speed(score) * dt;
        for pipe in &mut pipes {
            pipe.x -= scroll;
        }
        let last = pipes.last().unwrap();
        if last.x < w + 35.0 {
            pipes.push(next_pipe(Some(last), pipe_count, w, ground_y));
            pipe_count += 1;
        }
        pipes.retain(|p| p.x > -PIPE_W - 12.0);

        // Punktvergabe beim Passieren
        for p in &mut pipes {
            if !p.scored && p.x + PIPE_W + CAP_OVERHANG < BIRD_X - HIT_R {
                p.scored = true;
                score += 1;
            }
        }

        // Kollisionen: Röhren, Boden; Decke nur abbremsen
        let bird = vec2(BIRD_X, bird_y);
        if bird_y + BIRD_R >= ground_y
            || pipes.iter().any(|pipe| {
                pipe.rects(ground_y, time)
                    .into_iter()
                    .any(|rect| hits_rect(bird, HIT_R, rect))
            })
        {
            return Some(score);
        }
        if bird_y - BIRD_R < 0.0 {
            bird_y = BIRD_R;
            bird_vy = bird_vy.max(0.0);
        }

        // Darstellung
        clear_background(palette::BG);
        for pipe in &pipes {
            let color = pipe.pattern.color();
            for (index, rect) in pipe.rects(ground_y, time).into_iter().enumerate() {
                draw_rectangle(
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    if index < 2 { alpha(color, 0.78) } else { color },
                );
            }
        }
        // Boden
        draw_rectangle(0.0, ground_y, w, h - ground_y, SECONDARY);
        draw_line(0.0, ground_y, w, ground_y, 2.0, BORDER);

        // Vogel
        draw_circle(BIRD_X, bird_y + 2.0, BIRD_R, alpha(palette::FG, 0.10));
        draw_circle(BIRD_X, bird_y, BIRD_R, YELLOW);
        draw_circle(BIRD_X + 5.0, bird_y - 4.0, 4.5, WHITE);
        draw_circle(BIRD_X + 6.5, bird_y - 4.0, 2.0, BLACK);
        draw_circle(BIRD_X - 3.0, bird_y - 5.0, 3.0, alpha(WHITE, 0.60));
        draw_rectangle(BIRD_X - 12.0, bird_y + 1.0, 10.0, 7.0, alpha(BLACK, 0.25));

        // Punkte
        text_centered(&format!("{score}"), w * 0.5, 64.0, 40.0, FG);
        let btxt = format!("Bestwert: {}", best.max(score));
        let bdim = measure_text(&btxt, None, 16_u16, 1.0);
        draw_text(&btxt, w - bdim.width - 14.0, 22.0, 16.0, MUTED);

        if !started {
            text_centered(
                "Pfeil hoch, Leertaste oder Klick",
                w * 0.5,
                ground_y + 36.0,
                19.0,
                FG,
            );
        }
        if started {
            if let Some(next) = pipes.iter().find(|pipe| !pipe.scored) {
                text_centered(
                    next.pattern.label(),
                    w * 0.5,
                    ground_y + 36.0,
                    19.0,
                    next.pattern.color(),
                );
            }
        }
        next_frame().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn procedural_courses_change_sections_and_keep_clear_openings() {
        let ground = 580.0;
        for seed in 0..32 {
            rand::srand(seed);
            let mut last = next_pipe(None, 0, 454.0, ground);
            let mut moving = false;
            for index in 1..160 {
                let pipe = next_pipe(Some(&last), index, 454.0, ground);
                let free_run = pipe.x - last.x - PIPE_W - 2.0 * (CAP_OVERHANG + HIT_R);
                assert!(free_run / scroll_speed(30) > 0.47);
                let shared_clearance = (last.gap + pipe.gap) * 0.5
                    - (last.base_y - pipe.base_y).abs()
                    - last.amplitude
                    - pipe.amplitude
                    - 2.0 * HIT_R;
                assert!(
                    shared_clearance > 6.0,
                    "seed {seed}, pipe {index}: {shared_clearance}"
                );
                if index >= INTRO_LEN && (index - INTRO_LEN) % SECTION_LEN == 0 {
                    assert_ne!(pipe.pattern, last.pattern);
                }
                let rects = pipe.rects(ground, 17.0);
                assert!(rects[2].y > 0.0 && rects[3].y + rects[3].h < ground);
                moving |= pipe.amplitude > 0.0;
                last = pipe;
            }
            assert!(moving);
        }
    }
}
