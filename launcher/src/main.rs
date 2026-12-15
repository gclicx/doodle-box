//! Doodle Box – Launcher für kleine Rust-Spiele aus diesem Workspace.
//!
//! Der Launcher sucht neben seiner eigenen Datei (bzw. in `games/`-Ordnern)
//! nach Programmdateien, die mit `doodle-` beginnen, fragt jede mit dem
//! Argument `--doodle-meta` kurz nach Name/Beschreibung/Version und listet
//! sie auf. Über „Spielen“ startet jedes Spiel als eigener Prozess.
//!
//! Neues Spiel hinzufügen:
//! 1. Neuen Crate im Ordner `games/` anlegen (Crate-Name beginnt mit `doodle-`).
//! 2. `doodle_meta!("Name", "Beschreibung", env!("CARGO_PKG_VERSION"));` in `main.rs`.
//! 3. `cargo build --workspace && cargo run -p doodle-launcher` – das Spiel erscheint automatisch.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use doodle_meta::{GameMeta, META_ARG};
use eframe::egui;
use egui::{
    vec2, Align, Color32, CornerRadius, Frame, Key, Layout, Margin, Rect, RichText, ScrollArea,
    Sense, Shape, Stroke, TextStyle,
};
use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

const BG: Color32 = Color32::BLACK;
const BORDER: Color32 = Color32::from_gray(62);
const FG: Color32 = Color32::from_rgb(248, 245, 255);
const MUTED: Color32 = Color32::from_gray(186);
const MUTED_BG: Color32 = Color32::from_gray(38);
const PRIMARY: Color32 = Color32::from_rgb(166, 139, 255);
const WARNING: Color32 = Color32::from_rgb(255, 164, 151);
const RUNNING: Color32 = Color32::from_rgb(137, 234, 187);
const INK: Color32 = Color32::from_gray(18);
const BUTTON_RADIUS: u8 = 7;

/// Ein gefundenes Spiel.
struct GameEntry {
    name: String,
    description: String,
    version: String,
    path: PathBuf,
    has_meta: bool,
}

/// Laufendes Spiel (für Statusanzeige beim Beenden).
struct RunningGame {
    name: String,
    path: PathBuf,
    child: Child,
}

