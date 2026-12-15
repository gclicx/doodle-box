//! Doodle Jumper – springe immer höher auf Plattformen (Doodle-Jump-Prinzip).
//!
//! Steuerung: Pfeiltasten / A+D, ESC = beenden. Das Auto-Springen passiert
//! bei jeder Berührung einer Plattform von oben.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

doodle_meta!(
    "Doodle Jumper",
    "Klettere durch Slaloms, Sprungfolgen und riskante Abkürzungen",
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
const SECTION_LEN: u32 = 6;
const INTRO_LEN: u32 = 3;
const SPRING_V: f32 = -815.0;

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
    Spring,
    Phase,
    Spikes,
}

#[derive(Clone, Copy)]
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

    fn solidity(&self, time: f32) -> f32 {
        if self.kind == Kind::Phase {
            0.5 + 0.5 * (2.6 * time + self.y * 0.041).cos()
        } else {
            1.0
        }
    }

    fn color(&self) -> Color {
        match self.kind {
            Kind::Normal => GREEN,
            Kind::Moving => BLUE,
            Kind::Breakable => ORANGE,
            Kind::Spring => Color::from_rgba(199, 165, 255, 255),
            Kind::Phase => palette::ACCENT,
            Kind::Spikes => palette::RED,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Layout {
    Intro,
    Steps,
    Slalom,
    LongJumps,
}

struct Route {
    last: Vec2,
    level: u32,
    layout: Layout,
    side: f32,
}

impl Route {
    fn new(last: Vec2) -> Self {
        Self {
            last,
            level: 0,
            layout: Layout::Intro,
            side: 1.0,
        }
    }

    fn next(&mut self, width: f32) -> Platform {
        let offset = self.level.saturating_sub(INTRO_LEN) % SECTION_LEN;
        if self.level >= INTRO_LEN && offset == 0 {
            let layouts: Vec<_> = [Layout::Steps, Layout::Slalom, Layout::LongJumps]
                .into_iter()
                .filter(|layout| *layout != self.layout)
                .collect();
            self.layout = layouts[rand::gen_range(0, layouts.len())];
            self.side = if rand::gen_range(0, 2) == 0 {
                -1.0
            } else {
                1.0
            };
        }

        let difficulty = (self.level as f32 / 26.0).min(1.0);
        let half_width = 49.0 - 20.0 * difficulty + rand::gen_range(-3.0, 4.0);
        let margin = half_width + EDGE;
        let (shift, gap) = match self.layout {
            Layout::Intro => (rand::gen_range(-57.0, 57.0), rand::gen_range(73.0, 91.0)),
            Layout::Steps => {
                if self.last.x + self.side * 72.0 < margin
                    || self.last.x + self.side * 72.0 > width - margin
                {
                    self.side = -self.side;
                }
                (
                    self.side * rand::gen_range(47.0, 88.0),
                    rand::gen_range(65.0, 90.0),
                )
            }
            Layout::Slalom => {
                self.side = -self.side;
                (
                    self.side * rand::gen_range(87.0, 125.0 + 17.0 * difficulty),
                    rand::gen_range(79.0, 107.0),
                )
            }
            Layout::LongJumps => {
                let side = if self.last.x > width * 0.5 { -1.0 } else { 1.0 };
                (
                    side * rand::gen_range(65.0, 110.0 + 15.0 * difficulty),
                    rand::gen_range(105.0, 120.0 + 7.0 * difficulty),
                )
            }
        };
        self.level += 1;
        self.last = vec2(
            (self.last.x + shift).clamp(margin, width - margin),
            self.last.y - gap,
        );
        Platform {
            x: self.last.x,
            y: self.last.y,
            w: 2.0 * half_width,
            kind: Kind::Normal,
            sway: 0.0,
            used: false,
        }
    }
}

fn add_platforms(platforms: &mut Vec<Platform>, route: &mut Route, limit: f32, width: f32) {
    while route.last.y > limit {
        let previous = route.last;
        let next = route.next(width);
        // Optionale Routen liegen seitlich der festen Hauptstrecke.
        if route.level > INTRO_LEN && rand::gen_range(0, 4) != 0 {
            let kind = match rand::gen_range(0, 8) {
                0 | 1 => Kind::Moving,
                2 | 3 => Kind::Breakable,
                4 => Kind::Spring,
                5 => Kind::Phase,
                _ => Kind::Spikes,
            };
            let sway = if kind == Kind::Moving {
                rand::gen_range(26.0, 49.0)
            } else {
                0.0
            };
            let w = rand::gen_range(50.0, 73.0);
            let margin = EDGE + w * 0.5 + sway;
            let mid_x = (previous.x + next.x) * 0.5;
            let side = if mid_x < width * 0.5 { 1.0 } else { -1.0 };
            let x = if kind == Kind::Spikes {
                // Gezielte Landefallen bleiben außerhalb des Korridors der Hauptroute.
                let corridor_margin = 64.0 + w * 0.5;
                if side > 0.0 {
                    previous.x.max(next.x) + corridor_margin
                } else {
                    previous.x.min(next.x) - corridor_margin
                }
            } else {
                (mid_x + rand::gen_range(80.0, 120.0) * side).clamp(margin, width - margin)
            };
            if (margin..=width - margin).contains(&x) {
                platforms.push(Platform {
                    x,
                    y: (previous.y + next.y) * 0.5,
                    w,
                    kind,
                    sway,
                    used: false,
                });
            }
        }
        platforms.push(next);
    }
}

fn steer(vx: f32, direction: f32) -> f32 {
    vx + (direction * MOVE_SPEED - vx) * STEERING * PHYSICS_STEP
}

/// Gibt bei einer Landung auf Stacheln `false` zurück.
fn step_player(
    p: &mut Player,
    platforms: &mut [Platform],
    input: f32,
    time: f32,
    width: f32,
) -> bool {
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
        return true;
    }
    for platform in platforms.iter_mut().rev() {
        if platform.used
            || platform.y < prev_bottom
            || platform.y > bottom
            || platform.solidity(time) < 0.40
        {
            continue;
        }
        let fraction = (platform.y - prev_bottom) / (p.vy * PHYSICS_STEP);
        let x_at_landing = wrap(prev_x + dx * fraction);
        if (x_at_landing - platform.center(time)).abs() <= platform.w * 0.5 + PLAYER_R * 0.7 {
            if platform.kind == Kind::Spikes {
                return false;
            }
            p.y = platform.y - PLAYER_R;
            p.vy = if platform.kind == Kind::Spring {
                SPRING_V
            } else {
                JUMP_V
            };
            platform.used = platform.kind == Kind::Breakable;
            break;
        }
    }
    true
}

#[macroquad::main(conf)]
async fn main() {
    seed_rng();

    if !title_screen(
        "Doodle Jumper",
        "Immer höher springen",
        &[
            "Pfeiltasten oder A/D zum Bewegen",
            "Grün zeigt den sicheren Weg durch die Sprungfolgen",
            "Weiche roten Stacheln aus und achte auf Flackerbretter",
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
    let mut route = Route::new(vec2(plats[0].x, base_y));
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

        add_platforms(&mut plats, &mut route, cam_y - 180.0, w);
        accumulator += dt;
        while accumulator >= PHYSICS_STEP {
            accumulator -= PHYSICS_STEP;
            elapsed += PHYSICS_STEP;
            if !step_player(&mut p, &mut plats, input, elapsed, w) {
                return Some(score);
            }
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
            if pl.kind == Kind::Spikes {
                let left = x - pl.w * 0.5;
                let stride = pl.w / 5.0;
                for i in 0..5 {
                    let px = left + i as f32 * stride;
                    draw_triangle(
                        vec2(px, sy + 8.0),
                        vec2(px + stride * 0.5, sy),
                        vec2(px + stride, sy + 8.0),
                        col,
                    );
                }
            } else if pl.kind == Kind::Phase {
                let opacity = pl.solidity(elapsed);
                draw_rectangle_lines(x - pl.w * 0.5, sy, pl.w, 9.0, 1.0, alpha(col, 0.52));
                draw_rectangle(
                    x - pl.w * 0.5,
                    sy,
                    pl.w,
                    9.0,
                    alpha(col, if opacity >= 0.40 { opacity } else { 0.08 }),
                );
            } else if pl.kind == Kind::Breakable {
                // gebrochene Optik: zwei getrennte Hälften
                draw_rectangle(x - pl.w * 0.5, sy, pl.w * 0.42, 10.0, col);
                draw_rectangle(x + pl.w * 0.08, sy, pl.w * 0.42, 10.0, col);
            } else {
                draw_rectangle(x - pl.w * 0.5, sy, pl.w, 10.0, col);
                if pl.kind == Kind::Spring {
                    for dx in [-9.0, 9.0] {
                        draw_line(x + dx - 4.0, sy + 5.0, x + dx, sy - 5.0, 2.0, FG);
                        draw_line(x + dx, sy - 5.0, x + dx + 4.0, sy + 5.0, 2.0, FG);
                    }
                } else {
                    draw_rectangle(x - pl.w * 0.5, sy + 2.0, pl.w, 3.0, alpha(col, 0.5));
                }
            }
        }

        // Eigener kugelförmiger Rotorläufer. Der Propeller beschleunigt beim Aufstieg.
        let sy = p.y - cam_y;
        let tilt = (p.vx / MOVE_SPEED) * 5.0;
        draw_poly(p.x, sy, 6, PLAYER_R + 1.0, 30.0, palette::YELLOW);
        draw_rectangle(p.x - 8.0, sy - 5.0, 16.0, 7.0, BLACK);
        draw_circle(p.x - 3.0 + tilt * 0.35, sy - 2.0, 1.6, WHITE);
        draw_circle(p.x + 3.0 + tilt * 0.35, sy - 2.0, 1.6, WHITE);
        draw_line(p.x, sy - 12.0, p.x + tilt, sy - 19.0, 2.0, FG);
        let rotor = 7.0 + 8.0 * (elapsed * 24.0).cos().abs();
        draw_line(
            p.x + tilt - rotor,
            sy - 19.0,
            p.x + tilt + rotor,
            sy - 19.0,
            2.4,
            FG,
        );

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
            let mut route = Route::new(vec2(width * 0.5, 0.0));
            let mut platforms = vec![Platform {
                x: route.last.x,
                y: route.last.y,
                w: 230.0,
                kind: Kind::Normal,
                sway: 0.0,
                used: false,
            }];
            add_platforms(&mut platforms, &mut route, -10_000.0, width);
            for kind in [
                Kind::Moving,
                Kind::Breakable,
                Kind::Spring,
                Kind::Phase,
                Kind::Spikes,
            ] {
                assert!(platforms.iter().any(|platform| platform.kind == kind));
            }
            let anchors: Vec<_> = platforms
                .iter()
                .enumerate()
                .filter(|(_, platform)| platform.kind == Kind::Normal)
                .map(|(index, _)| index)
                .collect();

            for pair in anchors.windows(2) {
                for trap in platforms[pair[0] + 1..pair[1]]
                    .iter()
                    .filter(|p| p.kind == Kind::Spikes)
                {
                    let a = platforms[pair[0]].x;
                    let b = platforms[pair[1]].x;
                    assert!(
                        trap.x + trap.w * 0.5 <= a.min(b) - 63.0
                            || trap.x - trap.w * 0.5 >= a.max(b) + 63.0
                    );
                }
                let from = &platforms[pair[0]];
                let to = &platforms[pair[1]];
                let target = vec2(to.x, to.y);
                let mut candidates = [*to];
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
                            assert!(step_player(
                                &mut player,
                                &mut candidates,
                                direction,
                                step as f32 * PHYSICS_STEP,
                                width,
                            ));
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

    #[test]
    fn special_platforms_respond_on_landing() {
        let fall = || Player {
            x: 240.0,
            y: -PLAYER_R - 1.0,
            vx: 0.0,
            vy: 200.0,
        };
        let platform = Platform {
            x: 240.0,
            y: 0.0,
            w: 60.0,
            kind: Kind::Spikes,
            sway: 0.0,
            used: false,
        };
        assert!(!step_player(&mut fall(), &mut [platform], 0.0, 0.0, 480.0));

        let mut spring = fall();
        assert!(step_player(
            &mut spring,
            &mut [Platform {
                kind: Kind::Spring,
                ..platform
            }],
            0.0,
            0.0,
            480.0
        ));
        assert_eq!(spring.vy, SPRING_V);

        let mut phased = fall();
        let phase = Platform {
            kind: Kind::Phase,
            ..platform
        };
        assert!(step_player(
            &mut phased,
            &mut [phase],
            0.0,
            std::f32::consts::PI / 2.6,
            480.0
        ));
        assert!(phased.vy > 0.0);
    }
}
