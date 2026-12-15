//! Doodle Jumper – springe immer höher auf Plattformen (Doodle-Jump-Prinzip).
//!
//! Steuerung: Pfeiltasten / A+D, ESC = beenden. Das Auto-Springen passiert
//! bei jeder Berührung einer Plattform von oben.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

doodle_meta!(
    "Doodle Jumper",
    "Springe auf Plattformen immer höher – wie weit kommst du?",
    env!("CARGO_PKG_VERSION")
);

use doodle_core::palette::{self, BLUE, FG, GREEN, MUTED, ORANGE};
use doodle_core::{alpha, doodle_meta, game_over_screen, seed_rng, text_centered, title_screen};
use doodle_core::{highscore, GameTheme};
use macroquad::prelude::*;

const THEME: GameTheme = GameTheme::JUMPER;
const HIGHSCORE_ID: &str = "doodle-jumper";
const PLAYER_R: f32 = 14.0;
const GRAVITY: f32 = 1500.0;
const JUMP_V: f32 = -690.0;
const MOVE_SPEED: f32 = 360.0;
const PHYSICS_STEP: f32 = 1.0 / 120.0;
const STEERING: f32 = 14.0;
const EDGE: f32 = 12.0;
const MAX_ROUTE_GAP: f32 = 106.0;
const MAX_ROUTE_SHIFT: f32 = 124.0;

fn conf() -> Conf {
    Conf {
        window_title: "Doodle Jumper".to_owned(),
        window_width: 480,
        window_height: 720,
        window_resizable: false,
        high_dpi: true,
        ..Default::default()
    }
}

struct Player {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Normal,
    Moving,
    Breakable,
}

struct Platform {
    x: f32,
    y: f32,
    w: f32,
    kind: Kind,
    sway: f32,
    used: bool,
}

impl Platform {
    fn center(&self, time: f32) -> f32 {
        self.x + self.sway * (2.1 * time + self.y).sin()
    }

    fn color(&self) -> Color {
        match self.kind {
            Kind::Normal => GREEN,
            Kind::Moving => BLUE,
            Kind::Breakable => ORANGE,
        }
    }
}

fn route_step(previous: Vec2, level: u32, width: f32) -> Platform {
    let difficulty = (level as f32 / 28.0).min(1.0);
    let half_width = 56.0 - 17.0 * difficulty;
    let gap = rand::gen_range(68.0, 80.0 + (MAX_ROUTE_GAP - 80.0) * difficulty);
    let shift = 64.0 + (MAX_ROUTE_SHIFT - 64.0) * difficulty;
    let margin = half_width + EDGE;
    let x = rand::gen_range(
        (previous.x - shift).max(margin),
        (previous.x + shift).min(width - margin),
    );
    Platform {
        x,
        y: previous.y - gap,
        w: 2.0 * half_width,
        kind: Kind::Normal,
        sway: 0.0,
        used: false,
    }
}

fn add_platforms(
    platforms: &mut Vec<Platform>,
    route: &mut Vec2,
    level: &mut u32,
    limit: f32,
    width: f32,
) {
    while route.y > limit {
        let next = route_step(*route, *level, width);
        // Bewegliche und brüchige Plattformen sind Abkürzungen oder Rettungspunkte.
        // Die Route aus grünen Plattformen bleibt durchgehend begehbar.
        if *level >= 4 && rand::gen_range(0, 3) != 0 {
            let kind = if rand::gen_range(0, 2) == 0 {
                Kind::Moving
            } else {
                Kind::Breakable
            };
            let sway = if kind == Kind::Moving { 30.0 } else { 0.0 };
            let w = 70.0;
            let margin = EDGE + w * 0.5 + sway;
            let side = if next.x < width * 0.5 { 1.0 } else { -1.0 };
            let x = ((route.x + next.x) * 0.5 + 96.0 * side).clamp(margin, width - margin);
            platforms.push(Platform {
                x,
                y: (route.y + next.y) * 0.5,
                w,
                kind,
                sway,
                used: false,
            });
        }
        *route = vec2(next.x, next.y);
        *level += 1;
        platforms.push(next);
    }
}

fn steer(vx: f32, direction: f32) -> f32 {
    vx + (direction * MOVE_SPEED - vx) * STEERING * PHYSICS_STEP
}