struct LauncherApp {
    games: Vec<GameEntry>,
    scan: Option<Receiver<Vec<GameEntry>>>,
    running: Vec<RunningGame>,
    status: String,
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([780.0, 710.0])
            .with_min_inner_size([490.0, 390.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Doodle Box",
        options,
        Box::new(|cc| {
            apply_theme(&cc.egui_ctx);
            let mut app = LauncherApp {
                games: Vec::new(),
                scan: None,
                running: Vec::new(),
                status: String::new(),
            };
            app.rescan(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}

// ---------------------------------------------------------------- scanning

/// Kandidaten-Ordner für Spiele, in der Reihenfolge der Priorität.
fn candidate_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(d) = std::env::var_os("DOODLE_GAMES_DIR") {
        dirs.push(PathBuf::from(d));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            dirs.push(dir.to_path_buf());
            dirs.push(dir.join("games"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("games"));
    }
    dirs
}

/// Sieht der Dateipfad wie ein Spiel aus? (`doodle-*`, ausführbare Erweiterung)
fn is_game_file(path: &Path) -> bool {
    let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    if !name.starts_with("doodle-") || name == "doodle-launcher" {
        return false;
    }
    if cfg!(windows) {
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    } else {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            path.metadata()
                .is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0)
        }
        #[cfg(not(unix))]
        false
    }
}

/// Fragt eine Spieledatei nach ihren Metadaten (kurzer Prozess-Handshake).
/// Gibt `None` zurück, wenn die Datei nicht antwortet oder nicht rechtzeitig endet.
fn query_meta(path: &Path) -> Option<GameMeta> {
    let mut cmd = Command::new(path);
    cmd.arg(META_ARG)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: kein Konsolen-Flash
    }
    let mut child = cmd.spawn().ok()?;
    let (tx, rx) = mpsc::channel();
    let reader = child.stdout.take().map(|stdout| {
        std::thread::Builder::new().spawn(move || {
            const MAX_META_BYTES: u64 = 64 * 1024;
            let mut line = String::new();
            if std::io::BufReader::new(stdout.take(MAX_META_BYTES + 1))
                .read_line(&mut line)
                .is_ok()
                && line.len() as u64 <= MAX_META_BYTES
            {
                let _ = tx.send(line);
            }
        })
    });
    let line = match reader {
        Some(Ok(_)) => rx.recv_timeout(Duration::from_millis(900)).ok(),
        _ => None,
    };

    // Auch nach einem Timeout den Metadatenprozess beenden und einsammeln.
    if !matches!(child.try_wait(), Ok(Some(_))) {
        let _ = child.kill();
        let _ = child.wait();
    }

    serde_json::from_str(line?.trim()).ok()
}

/// Dateiname ohne `doodle-`-Präfix als lesbarer Name ("doodle-jumper" -> "Jumper").
fn pretty_name(stem: &str) -> String {
    let rest = stem.trim_start_matches("doodle-").replace('-', " ");
    let mut c = rest.chars();
    match c.next() {
        Some(first) => first.to_uppercase().collect::<String>() + c.as_str(),
        None => stem.to_string(),
    }
}

/// Alle Programme im Workspace-Sammeln und Metadaten abfragen.
fn scan_games() -> Vec<GameEntry> {
    let mut seen = std::collections::HashSet::new();
    let mut games = Vec::new();

    for dir in candidate_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !entry.file_type().is_ok_and(|kind| kind.is_file()) || !is_game_file(&path) {
                continue;
            }
            let Ok(path) = std::path::absolute(path) else {
                continue;
            };
            let key = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let stem = key;
            let key = if cfg!(windows) {
                stem.to_ascii_lowercase()
            } else {
                stem.clone()
            };
            if !seen.insert(key) {
                continue;
            }

            let entry = match query_meta(&path) {
                Some(meta) => GameEntry {
                    name: meta.name,
                    description: meta.description,
                    version: meta.version,
                    path,
                    has_meta: true,
                },
                None => GameEntry {
                    name: pretty_name(&stem),
                    description: "Kein --doodle-meta-Handshake (doodle_meta! fehlt?)".to_string(),
                    version: "?".to_string(),
                    path,
                    has_meta: false,
                },
            };
            games.push(entry);
        }
    }

    games.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    games
}

// ---------------------------------------------------------------- app

impl LauncherApp {
    fn rescan(&mut self, ctx: &egui::Context) {
        if self.scan.is_some() {
            return;
        }

        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        match std::thread::Builder::new()
            .name("doodle-scan".into())
            .spawn(move || {
                let _ = tx.send(scan_games());
                ctx.request_repaint();
            }) {
            Ok(_) => self.scan = Some(rx),
            Err(err) => self.status = format!("Spielsuche konnte nicht starten: {err}"),
        }
    }

    fn poll_scan(&mut self) {
        let Some(scan) = &self.scan else {
            return;
        };
        match scan.try_recv() {
            Ok(games) => {
                self.status = format!("{} gefunden", game_count(games.len()));
                self.games = games;
            }
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => self.status = "Spielsuche fehlgeschlagen".into(),
        }
        self.scan = None;
    }

    fn launch(&mut self, index: usize) {
        let Some(entry) = self.games.get(index).filter(|entry| entry.has_meta) else {
            return;
        };
        if self.running.iter().any(|game| game.path == entry.path) {
            return;
        }
        let mut cmd = Command::new(&entry.path);
        #[cfg(windows)]
        {
            // Im Release-Launcher (GUI-Subsystem) kein Konsolen-Flash.
            if !cfg!(debug_assertions) {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
        }
        match cmd.spawn() {
            Ok(child) => {
                self.status = format!("Gestartet: {}", entry.name);
                self.running.push(RunningGame {
                    name: entry.name.clone(),
                    path: entry.path.clone(),
                    child,
                });
            }
            Err(err) => {
                self.status = format!("Fehler beim Starten von {}: {err}", entry.name);
            }
        }
    }

    /// Beendete Spiele austragen (kostet nichts, kein Polling-Networking).
    fn poll_running(&mut self) {
        let mut exited = Vec::new();
        self.running.retain_mut(|r| match r.child.try_wait() {
            Ok(Some(_)) => {
                exited.push(r.name.clone());
                false
            }
            Ok(None) => true,
            Err(_) => {
                exited.push(r.name.clone());
                false
            }
        });
        if !exited.is_empty() {
            self.status = format!("Beendet: {}", exited.join(", "));
        }
    }

    fn open_games_folder(&self) {
        let dir = candidate_dirs()
            .into_iter()
            .find(|d| d.is_dir())
            .unwrap_or_else(|| PathBuf::from("."));
        #[cfg(windows)]
        let _ = Command::new("explorer").arg(&dir).spawn();
        #[cfg(target_os = "macos")]
        let _ = Command::new("open").arg(&dir).spawn();
        #[cfg(target_os = "linux")]
        let _ = Command::new("xdg-open").arg(&dir).spawn();
    }
}

fn game_count(count: usize) -> String {
    if count == 1 {
        "1 Spiel".into()
    } else {
        format!("{count} Spiele")
    }
}

impl eframe::App for LauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_scan();
        self.poll_running();
        if self.scan.is_some() || !self.running.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        let f5 = ctx.input(|i| i.key_pressed(Key::F5));
        if f5 {
            self.rescan(ctx);
        }

