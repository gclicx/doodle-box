#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use doodle_core::palette::{self, FG, MUTED};
use doodle_core::{
    alpha, doodle_meta, game_over_screen, highscore, seed_rng, text_centered, title_screen,
    GameTheme,
};
use macroquad::prelude::*;

doodle_meta!(
    "Doodle Echo",
    "Merke dir Lichtfolgen und gib sie vorwärts oder rückwärts wieder",
    env!("CARGO_PKG_VERSION")
);

const ID: &str = "doodle-echo";
const THEME: GameTheme = GameTheme::ECHO;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Pad {
    Up,
    Right,
    Down,
    Left,
}

impl Pad {
    const ALL: [Self; 4] = [Self::Up, Self::Right, Self::Down, Self::Left];

    fn key(self) -> (KeyCode, KeyCode) {
        match self {
            Self::Up => (KeyCode::Up, KeyCode::W),
            Self::Right => (KeyCode::Right, KeyCode::D),
            Self::Down => (KeyCode::Down, KeyCode::S),
            Self::Left => (KeyCode::Left, KeyCode::A),
        }
    }

    fn direction(self) -> Vec2 {
        match self {
            Self::Up => vec2(0.0, -1.0),
            Self::Right => vec2(1.0, 0.0),
            Self::Down => vec2(0.0, 1.0),
            Self::Left => vec2(-1.0, 0.0),
        }
    }

    fn color(self) -> Color {
        match self {
            Self::Up => Color::from_rgba(137, 224, 213, 255),
            Self::Right => Color::from_rgba(255, 177, 115, 255),
            Self::Down => Color::from_rgba(243, 145, 190, 255),
            Self::Left => Color::from_rgba(167, 162, 255, 255),
        }
    }

    fn pressed(self) -> bool {
        let (arrow, letter) = self.key();
        is_key_pressed(arrow) || is_key_pressed(letter)
    }
}

fn conf() -> Conf {
    Conf {
        window_title: "Doodle Echo".into(),
        window_width: 520,
        window_height: 580,
        window_resizable: false,
        high_dpi: true,
        ..Default::default()
    }
}

struct Round {
    number: u32,
    sequence: Vec<Pad>,
    reverse: bool,
    interval: f32,
}

impl Round {
    fn new(number: u32) -> Self {
        let length = (3 + (number - 1) / 2).min(10);
        let mut sequence = Vec::with_capacity(length as usize);
        for _ in 0..length {
            let pad = match sequence.last() {
                Some(last) => {
                    let others: Vec<_> = Pad::ALL.into_iter().filter(|pad| pad != last).collect();
                    others[rand::gen_range(0, others.len())]
                }
                None => Pad::ALL[rand::gen_range(0, Pad::ALL.len())],
            };
            sequence.push(pad);
        }
        Self {
            number,
            sequence,
            reverse: number == 4 || (number > 4 && rand::gen_range(0, 3) == 0),
            interval: (0.66 - number as f32 * 0.027).max(0.29),
        }
    }

    fn expected(&self, index: usize) -> Pad {
        let index = if self.reverse {
            self.sequence.len() - 1 - index
        } else {
            index
        };
        self.sequence[index]
    }

    fn rule(&self) -> &'static str {
        if self.reverse {
            "Rückwärts wiedergeben"
        } else {
            "Vorwärts wiedergeben"
        }
    }
}