fn step_player(p: &mut Player, platforms: &mut [Platform], input: f32, time: f32, width: f32) {
    p.vx = steer(p.vx, input);
    let prev_bottom = p.y + PLAYER_R;
    p.vy += GRAVITY * PHYSICS_STEP;
    p.y += p.vy * PHYSICS_STEP;
    let dx = p.vx * PHYSICS_STEP;
    let wrap = |x: f32| (x + PLAYER_R).rem_euclid(width + 2.0 * PLAYER_R) - PLAYER_R;
    let prev_x = p.x;
    p.x = wrap(prev_x + dx);

    let bottom = p.y + PLAYER_R;
    if p.vy <= 0.0 {
        return;
    }
    for platform in platforms.iter_mut().rev() {
        if platform.used || platform.y < prev_bottom || platform.y > bottom {
            continue;
        }
        let fraction = (platform.y - prev_bottom) / (p.vy * PHYSICS_STEP);
        let x_at_landing = wrap(prev_x + dx * fraction);
        if (x_at_landing - platform.center(time)).abs() <= platform.w * 0.5 + PLAYER_R * 0.7 {
            p.y = platform.y - PLAYER_R;
            p.vy = JUMP_V;
            platform.used = platform.kind == Kind::Breakable;
            break;
        }
    }
}