        egui::TopBottomPanel::bottom("launcher_status")
            .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(24, 9)))
            .show(ctx, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if solid_button(ui, "Ordner öffnen", vec2(116.0, 34.0), MUTED_BG, FG, true) {
                        self.open_games_folder();
                    }
                    ui.add_space(4.0);
                    let status = if self.scan.is_some() {
                        "Suche nach Spielen …"
                    } else {
                        &self.status
                    };
                    ui.add(egui::Label::new(RichText::new(status).color(MUTED)).truncate());
                });
            });

        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(24, 19)))
            .show(ctx, |ui| {
                Frame::new()
                    .corner_radius(10)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(Margin::symmetric(21, 15))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.heading(RichText::new("Doodle Box").size(37.0).strong().color(FG));
                                ui.label(RichText::new(game_count(self.games.len())).color(MUTED));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if solid_button(ui, "Aktualisieren · F5", vec2(145.0, 38.0), MUTED_BG, FG, self.scan.is_none()) {
                                    self.rescan(ctx);
                                }
                                if self.scan.is_some() {
                                    ui.spinner();
                                }
                            });
                        });
                    });
                ui.add_space(9.0);

                let mut launch = None;
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 9.0;
                    if self.games.is_empty() && self.scan.is_none() {
                        Frame::new().stroke(Stroke::new(1.0_f32, BORDER)).corner_radius(10).inner_margin(16).show(ui, |ui| {
                            ui.heading("Keine Spiele gefunden");
                            ui.label("Lege die Spiel-EXEs neben den Launcher oder in den Unterordner games.");
                            ui.label(RichText::new("Build aus dem Quellcode: cargo build --workspace").color(MUTED));
                        });
                    }
                    for (index, entry) in self.games.iter().enumerate() {
                        let running = self.running.iter().any(|game| game.path == entry.path);
                        if draw_game_card(ui, entry, running) {
                            launch = Some(index);
                        }
                    }
                });
                if let Some(index) = launch {
                    self.launch(index);
                }
            });
    }
}

#[derive(Clone, Copy)]
enum Emblem {
    Bricks,
    Wing,
    Jump,
    Paddles,
    Snake,
    Game,
}

fn game_style(path: &Path) -> (Emblem, Color32) {
    let (emblem, [r, g, b]) = match path
        .file_stem()
        .and_then(|name| name.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("doodle-breakout") => (Emblem::Bricks, [255, 155, 132]),
        Some("doodle-flappy") => (Emblem::Wing, [255, 211, 108]),
        Some("doodle-jumper") => (Emblem::Jump, [199, 165, 255]),
        Some("doodle-pong") => (Emblem::Paddles, [119, 213, 233]),
        Some("doodle-snake") => (Emblem::Snake, [121, 220, 159]),
        _ => (Emblem::Game, [174, 177, 251]),
    };
    (emblem, Color32::from_rgb(r, g, b))
}

fn mix(from: Color32, to: Color32, t: f32) -> Color32 {
    let channel = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
    Color32::from_rgb(
        channel(from.r(), to.r()),
        channel(from.g(), to.g()),
        channel(from.b(), to.b()),
    )
}

