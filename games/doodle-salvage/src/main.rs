#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use doodle_core::palette::{self, FG, MUTED};
use doodle_core::{
    alpha, doodle_meta, game_over_screen, highscore, seed_rng, text_centered, title_screen,
    GameTheme,
};
use macroquad::prelude::*;
use std::f32::consts::TAU;

doodle_meta!(
    "Doodle Salvage",
    "Manövriere durch Meteoritenfelder, zerlege Brocken und berge ihre Energiekerne",
    env!("CARGO_PKG_VERSION")
);

const ID: &str = "doodle-salvage";
const THEME: GameTheme = GameTheme::SALVAGE;
const SHIP: Color = Color::from_rgba(167, 193, 255, 255);
const CORE: Color = Color::from_rgba(125, 245, 196, 255);
const ROCK: Color = Color::from_rgba(242, 150, 115, 255);
const FIELD_TOP: f32 = 76.0;
const STEP: f32 = 1.0 / 120.0;

fn conf() -> Conf {
    Conf {
        window_title: "Doodle Salvage".into(),
        window_width: 720,
        window_height: 600,
        window_resizable: false,
        high_dpi: true,
        ..Default::default()
    }
}

fn wrap(point: Vec2, field: Vec2) -> Vec2 {
    vec2(point.x.rem_euclid(field.x), point.y.rem_euclid(field.y))
}

fn displacement(from: Vec2, to: Vec2, field: Vec2) -> Vec2 {
    wrap(to - from + field * 0.5, field) - field * 0.5
}

fn nearby(from: Vec2, to: Vec2, range: f32, field: Vec2) -> bool {
    displacement(from, to, field).length_squared() <= range * range
}

fn direction(angle: f32) -> Vec2 {
    vec2(angle.cos(), angle.sin())
}

// Bei Randübertritt passen Darstellung und Kollision auf beiden Seiten zusammen.
fn draw_copies(pos: Vec2, radius: f32, field: Vec2, mut draw: impl FnMut(Vec2)) {
    for dy in [-field.y, 0.0, field.y] {
        for dx in [-field.x, 0.0, field.x] {
            let at = pos + vec2(dx, dy);
            if at.x >= -radius
                && at.x <= field.x + radius
                && at.y >= -radius
                && at.y <= field.y + radius
            {
                draw(at + vec2(0.0, FIELD_TOP));
            }
        }
    }
}

struct Body {
    pos: Vec2,
    vel: Vec2,
}

impl Body {
    fn drift(&mut self, field: Vec2) {
        self.pos = wrap(self.pos + self.vel * STEP, field);
    }
}

struct Meteor {
    body: Body,
    radius: f32,
    angle: f32,
    spin: f32,
    contour: [f32; 9],
}

impl Meteor {
    fn new(pos: Vec2, vel: Vec2, radius: f32) -> Self {
        Self {
            body: Body { pos, vel },
            radius,
            angle: rand::gen_range(0.0, TAU),
            spin: rand::gen_range(-1.05, 1.05),
            contour: std::array::from_fn(|_| rand::gen_range(0.80, 1.0)),
        }
    }

    fn fracture(self, axis: Vec2, field: Vec2) -> [Self; 2] {
        [-1.0, 1.0].map(|side| {
            let normal = vec2(-axis.y, axis.x) * side;
            let position = wrap(self.body.pos + normal * 12.0, field);
            Self::new(position, self.body.vel + normal * 62.0, 16.0)
        })
    }

    fn draw(&self, field: Vec2) {
        draw_copies(self.body.pos, self.radius, field, |center| {
            let points: [Vec2; 9] = std::array::from_fn(|i| {
                let angle = self.angle + TAU * i as f32 / self.contour.len() as f32;
                center + direction(angle) * self.radius * self.contour[i]
            });
            for i in 0..points.len() {
                let a = points[i];
                let b = points[(i + 1) % points.len()];
                draw_triangle(center, a, b, alpha(ROCK, 0.16));
                draw_line(a.x, a.y, b.x, b.y, 1.65, ROCK);
            }
            let crack = center + direction(self.angle) * (self.radius * 0.48);
            draw_line(
                center.x,
                center.y,
                crack.x,
                crack.y,
                1.15,
                alpha(ROCK, 0.65),
            );
        });
    }
}

struct Pulse {
    body: Body,
    remaining: f32,
}

struct Sector {
    number: u32,
    cargo: u32,
    goal: u32,
    meteors: Vec<Meteor>,
    cores: Vec<Body>,
}