#[macroquad::main(conf)]
async fn main() {
    seed_rng();

    if !title_screen(
        "Doodle Jumper",
        "Immer höher springen",
        &[
            "Pfeiltasten oder A/D zum Bewegen",
            "Die grünen Plattformen zeigen den Weg",
            "Blau bewegt sich, Orange hält einen Sprung",
        ],
        THEME,
    )
    .await
    {
        return;
    }

    // Nach "Leertaste = Nochmal" direkt eine neue Runde (ohne Titelscreen).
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

    let mut plats: Vec<Platform> = vec![Platform {
        x: w * 0.5,
        y: h * 0.80,
        w: 230.0,
        kind: Kind::Normal,
        sway: 0.0,
        used: false,
    }];
    let base_y = plats[0].y;
    let mut route = vec2(plats[0].x, base_y);
    let mut level = 0;
    let mut elapsed = 0.0;
    let mut accumulator = 0.0;

    let mut p = Player {
        x: w * 0.5,
        y: base_y - PLAYER_R,
        vx: 0.0,
        vy: JUMP_V,
    };
    let start_y = p.y;
    let mut cam_y = p.y - h * 0.55; // Fensterkante oben in Weltkoordinaten
    let mut score = 0_u32;
    let best = highscore::load(HIGHSCORE_ID);

    loop {
        let dt = get_frame_time().min(0.05);

        if is_key_pressed(KeyCode::Escape) {
            return None;
        }

        let right = is_key_down(KeyCode::Right) || is_key_down(KeyCode::D);
        let left = is_key_down(KeyCode::Left) || is_key_down(KeyCode::A);
        let input = (i32::from(right) - i32::from(left)) as f32;

        add_platforms(&mut plats, &mut route, &mut level, cam_y - 160.0, w);
        accumulator += dt;
        while accumulator >= PHYSICS_STEP {
            accumulator -= PHYSICS_STEP;
            elapsed += PHYSICS_STEP;
            step_player(&mut p, &mut plats, input, elapsed, w);
        }

        // Sichtbare Region aufräumen
        plats.retain(|pl| pl.y < cam_y + h + 80.0 && !pl.used);

        // Kamera folgt nach oben
        cam_y = cam_y.min(p.y - h * 0.55);

        // Punktestand = maximale Steighöhe
        score = score.max(((start_y - p.y).max(0.0) * 0.12) as u32);

        // Absturz unter das sichtbare Fenster -> Ende
        if p.y - cam_y > h + 40.0 {
            return Some(score);
        }

        // Darstellung
        clear_background(palette::BG);
        // dezente Linien als Höhenreferenz
        let grid_world_start = (cam_y / 44.0).floor() * 44.0;
        let mut gy = grid_world_start;
        while gy < cam_y + h + 44.0 {
            draw_line(
                0.0,
                gy - cam_y,
                w,
                gy - cam_y,
                1.0,
                alpha(palette::MUTED, 0.25),
            );
            gy += 44.0;
        }

        for pl in &plats {
            let x = pl.center(elapsed);
            let sy = pl.y - cam_y;
            let col = pl.color();
            if pl.kind == Kind::Breakable {
                // gebrochene Optik: zwei getrennte Hälften
                draw_rectangle(x - pl.w * 0.5, sy, pl.w * 0.42, 10.0, col);
                draw_rectangle(x + pl.w * 0.08, sy, pl.w * 0.42, 10.0, col);
            } else {
                draw_rectangle(x - pl.w * 0.5, sy, pl.w, 10.0, col);
                draw_rectangle(x - pl.w * 0.5, sy + 2.0, pl.w, 3.0, alpha(col, 0.5));
            }
        }

        // Spiel-Figur: schattierter Kreis mit Augen
        let sy = p.y - cam_y;
        draw_circle(p.x + 1.0, sy + 3.0, PLAYER_R, alpha(palette::FG, 0.10));
        draw_circle(p.x, sy, PLAYER_R, palette::YELLOW);
        draw_circle(p.x, sy, PLAYER_R - 6.0, alpha(WHITE, 0.55));
        let look = if p.vx.abs() > 30.0 {
            (p.vx / MOVE_SPEED) * 3.0
        } else {
            0.0
        };
        for side in [-1.0_f32, 1.0] {
            draw_circle(p.x + 5.0 * side, sy - 4.0, 3.5, WHITE);
            draw_circle(p.x + 5.0 * side + look, sy - 4.0, 1.6, BLACK);
        }

        // HUD
        draw_text(&format!("Punkte: {score}"), 14.0, 34.0, 20.0, FG);
        let btxt = format!("Bestwert: {}", best.max(score));
        let bdim = measure_text(&btxt, None, 20_u16, 1.0);
        draw_text(&btxt, w - bdim.width - 14.0, 34.0, 20.0, MUTED);

        if score == 0 {
            text_centered("Pfeiltasten zum Bewegen", w * 0.5, 80.0, 18.0, MUTED);
        }

        next_frame().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeded_routes_are_reachable_with_the_game_physics() {
        let width = 480.0;
        for seed in 0..64 {
            rand::srand(seed);
            let mut route = vec2(width * 0.5, 0.0);
            let mut level = 0;
            let mut platforms = vec![Platform {
                x: route.x,
                y: route.y,
                w: 230.0,
                kind: Kind::Normal,
                sway: 0.0,
                used: false,
            }];
            add_platforms(&mut platforms, &mut route, &mut level, -10_000.0, width);
            let anchors: Vec<_> = platforms
                .iter()
                .enumerate()
                .filter(|(_, platform)| platform.kind == Kind::Normal)
                .map(|(index, _)| index)
                .collect();

            for pair in anchors.windows(2) {
                let from = &platforms[pair[0]];
                let to = &platforms[pair[1]];
                let target = vec2(to.x, to.y);
                let mut candidates = [Platform {
                    x: to.x,
                    y: to.y,
                    w: to.w,
                    kind: to.kind,
                    sway: to.sway,
                    used: false,
                }];
                for edge in [-1.0, 1.0] {
                    for velocity in [-MOVE_SPEED, MOVE_SPEED] {
                        let mut player = Player {
                            x: from.x + edge * (from.w * 0.5 + PLAYER_R * 0.7),
                            y: from.y - PLAYER_R,
                            vx: velocity,
                            vy: JUMP_V,
                        };
                        for step in 0..120 {
                            let error = target.x - (player.x + player.vx / STEERING);
                            let direction = if error.abs() < 4.0 {
                                0.0
                            } else {
                                error.signum()
                            };
                            step_player(
                                &mut player,
                                &mut candidates,
                                direction,
                                step as f32 * PHYSICS_STEP,
                                width,
                            );
                            if (player.y + PLAYER_R - target.y).abs() < 0.01 && player.vy == JUMP_V
                            {
                                break;
                            }
                        }
                        assert!(
                            (player.y + PLAYER_R - target.y).abs() < 0.01 && player.vy == JUMP_V,
                            "Seed {seed}, Route {pair:?}, Rand {edge}, Geschwindigkeit {velocity}"
                        );
                    }
                }
            }
        }
    }
}