fn draw_emblem(ui: &mut egui::Ui, emblem: Emblem, accent: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 9.0, accent);
    let p = |x, y| rect.center() + vec2(x, y);
    let ink = Stroke::new(2.4_f32, INK);
    let block =
        |x, y, w, h| painter.rect_filled(Rect::from_min_size(p(x, y), vec2(w, h)), 2.0, INK);
    match emblem {
        Emblem::Bricks => {
            block(-13.0, -10.0, 12.0, 6.0);
            block(1.0, -10.0, 12.0, 6.0);
            block(-7.0, -2.0, 14.0, 6.0);
            painter.circle_filled(p(8.0, 11.0), 3.0, INK);
        }
        Emblem::Wing => {
            painter.circle_filled(p(0.0, 0.0), 10.0, INK);
            painter.circle_filled(p(3.0, -3.0), 2.2, accent);
            painter.add(Shape::convex_polygon(
                vec![p(8.0, -2.0), p(16.0, 2.0), p(8.0, 5.0)],
                INK,
                Stroke::NONE,
            ));
        }
        Emblem::Jump => {
            painter.add(Shape::line(
                vec![p(-9.0, -2.0), p(0.0, -11.0), p(9.0, -2.0)],
                ink,
            ));
            painter.line_segment([p(0.0, -10.0), p(0.0, 5.0)], ink);
            block(-11.0, 9.0, 22.0, 3.0);
        }
        Emblem::Paddles => {
            block(-13.0, -11.0, 4.0, 16.0);
            block(9.0, -5.0, 4.0, 16.0);
            painter.circle_filled(p(0.0, 0.0), 3.7, INK);
        }
        Emblem::Snake => {
            painter.add(Shape::line(
                vec![
                    p(-12.0, 8.0),
                    p(-3.0, 8.0),
                    p(-3.0, -7.0),
                    p(10.0, -7.0),
                    p(10.0, 3.0),
                ],
                Stroke::new(5.0_f32, INK),
            ));
            painter.circle_filled(p(10.0, 4.0), 4.2, INK);
            painter.circle_filled(p(10.0, 4.0), 1.1, accent);
        }
        Emblem::Game => {
            painter.add(Shape::convex_polygon(
                vec![p(-5.0, -10.0), p(11.0, 0.0), p(-5.0, 10.0)],
                INK,
                Stroke::NONE,
            ));
        }
    }
}

fn draw_game_card(ui: &mut egui::Ui, entry: &GameEntry, running: bool) -> bool {
    ui.push_id(&entry.path, |ui| {
        let (emblem, accent) = game_style(&entry.path);
        let row =
            Frame::new()
                .inner_margin(Margin::symmetric(14, 11))
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        draw_emblem(ui, emblem, accent);
                        let right_width = 115.0;
                        let info_width =
                            (ui.available_width() - right_width - ui.spacing().item_spacing.x)
                                .max(0.0);
                        ui.allocate_ui_with_layout(
                            vec2(info_width, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(info_width);
                                ui.spacing_mut().item_spacing.y = 3.0;
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&entry.name).size(20.0).strong().color(FG),
                                    )
                                    .wrap(),
                                )
                                .on_hover_text(format!("Datei: {}", entry.path.display()));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&entry.description)
                                            .color(if entry.has_meta { MUTED } else { WARNING }),
                                    )
                                    .wrap(),
                                );
                                if entry.has_meta {
                                    ui.label(
                                        RichText::new(format!("v{}", entry.version))
                                            .size(11.0)
                                            .color(MUTED),
                                    );
                                }
                            },
                        );
                        ui.vertical(|ui| {
                            ui.add_space(7.0);
                            if !entry.has_meta || running {
                                let (label, color) = if running {
                                    ("Läuft", RUNNING)
                                } else {
                                    ("Nicht verfügbar", MUTED)
                                };
                                ui.add_sized(
                                    vec2(right_width, 39.0),
                                    egui::Label::new(RichText::new(label).color(color).strong()),
                                );
                                return false;
                            }

                            solid_button(ui, "Spielen", vec2(right_width, 39.0), accent, INK, true)
                        })
                        .inner
                    })
                    .inner
                });

        let hovering = ui.rect_contains_pointer(row.response.rect);
        let blend = ui
            .ctx()
            .animate_bool_with_time(ui.id().with("row"), hovering, 0.20);
        ui.painter().rect_stroke(
            row.response.rect,
            10.0,
            Stroke::new(1.0_f32, mix(BORDER, accent, blend * 0.32)),
            egui::StrokeKind::Inside,
        );
        row.inner
    })
    .inner
}