impl Sector {
    fn new(number: u32, field: Vec2) -> Self {
        let goal = 2 + number.min(4);
        let speed = 42.0 + 5.0 * number.min(16) as f32;
        let meteors = (0..goal + 1)
            .map(|i| {
                // Auf einer Ellipse um den sicheren Sektor-Einstieg verteilen.
                let angle = TAU * (i as f32 + rand::gen_range(0.1, 0.7)) / (goal + 1) as f32;
                let pos = field * 0.5 + direction(angle) * field * 0.39;
                Meteor::new(
                    pos,
                    direction(rand::gen_range(0.0, TAU)) * speed,
                    rand::gen_range(29.0, 40.0),
                )
            })
            .collect();

        Self {
            number,
            cargo: 0,
            goal,
            meteors,
            cores: Vec::new(),
        }
    }

    fn hit(&mut self, index: usize, pulse_direction: Vec2, field: Vec2) {
        let meteor = self.meteors.swap_remove(index);
        if meteor.radius > 20.0 {
            self.meteors.extend(meteor.fracture(pulse_direction, field));
        } else {
            self.cores.push(Body {
                pos: meteor.body.pos,
                vel: meteor.body.vel * 0.58,
            });
        }
    }
}

#[macroquad::main(conf)]
async fn main() {
    seed_rng();
    if !title_screen(
        "Doodle Salvage",
        "Birg Energie aus treibenden Meteoren",
        &[
            "A/D oder links/rechts drehen, W oder hoch gibt Schub",
            "Leertaste feuert, S oder runter bremst",
            "Zerlege die Brocken und sammle die grünen Kerne",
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
    let field = vec2(screen_width(), screen_height() - FIELD_TOP - 40.0);
    let mut sector = Sector::new(1, field);
    let mut ship = Body {
        pos: field * 0.5,
        vel: Vec2::ZERO,
    };
    let mut angle = -TAU * 0.25;
    let mut shield = 1.3_f32;
    let mut banner = 1.2_f32;
    let mut hull = 3;
    let mut score = 0;
    let best = highscore::load(ID);
    let mut pulses: Vec<Pulse> = Vec::new();
    let mut fire_delay = 0.0_f32;
    let mut accumulated = 0.0;

    loop {
        if is_key_pressed(KeyCode::Escape) {
            return None;
        }
        let left = is_key_down(KeyCode::Left) || is_key_down(KeyCode::A);
        let right = is_key_down(KeyCode::Right) || is_key_down(KeyCode::D);
        let thrust = is_key_down(KeyCode::Up) || is_key_down(KeyCode::W);
        let brake = is_key_down(KeyCode::Down) || is_key_down(KeyCode::S);
        let fire = is_key_down(KeyCode::Space);
        let turn = (i32::from(right) - i32::from(left)) as f32;
        accumulated += get_frame_time().min(0.05);

        while accumulated >= STEP {
            accumulated -= STEP;
            angle = (angle + turn * 3.6 * STEP).rem_euclid(TAU);
            let facing = direction(angle);
            ship.vel += facing * (285.0 * STEP * f32::from(u8::from(thrust)));
            ship.vel *= (-(if brake { 3.9_f32 } else { 0.20 }) * STEP).exp();
            ship.vel = ship.vel.clamp_length_max(235.0);
            ship.drift(field);
            shield = (shield - STEP).max(0.0);
            banner = (banner - STEP).max(0.0);
            fire_delay = (fire_delay - STEP).max(0.0);
            if fire && fire_delay <= 0.0 {
                pulses.push(Pulse {
                    body: Body {
                        pos: wrap(ship.pos + facing * 15.0, field),
                        vel: ship.vel + facing * 460.0,
                    },
                    remaining: 0.62,
                });
                fire_delay = 0.18;
            }

            for meteor in &mut sector.meteors {
                meteor.body.drift(field);
                meteor.angle = (meteor.angle + meteor.spin * STEP).rem_euclid(TAU);
            }
            pulses.retain_mut(|pulse| {
                pulse.body.drift(field);
                pulse.remaining -= STEP;
                if let Some(index) = sector.meteors.iter().position(|meteor| {
                    nearby(
                        pulse.body.pos,
                        meteor.body.pos,
                        meteor.radius * 0.87 + 2.0,
                        field,
                    )
                }) {
                    sector.hit(index, pulse.body.vel.normalize(), field);
                    false
                } else {
                    pulse.remaining > 0.0
                }
            });
            sector.cores.retain_mut(|core| {
                core.drift(field);
                if nearby(ship.pos, core.pos, 23.0, field) {
                    sector.cargo += 1;
                    score += 15;
                    false
                } else {
                    true
                }
            });

            if shield == 0.0
                && sector.meteors.iter().any(|meteor| {
                    nearby(ship.pos, meteor.body.pos, meteor.radius * 0.83 + 9.0, field)
                })
            {
                hull -= 1;
                if hull == 0 {
                    return Some(score);
                }
                ship = Body {
                    pos: field * 0.5,
                    vel: Vec2::ZERO,
                };
                shield = 2.0;
            }

            if sector.cargo >= sector.goal {
                score += 35;
                sector = Sector::new(sector.number + 1, field);
                pulses.clear();
                ship = Body {
                    pos: field * 0.5,
                    vel: Vec2::ZERO,
                };
                shield = 1.4;
                banner = 1.15;
            }
        }

        clear_background(palette::BG);
        for i in 0..68 {
            let x = (19.0 + i as f32 * 137.507).rem_euclid(field.x);
            let y = FIELD_TOP + (35.0 + i as f32 * 71.31).rem_euclid(field.y);
            draw_circle(
                x,
                y,
                if i % 8 == 0 { 1.35 } else { 0.65 },
                alpha(SHIP, 0.23),
            );
        }
        for meteor in &sector.meteors {
            meteor.draw(field);
        }
        for pulse in &pulses {
            draw_copies(pulse.body.pos, 4.0, field, |at| {
                draw_circle(at.x, at.y, 2.8, SHIP)
            });
        }
        for core in &sector.cores {
            draw_copies(core.pos, 11.0, field, |at| {
                draw_poly_lines(at.x, at.y, 6, 10.0, 0.0, 1.0, alpha(CORE, 0.5));
                draw_poly(at.x, at.y, 4, 6.0, 0.0, CORE);
            });
        }
        draw_copies(ship.pos, 24.0, field, |at| {
            let facing = direction(angle);
            let side = vec2(-facing.y, facing.x);
            let nose = at + facing * 15.0;
            let left = at - facing * 7.0 - side * 11.0;
            let right = at - facing * 7.0 + side * 11.0;
            let stern = at - facing * 12.0;
            draw_triangle(nose, left, stern, SHIP);
            draw_triangle(stern, right, nose, SHIP);
            draw_circle(at.x, at.y, 4.0, palette::BG);
            if thrust {
                draw_triangle(
                    left.lerp(stern, 0.45),
                    stern - facing * 14.0,
                    right.lerp(stern, 0.45),
                    ROCK,
                );
            }
            if shield > 0.0 {
                draw_circle_lines(
                    at.x,
                    at.y,
                    21.0,
                    1.6,
                    alpha(CORE, 0.38 + 0.22 * (shield * 12.0).sin()),
                );
            }
        });
        // Die HUD-Flächen verdecken die Kopien außerhalb des Spielfelds.
        draw_rectangle(0.0, 0.0, field.x, FIELD_TOP, palette::BG);
        draw_rectangle(0.0, FIELD_TOP + field.y, field.x, 40.0, palette::BG);
        draw_line(0.0, FIELD_TOP, field.x, FIELD_TOP, 1.0, palette::BORDER);
        draw_line(
            0.0,
            FIELD_TOP + field.y,
            field.x,
            FIELD_TOP + field.y,
            1.0,
            palette::BORDER,
        );

        draw_text(&format!("Sektor {}", sector.number), 20.0, 33.0, 25.0, FG);
        draw_text(
            &format!("Kerne {} / {}", sector.cargo, sector.goal),
            20.0,
            57.0,
            18.0,
            CORE,
        );
        let score_text = format!("{score} Punkte  ·  Bestwert {}", best.max(score));
        let width = measure_text(&score_text, None, 18, 1.0).width;
        draw_text(&score_text, field.x - width - 20.0, 33.0, 18.0, MUTED);
        for i in 0..3 {
            draw_circle(
                field.x - 26.0 - i as f32 * 19.0,
                53.0,
                5.0,
                if i < hull { SHIP } else { palette::BORDER },
            );
        }
        if banner > 0.0 {
            text_centered(
                &format!("Sektor {}", sector.number),
                field.x * 0.5,
                FIELD_TOP + 49.0,
                26.0,
                CORE,
            );
        }
        text_centered(
            "Drehen links/rechts  ·  Schub hoch  ·  Bremse runter  ·  Feuer Leertaste",
            field.x * 0.5,
            screen_height() - 13.0,
            16.0,
            MUTED,
        );
        next_frame().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundary_collisions_and_salvage_quota_are_consistent() {
        let field = vec2(720.0, 484.0);
        assert!(nearby(vec2(718.0, 2.0), vec2(3.0, 480.0), 9.0, field));
        assert!(!nearby(vec2(718.0, 2.0), vec2(3.0, 480.0), 7.0, field));

        for number in [1, 4, 40] {
            let mut sector = Sector::new(number, field);
            let starting_meteors = sector.meteors.len();
            while !sector.meteors.is_empty() {
                sector.hit(0, Vec2::X, field);
            }
            assert_eq!(sector.cores.len(), starting_meteors * 2);
            assert!(sector.cores.len() > sector.goal as usize);
        }
    }
}
