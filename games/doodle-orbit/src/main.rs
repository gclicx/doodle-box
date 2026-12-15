#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use doodle_core::palette::{self, FG, MUTED};
use doodle_core::{
    alpha, doodle_meta, game_over_screen, highscore, seed_rng, text_centered, title_screen,
    GameTheme,
};
use macroquad::prelude::*;
use std::collections::VecDeque;
use std::f32::consts::TAU;

doodle_meta!(
    "Doodle Orbit",
    "Schalte zwischen drei Umlaufbahnen um und sammle Sterne vor den Sperren",
    env!("CARGO_PKG_VERSION")
);

const ID: &str = "doodle-orbit";
const THEME: GameTheme = GameTheme::ORBIT;
const ACCENT: Color = Color::from_rgba(244, 145, 190, 255);
const DANGER: Color = Color::from_rgba(255, 104, 119, 255);
const STAR: Color = Color::from_rgba(255, 213, 114, 255);
const LANE_SPEED: f32 = 480.0;
const RADII: [f32; 3] = [84.0, 130.0, 176.0];

fn conf() -> Conf {
    Conf {
        window_title: "Doodle Orbit".into(),
        window_width: 540,
        window_height: 570,
        window_resizable: false,
        high_dpi: true,
        ..Default::default()
    }
}

struct Gate {
    angle: f32,
    blocked: [bool; RADII.len()],
    star_lane: usize,
}

impl Gate {
    fn new(angle: f32, passed: u32) -> Self {
        let star_lane = rand::gen_range(0, RADII.len());
        let mut blocked = [false; RADII.len()];
        blocked[(star_lane + rand::gen_range(1, RADII.len())) % RADII.len()] = true;
        let double_chance = (passed as f32 * 0.035).min(0.7);
        if rand::gen_range(0.0, 1.0) < double_chance {
            for (lane, blocked) in blocked.iter_mut().enumerate() {
                *blocked = lane != star_lane;
            }
        }
        Self {
            angle,
            blocked,
            star_lane,
        }
    }
}

fn angular_speed(elapsed: f32) -> f32 {
    0.90 + 1.30 * (1.0 - (-elapsed / 55.0).exp())
}

fn on_ring(center: Vec2, radius: f32, angle: f32) -> Vec2 {
    center + vec2(angle.cos(), angle.sin()) * radius
}

fn nearest_lane(radius: f32) -> usize {
    if radius < (RADII[0] + RADII[1]) * 0.5 {
        0
    } else if radius < (RADII[1] + RADII[2]) * 0.5 {
        1
    } else {
        2
    }
}

fn draw_gate(center: Vec2, gate: &Gate, remaining: f32) {
    let direction = vec2(gate.angle.cos(), gate.angle.sin());
    let lead = on_ring(center, RADII[0] - 11.0, gate.angle);
    let far = on_ring(center, RADII[2] + 11.0, gate.angle);
    let opacity = (1.0 - remaining / 5.2).clamp(0.24, 1.0);
    draw_line(
        lead.x,
        lead.y,
        far.x,
        far.y,
        1.0,
        alpha(MUTED, opacity * 0.55),
    );
    for (lane, radius) in RADII.iter().copied().enumerate() {
        let spot = on_ring(center, radius, gate.angle);
        if gate.blocked[lane] {
            let a = spot - direction * 13.0;
            let b = spot + direction * 13.0;
            draw_line(a.x, a.y, b.x, b.y, 7.0, alpha(DANGER, opacity));
            draw_circle(a.x, a.y, 3.5, alpha(DANGER, opacity));
            draw_circle(b.x, b.y, 3.5, alpha(DANGER, opacity));
        } else if lane == gate.star_lane {
            draw_poly(spot.x, spot.y, 4, 10.0, 0.0, alpha(STAR, opacity));
        } else {
            draw_circle_lines(spot.x, spot.y, 7.0, 1.0, alpha(MUTED, opacity));
        }
    }
}

