#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

doodle_meta!(
    "Doodle Flappy",
    "Flattere zwischen den Röhren durch – nur eine Berührung und es ist vorbei",
    env!("CARGO_PKG_VERSION")
);

use doodle_core::palette::{self, BORDER, FG, GREEN, MUTED, SECONDARY, YELLOW};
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
const GAP_START: f32 = 192.0;
const GAP_MIN: f32 = 158.0;
const PIPE_SPACING: f32 = 235.0;
const PIPE_SPEED: f32 = 150.0;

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

struct Pipe {
    x: f32,
    gap_y: f32,
    gap: f32,
    scored: bool,
}

/// Kreis schneidet Rechteck?
fn hits_rect(cx: f32, cy: f32, r: f32, rx: f32, ry: f32, rw: f32, rh: f32) -> bool {
    let nx = cx.clamp(rx, rx + rw);
    let ny = cy.clamp(ry, ry + rh);
    (cx - nx) * (cx - nx) + (cy - ny) * (cy - ny) <= r * r
}

#[macroquad::main(conf)]
async fn main() {
    seed_rng();

    if !title_screen(
        "Doodle Flappy",
        "Zwischen den Röhren durch",
        &[
            "Pfeil hoch, Leertaste oder Klick zum Flattern",
            "Jede Röhre zählt einen Punkt",
            "Röhren und Boden beenden die Runde",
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
    let mut pipe_count = 0;
    let mut pipes: Vec<Pipe> = Vec::new();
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
        bird_vy += GRAVITY * dt;
        bird_y += bird_vy * dt;

        // Röhren bewegen, nachlegen, wegwerfen
        for p in &mut pipes {
            p.x -= PIPE_SPEED * dt;
        }
        if pipes.is_empty() || pipes[pipes.len() - 1].x < w - PIPE_SPACING {
            let x = pipes.last().map(|p| p.x + PIPE_SPACING).unwrap_or(w - 26.0);
            let difficulty = (pipe_count as f32 / 22.0).min(1.0);
            let gap = GAP_START + (GAP_MIN - GAP_START) * difficulty;
            let gap_y = pipes.last().map_or(h * 0.43, |last| {
                let max_shift = 48.0 + 62.0 * difficulty;
                (last.gap_y + rand::gen_range(-max_shift, max_shift))
                    .clamp(gap * 0.5 + 44.0, ground_y - gap * 0.5 - 36.0)
            });
            pipes.push(Pipe {
                x,
                gap_y,
                gap,
                scored: false,
            });
            pipe_count += 1;
        }
        pipes.retain(|p| p.x > -PIPE_W - 12.0);

        // Punktvergabe beim Passieren
        for p in &mut pipes {
            if !p.scored && p.x + PIPE_W < BIRD_X - BIRD_R {
                p.scored = true;
                score += 1;
            }
        }

        // Kollisionen: Röhren, Boden; Decke nur abbremsen
        let mut dead = bird_y + BIRD_R >= ground_y;
        for p in &pipes {
            let top_h = p.gap_y - p.gap * 0.5;
            let bot_y = p.gap_y + p.gap * 0.5;
            if hits_rect(BIRD_X, bird_y, HIT_R, p.x, 0.0, PIPE_W, top_h)
                || hits_rect(BIRD_X, bird_y, HIT_R, p.x, bot_y, PIPE_W, ground_y - bot_y)
            {
                dead = true;
                break;
            }
        }
        if dead {
            return Some(score);
        }
        if bird_y - BIRD_R < 0.0 {
            bird_y = BIRD_R;
            bird_vy = bird_vy.max(0.0);
        }

        // Darstellung
        clear_background(palette::BG);
        for p in &pipes {
            let top_h = p.gap_y - p.gap * 0.5;
            let bot_y = p.gap_y + p.gap * 0.5;
            draw_rectangle(p.x, 0.0, PIPE_W, top_h, GREEN);
            draw_rectangle(p.x, bot_y, PIPE_W, ground_y - bot_y, GREEN);
            draw_rectangle(p.x - 4.0, top_h - 20.0, PIPE_W + 8.0, 20.0, GREEN);
            draw_rectangle(p.x - 4.0, bot_y, PIPE_W + 8.0, 20.0, GREEN);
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
        next_frame().await;
    }
}
