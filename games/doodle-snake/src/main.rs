//! Doodle Snake – klassische Schlangen-Spielre im Launcher.
//!
//! Steuerung: Pfeiltasten / WASD, ESC = beenden.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

doodle_meta!(
    "Doodle Snake",
    "Die klassische Schlange: fresse, wachse, verbiss dich nicht selbst",
    env!("CARGO_PKG_VERSION")
);

use doodle_core::palette::{self, FG, GREEN, MUTED, RED};
use doodle_core::{
    alpha, doodle_meta, game_over_screen, seed_rng, text_centered, title_screen, ui,
};
use doodle_core::{highscore, GameTheme};
use macroquad::prelude::*;

const CELL: f32 = 24.0;
const COLS: i32 = 20;
const ROWS: i32 = 20;
const BOARD_W: f32 = CELL * COLS as f32; // 480 px
const BOARD_H: f32 = CELL * ROWS as f32;
const LEFT: f32 = 40.0;
const TOP: f32 = 120.0;
const THEME: GameTheme = GameTheme::SNAKE;
const HIGHSCORE_ID: &str = "doodle-snake";

fn conf() -> Conf {
    Conf {
        window_title: "Doodle Snake".to_owned(),
        window_width: 560,
        window_height: 660,
        window_resizable: false,
        high_dpi: true,
        ..Default::default()
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Pos(i32, i32);

/// Neue Frucht auf einem zufälligen, freien Feld.
fn spawn_food(snake: &[Pos]) -> Pos {
    loop {
        let cand = Pos(rand::gen_range(0, COLS), rand::gen_range(0, ROWS));
        if !snake.iter().any(|p| p == &cand) {
            return cand;
        }
    }
}

/// Richtung in die Warteschlange legen (ohne Duplikate, max. 2 voraus).
fn try_queue(pending: &mut Vec<(i32, i32)>, last: (i32, i32), d: (i32, i32)) {
    let direction = pending.last().copied().unwrap_or(last);
    if pending.len() < 2 && d != direction && d != (-direction.0, -direction.1) {
        pending.push(d);
    }
}

fn cell_center(p: Pos) -> Vec2 {
    vec2(
        LEFT + (p.0 as f32 + 0.5) * CELL,
        TOP + (p.1 as f32 + 0.5) * CELL,
    )
}

fn segment_center(previous: &[Pos], index: usize, target: Pos, progress: f32) -> Vec2 {
    let source = previous.get(index).copied().unwrap_or(target);
    cell_center(source).lerp(cell_center(target), progress)
}

fn draw_snake(snake: &[Pos], previous: &[Pos], progress: f32, from: (i32, i32), to: (i32, i32)) {
    const BODY_WIDTH: f32 = CELL * 0.72;
    let head = segment_center(previous, 0, snake[0], progress);
    let mut ahead = head;
    for (index, &target) in snake.iter().enumerate().skip(1) {
        let center = segment_center(previous, index, target, progress);
        // Die Segmente bleiben auch beim Abbiegen über die gemeinsame Zelle verbunden.
        let corner = cell_center(target);
        draw_line(ahead.x, ahead.y, corner.x, corner.y, BODY_WIDTH, GREEN);
        draw_line(corner.x, corner.y, center.x, center.y, BODY_WIDTH, GREEN);
        draw_circle(corner.x, corner.y, BODY_WIDTH * 0.5, GREEN);
        draw_circle(center.x, center.y, BODY_WIDTH * 0.5, GREEN);
        ahead = center;
    }

    draw_circle(head.x, head.y, CELL * 0.44, palette::ACCENT);
    let from = vec2(from.0 as f32, from.1 as f32);
    let to = vec2(to.0 as f32, to.1 as f32);
    let facing = from.lerp(to, progress).normalize();
    let side = vec2(-facing.y, facing.x);
    for sign in [-1.0, 1.0] {
        let eye = head + facing * 4.5 + side * 4.5 * sign;
        draw_circle(eye.x, eye.y, 2.4, palette::BG);
    }
}

#[macroquad::main(conf)]
async fn main() {
    seed_rng();

    if !title_screen(
        "Doodle Snake",
        "Die klassische Schlange",
        &[
            "Pfeiltasten oder WASD steuern",
            "Früchte fressen – nicht in die Wand und nicht in dich selbst beißen",
            "Mit steigendem Punktestand wird es schneller",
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
    let start_col = COLS / 2;
    let start_row = ROWS / 2;
    // Kopf (erste Zelle) liegt in Bewegungsrichtung vorne: Kopf rechts,
    // Körper dahinter nach links – sonst stößt die Schlange sofort in sich selbst.
    let mut snake: Vec<Pos> = (0..4).map(|i| Pos(start_col - i, start_row)).collect();
    let mut previous = snake.clone();
    let mut dir: (i32, i32) = (1, 0);
    let mut previous_dir = dir;
    let mut pending: Vec<(i32, i32)> = Vec::new();
    let mut food = spawn_food(&snake);
    let mut previous_food = food;
    let mut step_t = 0.155_f32;
    let mut acc = -0.75_f32;
    let mut score = 0_u32;
    let best = highscore::load(HIGHSCORE_ID);

    loop {
        let dt = get_frame_time().min(0.05);

        if is_key_pressed(KeyCode::Escape) {
            return None;
        }
        // Eingaben zwischenspeichern, damit schnelle Doppel-Eingaben nicht verloren gehen
        if is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::A) {
            try_queue(&mut pending, dir, (-1, 0));
        }
        if is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::D) {
            try_queue(&mut pending, dir, (1, 0));
        }
        if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
            try_queue(&mut pending, dir, (0, -1));
        }
        if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S) {
            try_queue(&mut pending, dir, (0, 1));
        }

        // Die Logik bleibt im Raster. Nur die Darstellung interpoliert die Zellschritte.
        acc += dt;
        while acc >= step_t {
            acc -= step_t;
            previous.clone_from(&snake);
            previous_dir = dir;
            previous_food = food;

            if let Some(d) = pending.first().copied() {
                pending.remove(0);
                if d != dir && d != (-dir.0, -dir.1) {
                    dir = d;
                }
            }

            let head = snake[0];
            let next = Pos(head.0 + dir.0, head.1 + dir.1);

            // Wand oder Körper berührt -> Ende
            if next.0 < 0 || next.0 >= COLS || next.1 < 0 || next.1 >= ROWS {
                return Some(score);
            }
            let eating = next == food;
            if !eating {
                snake.pop();
            }
            if snake.iter().any(|p| p == &next) {
                return Some(score);
            }
            snake.insert(0, next);

            if eating {
                score += 1;
                // Randfall: Feld komplett voll – es gibt kein freies Feld
                // für eine neue Frucht mehr, also endet die Runde hier.
                if snake.len() >= (COLS * ROWS) as usize {
                    return Some(score);
                }
                food = spawn_food(&snake);
                step_t = (0.155 / (1.0 + score as f32 * 0.035)).max(0.073);
            }
        }

        let progress = (acc / step_t).clamp(0.0, 1.0);
        // Frucht und Anzeige wechseln, wenn der sichtbare Kopf das Futter erreicht.
        let bite_pending = previous_food != food && progress < 0.6;
        let visible_score = score - u32::from(bite_pending);
        let visible_food = if bite_pending { previous_food } else { food };

        // Darstellung
        clear_background(palette::BG);
        text_centered("Doodle Snake", LEFT + BOARD_W * 0.5, 52.0, 34.0, FG);
        draw_text(&format!("Punkte: {visible_score}"), LEFT, 92.0, 18.0, MUTED);
        text_centered(
            &format!("Bestwert: {}", best.max(visible_score)),
            LEFT + BOARD_W * 0.5 + 130.0,
            92.0,
            18.0,
            MUTED,
        );

        // Spielfeld als Karte mit blassen Gitterlinien
        ui::card(LEFT, TOP, BOARD_W, BOARD_H);
        for i in 1..COLS {
            let x = LEFT + i as f32 * CELL;
            draw_line(x, TOP, x, TOP + BOARD_H, 1.0, alpha(palette::MUTED, 0.25));
        }
        for j in 1..ROWS {
            let y = TOP + j as f32 * CELL;
            draw_line(LEFT, y, LEFT + BOARD_W, y, 1.0, alpha(palette::MUTED, 0.25));
        }

        let fruit = cell_center(visible_food);
        draw_circle(fruit.x, fruit.y, CELL * 0.32, RED);
        draw_rectangle(fruit.x - 1.5, fruit.y - CELL * 0.32 - 4.0, 3.0, 5.0, GREEN);

        draw_snake(&snake, &previous, progress, previous_dir, dir);

        if acc < 0.0 {
            text_centered(
                "Pfeiltasten oder WASD",
                LEFT + BOARD_W * 0.5,
                TOP + BOARD_H + 34.0,
                18.0,
                MUTED,
            );
        }
        next_frame().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_interpolate_along_the_grid_and_new_tail_stays_in_place() {
        let previous = [Pos(4, 4), Pos(3, 4)];
        let head_target = Pos(4, 3);
        let head_start = cell_center(previous[0]);
        assert_eq!(segment_center(&previous, 0, head_target, 0.0), head_start);
        assert_eq!(
            segment_center(&previous, 0, head_target, 0.5),
            head_start - vec2(0.0, CELL * 0.5)
        );
        assert_eq!(
            segment_center(&previous, 0, head_target, 1.0),
            cell_center(head_target)
        );
        assert_eq!(
            segment_center(&previous, 2, previous[1], 0.5),
            cell_center(previous[1])
        );
    }
}