fn draw_round(
    round: &Round,
    status: &str,
    lit: Option<Pad>,
    wrong: Option<Pad>,
    matched: usize,
    best: u32,
) {
    let w = screen_width();
    let h = screen_height();
    let center = vec2(w * 0.5, h * 0.53);
    clear_background(palette::BG);
    draw_text(&format!("Runde {}", round.number), 24.0, 35.0, 22.0, FG);
    let record = format!("Bestwert {best}");
    let measure = measure_text(&record, None, 18, 1.0);
    draw_text(&record, w - measure.width - 24.0, 34.0, 18.0, MUTED);
    text_centered(status, center.x, 101.0, 30.0, FG);
    text_centered(round.rule(), center.x, 131.0, 19.0, MUTED);

    for pad in Pad::ALL {
        let direction = pad.direction();
        let spot = center + direction * 98.0;
        let color = pad.color();
        let active = lit == Some(pad);
        let error = wrong == Some(pad);
        let fill = if error { palette::DESTRUCTIVE } else { color };
        if active || error {
            draw_circle(spot.x, spot.y, 43.0, fill);
        } else {
            draw_circle(spot.x, spot.y, 43.0, alpha(color, 0.20));
            draw_circle_lines(spot.x, spot.y, 43.0, 2.0, alpha(color, 0.85));
        }
        let ink = if active || error { BLACK } else { color };
        let side = vec2(-direction.y, direction.x);
        let end = spot + direction * 13.0;
        let back = spot - direction * 12.0;
        draw_line(back.x, back.y, end.x, end.y, 3.0, ink);
        let wing = end - direction * 10.0;
        for sign in [-1.0, 1.0] {
            let tip = wing + side * sign * 8.0;
            draw_line(end.x, end.y, tip.x, tip.y, 3.0, ink);
        }
    }

    let dot_step = 21.0;
    let start = center.x - (round.sequence.len() - 1) as f32 * dot_step * 0.5;
    for i in 0..round.sequence.len() {
        draw_circle(
            start + i as f32 * dot_step,
            h - 92.0,
            4.5,
            if i < matched { FG } else { palette::BORDER },
        );
    }
    text_centered("Pfeiltasten oder WASD", center.x, h - 35.0, 17.0, MUTED);
}

#[macroquad::main(conf)]
async fn main() {
    seed_rng();
    if !title_screen(
        "Doodle Echo",
        "Ein Gedächtnisspiel für vier Richtungen",
        &[
            "Schau dir die blinkenden Pfeile an",
            "Wiederhole sie mit Pfeiltasten oder WASD",
            "Manche Runden verlangen die umgekehrte Reihenfolge",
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
    let mut score = 0;
    let best = highscore::load(ID);
    loop {
        let round = Round::new(score + 1);
        let mut time = 0.0;
        let mut matched = 0;
        let mut lit = None;
        let mut flash = 0.0_f32;
        let mut wrong = None;
        loop {
            let dt = get_frame_time().min(0.05);
            time += dt;
            flash = (flash - dt).max(0.0);
            if is_key_pressed(KeyCode::Escape) {
                return None;
            }

            let playback = time - 0.95;
            let index = (playback.max(0.0) / round.interval) as usize;
            if playback < 0.0 {
                draw_round(&round, "Bereit?", None, None, 0, best.max(score));
            } else if index < round.sequence.len() {
                let active = playback % round.interval < round.interval * 0.68;
                let visible = active.then(|| round.sequence[index]);
                draw_round(&round, "Merken", visible, None, 0, best.max(score));
            } else {
                if wrong.is_none() && matched < round.sequence.len() {
                    if let Some(input) = Pad::ALL.into_iter().find(|pad| pad.pressed()) {
                        if input == round.expected(matched) {
                            matched += 1;
                            lit = Some(input);
                            flash = if matched == round.sequence.len() {
                                0.55
                            } else {
                                0.16
                            };
                        } else {
                            wrong = Some(input);
                            flash = 0.65;
                        }
                    }
                }
                let done = matched == round.sequence.len();
                let status = if wrong.is_some() {
                    "Folge verfehlt"
                } else if done {
                    "Richtig!"
                } else {
                    "Dein Echo"
                };
                draw_round(
                    &round,
                    status,
                    if flash > 0.0 { lit } else { None },
                    wrong,
                    matched,
                    best.max(score),
                );
                if flash == 0.0 {
                    if wrong.is_some() {
                        return Some(score);
                    }
                    if done {
                        score += 1;
                        break;
                    }
                }
            }
            next_frame().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reversed_round_scores_in_the_opposite_order() {
        let round = Round {
            number: 4,
            sequence: vec![Pad::Down, Pad::Up, Pad::Right],
            reverse: true,
            interval: 0.5,
        };
        let order: Vec<_> = (0..round.sequence.len())
            .map(|i| round.expected(i))
            .collect();
        assert_eq!(order, [Pad::Right, Pad::Up, Pad::Down]);
    }
}