#[macroquad::main(conf)]
async fn main() {
    seed_rng();
    if !title_screen(
        "Doodle Orbit",
        "Drei Bahnen, ein freier Weg",
        &[
            "Pfeil hoch/W nach innen, Pfeil runter/S nach außen",
            "Rote Sperren ausweichen, gelbe Sterne einsammeln",
            "Mit der Zeit wird der Umlauf immer schneller",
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

async fn play() -> Option<u32> {
    let center = vec2(screen_width() * 0.5, screen_height() * 0.54);
    let mut lane = 1_i32;
    let mut radius = RADII[1];
    let mut angle = -TAU * 0.25;
    let mut next_gate = angle + 1.85;
    let mut gates = VecDeque::new();
    let mut passed = 0;
    let mut score = 0;
    let best = highscore::load(ID);
    let mut glow = 0.0_f32;
    let mut elapsed = 0.0;

    loop {
        let dt = get_frame_time().min(0.04);
        if is_key_pressed(KeyCode::Escape) {
            return None;
        }
        let inward = is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W);
        let outward = is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S);
        lane = (lane + i32::from(outward) - i32::from(inward)).clamp(0, RADII.len() as i32 - 1);
        let diff = RADII[lane as usize] - radius;
        radius += diff.clamp(-LANE_SPEED * dt, LANE_SPEED * dt);
        elapsed += dt;
        angle += angular_speed(elapsed) * dt;
        glow = (glow - dt * 3.4).max(0.0);

        while next_gate < angle + 5.0 {
            gates.push_back(Gate::new(next_gate, passed));
            next_gate += rand::gen_range(1.20, 1.57);
        }

        // Nur den gerade passierten Querschnitt auswerten, auf der tatsächlich erreichten Bahn.
        if gates.front().is_some_and(|gate| gate.angle <= angle) {
            let gate = gates.pop_front().unwrap();
            let at_lane = nearest_lane(radius);
            if gate.blocked[at_lane] {
                return Some(score);
            }
            passed += 1;
            score += 1;
            if at_lane == gate.star_lane {
                score += 2;
                glow = 1.0;
            }
        }

        clear_background(palette::BG);
        for (index, r) in RADII.iter().copied().enumerate() {
            let selected = index == lane as usize;
            draw_circle_lines(
                center.x,
                center.y,
                r,
                1.5,
                alpha(
                    if selected { ACCENT } else { MUTED },
                    if selected { 0.48 } else { 0.35 },
                ),
            );
        }
        for gate in &gates {
            draw_gate(center, gate, gate.angle - angle);
        }
        let player = on_ring(center, radius, angle);
        draw_circle(
            player.x,
            player.y,
            14.0 + 8.0 * glow,
            alpha(STAR, 0.55 * glow),
        );
        draw_circle(player.x, player.y, 9.0, ACCENT);
        draw_circle(player.x, player.y, 3.0, WHITE);
        text_centered(&score.to_string(), center.x, center.y + 13.0, 44.0, FG);
        text_centered(
            &format!("Bestwert {}", best.max(score)),
            center.x,
            center.y + 42.0,
            17.0,
            MUTED,
        );
        text_centered(
            "Hoch / W: innen    Runter / S: außen",
            center.x,
            screen_height() - 33.0,
            17.0,
            MUTED,
        );
        next_frame().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbit_accelerates_gradually_and_leaves_time_to_change_two_lanes() {
        let start = angular_speed(0.0);
        assert!(angular_speed(1.0) - start < 0.03);
        assert!(angular_speed(25.0) > angular_speed(10.0));
        assert!(angular_speed(90.0) > angular_speed(40.0));
        let min_gate_time = 1.20 / angular_speed(1_000.0);
        let outer_to_inner_time = (RADII[2] - RADII[0]) / LANE_SPEED;
        assert!(min_gate_time - outer_to_inner_time > 0.30);
    }
}