fn solid_button(
    ui: &mut egui::Ui,
    label: &str,
    size: egui::Vec2,
    fill: Color32,
    text: Color32,
    enabled: bool,
) -> bool {
    let backdrop = ui.painter().add(Shape::Noop);
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            ui.add_sized(
                size,
                egui::Button::new(RichText::new(label).color(text).strong()).frame(false),
            )
        })
        .inner;
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered() && enabled, 0.17);
    let silhouette = response.rect.expand(2.0 * hover);
    let fill = if enabled {
        mix(fill, FG, 0.13 * hover)
    } else {
        mix(fill, BG, 0.40)
    };
    ui.painter().set(
        backdrop,
        Shape::rect_filled(silhouette, BUTTON_RADIUS, fill),
    );
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.expand(4.0),
            BUTTON_RADIUS + 3,
            Stroke::new(1.5_f32, FG),
            egui::StrokeKind::Outside,
        );
    }
    response.clicked()
}

fn apply_theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut(|style| {
        style.visuals.panel_fill = BG;
        style.visuals.override_text_color = Some(FG);
        style.visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
        style.visuals.selection.bg_fill = PRIMARY;
        style.visuals.selection.stroke = Stroke::new(1.0_f32, INK);
        let widgets = &mut style.visuals.widgets;
        widgets.inactive.weak_bg_fill = MUTED_BG;
        widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        widgets.hovered.weak_bg_fill = mix(MUTED_BG, PRIMARY, 0.18);
        widgets.hovered.bg_stroke = Stroke::new(1.0_f32, PRIMARY);
        widgets.active.weak_bg_fill = mix(MUTED_BG, PRIMARY, 0.24);
        widgets.active.bg_stroke = Stroke::new(1.5_f32, PRIMARY);
        for widget in [
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
        ] {
            widget.corner_radius = CornerRadius::same(BUTTON_RADIUS);
        }
        style.text_styles.entry(TextStyle::Body).or_default().size = 15.0;
        style.spacing.item_spacing = vec2(12.0, 9.0);
        style.spacing.button_padding = vec2(12.0, 7.0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_card_can_launch_with_tab_and_enter() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let entry = GameEntry {
            name: "Doodle Breakout".into(),
            description: "Testspiel".into(),
            version: "0.4.0".into(),
            path: PathBuf::from("doodle-breakout.exe"),
            has_meta: true,
        };
        let render = |events: Vec<egui::Event>| {
            let mut clicked = false;
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        clicked = draw_game_card(ui, &entry, false);
                    });
                },
            );
            clicked
        };
        let press = |key| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };

        render(vec![]);
        render(vec![press(Key::Tab)]);
        assert!(render(vec![press(Key::Enter)]));
    }

    #[test]
    fn solid_button_grows_on_hover_and_returns_to_its_rest_size() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let fill = Color32::from_rgb(255, 155, 132);
        let render = |time, events| {
            let frame = ctx.run(
                egui::RawInput {
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        solid_button(ui, "Spielen", vec2(115.0, 39.0), fill, INK, true);
                    });
                },
            );
            frame
                .shapes
                .into_iter()
                .find_map(|clipped| match clipped.shape {
                    Shape::Rect(shape)
                        if shape.corner_radius == CornerRadius::same(BUTTON_RADIUS) =>
                    {
                        Some(shape)
                    }
                    _ => None,
                })
                .expect("Einfarbige Schaltfläche")
        };

        let rest = render(0.0, vec![]);
        assert_eq!(rest.fill, fill);
        render(0.05, vec![egui::Event::PointerMoved(rest.rect.center())]);
        let growing = render(0.12, vec![]);
        let hovered = render(0.30, vec![]);
        assert!(rest.rect.width() < growing.rect.width());
        assert!(growing.rect.width() < hovered.rect.width());
        render(0.35, vec![egui::Event::PointerGone]);
        let idle_again = render(0.60, vec![]);
        assert_eq!(idle_again.rect, rest.rect);
        assert_eq!(idle_again.fill, fill);
    }
}
