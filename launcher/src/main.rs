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
const ICON_SIZE: f32 = 34.0;
const TITLE_SIZE: f32 = 17.0;
const DESCRIPTION_SIZE: f32 = 14.0;
const ROW_HEIGHT: f32 = 48.0;
const ROW_GAP: f32 = 5.0;
const CHROME_HEIGHT: f32 = 156.0;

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
    fit_on_start: bool,
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([940.0, 670.0])
            .with_min_inner_size([490.0, 390.0]),
        persist_window: false,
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
                fit_on_start: true,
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

    fn poll_scan(&mut self, ctx: &egui::Context) {
        let Some(scan) = &self.scan else {
            return;
        };
        match scan.try_recv() {
            Ok(games) => {
                self.status = format!("{} gefunden", game_count(games.len()));
                self.games = games;
                if std::mem::take(&mut self.fit_on_start) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(initial_size(
                        ctx,
                        &self.games,
                    )));
                }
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
        let path = &entry.path;
        if self.running.iter().any(|game| &game.path == path) {
            return;
        }
        let mut cmd = Command::new(path);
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
                    path: path.clone(),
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

fn initial_size(ctx: &egui::Context, entries: &[GameEntry]) -> egui::Vec2 {
    let monitor = ctx
        .input(|i| i.viewport().monitor_size)
        .unwrap_or(vec2(1152.0, 900.0));
    let widest = ctx.fonts(|fonts| {
        entries
            .iter()
            .flat_map(|entry| {
                [
                    (&entry.name, TITLE_SIZE),
                    (&entry.description, DESCRIPTION_SIZE),
                ]
            })
            .map(|(text, size)| {
                fonts
                    .layout_no_wrap(text.clone(), egui::FontId::proportional(size), FG)
                    .size()
                    .x
            })
            .fold(0.0_f32, f32::max)
    });
    let height = CHROME_HEIGHT + entries.len() as f32 * (ROW_HEIGHT + ROW_GAP);
    vec2(
        (widest + 268.0).clamp(
            750.0_f32.min(monitor.x - 32.0),
            (monitor.x - 32.0).max(490.0),
        ),
        height.clamp(390.0, (monitor.y - 78.0).max(390.0)),
    )
}

impl LauncherApp {
    fn render(&mut self, ctx: &egui::Context) {
        self.poll_scan(ctx);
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
            .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(22, 12)))
            .show(ctx, |ui| {
                Frame::new()
                    .corner_radius(10)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(Margin::symmetric(18, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.heading(RichText::new("Doodle Box").size(29.0).strong().color(FG));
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
                ui.add_space(5.0);

                let mut launch = None;
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = ROW_GAP;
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

impl eframe::App for LauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.render(ctx);
    }
}

#[derive(Clone, Copy)]
enum Emblem {
    Bricks,
    Wing,
    Jump,
    Paddles,
    Snake,
    Orbit,
    Echo,
    Salvage,
    Balloon,
    Game,
}

fn game_style(path: &Path) -> (Emblem, Color32) {
    let (emblem, [r, g, b]) = match path
        .file_stem()
        .and_then(|name| name.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("doodle-balloon") => (Emblem::Balloon, [144, 210, 253]),
        Some("doodle-breakout") => (Emblem::Bricks, [255, 155, 132]),
        Some("doodle-flappy") => (Emblem::Wing, [255, 211, 108]),
        Some("doodle-jumper") => (Emblem::Jump, [199, 165, 255]),
        Some("doodle-pong") => (Emblem::Paddles, [119, 213, 233]),
        Some("doodle-snake") => (Emblem::Snake, [121, 220, 159]),
        Some("doodle-orbit") => (Emblem::Orbit, [244, 145, 190]),
        Some("doodle-echo") => (Emblem::Echo, [137, 224, 213]),
        Some("doodle-salvage") => (Emblem::Salvage, [167, 193, 255]),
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
    let (rect, _) = ui.allocate_exact_size(vec2(ICON_SIZE, ICON_SIZE), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 9.0, accent);
    let p = |x, y| rect.center() + vec2(x, y) * 0.72;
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
        Emblem::Orbit => {
            painter.circle_stroke(p(0.0, 0.0), 12.0, ink);
            painter.circle_filled(p(0.0, 0.0), 3.2, INK);
            painter.circle_filled(p(9.0, -8.0), 4.1, INK);
        }
        Emblem::Echo => {
            for (x, y) in [(0.0, -10.0), (10.0, 0.0), (0.0, 10.0), (-10.0, 0.0)] {
                painter.circle_filled(p(x, y), 3.6, INK);
            }
            painter.circle_filled(p(0.0, 0.0), 2.0, INK);
        }
        Emblem::Salvage => {
            painter.add(Shape::convex_polygon(
                vec![
                    p(0.0, -13.0),
                    p(10.0, 5.0),
                    p(5.0, 10.0),
                    p(-5.0, 10.0),
                    p(-10.0, 5.0),
                ],
                INK,
                Stroke::NONE,
            ));
            painter.circle_filled(p(0.0, 0.0), 3.0, accent);
        }
        Emblem::Balloon => {
            painter.circle_filled(p(0.0, -4.0), 8.0, INK);
            painter.line_segment([p(-5.0, 4.0), p(-3.0, 10.0)], ink);
            painter.line_segment([p(5.0, 4.0), p(3.0, 10.0)], ink);
            block(-5.0, 9.0, 7.0, 4.0);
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
        let hint = format!(
            "{}\nVersion {}\nDatei: {}",
            entry.description,
            entry.version,
            entry.path.display()
        );
        let row = Frame::new()
            .inner_margin(Margin::symmetric(13, 4))
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    draw_emblem(ui, emblem, accent);
                    let right_width = 115.0;
                    let info_width =
                        (ui.available_width() - right_width - ui.spacing().item_spacing.x).max(0.0);
                    ui.allocate_ui_with_layout(
                        vec2(info_width, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(info_width);
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&entry.name)
                                        .size(TITLE_SIZE)
                                        .strong()
                                        .color(FG),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&hint);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&entry.description)
                                        .size(DESCRIPTION_SIZE)
                                        .color(if entry.has_meta { MUTED } else { WARNING }),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&hint);
                        },
                    );
                    if entry.has_meta && !running {
                        solid_button(ui, "Spielen", vec2(right_width, 34.0), accent, INK, true)
                    } else {
                        let (label, color) = if running {
                            ("Läuft", RUNNING)
                        } else {
                            ("Nicht verfügbar", MUTED)
                        };
                        ui.add_sized(
                            vec2(right_width, 34.0),
                            egui::Label::new(RichText::new(label).color(color).strong()),
                        );
                        false
                    }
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

    #[test]
    fn nine_games_fit_at_startup_without_eliding_lines() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let entries = [
            "Balloon", "Breakout", "Echo", "Flappy", "Jumper", "Orbit", "Pong", "Salvage", "Snake",
        ];
        let description =
            "Manövriere durch Meteoritenfelder, zerlege Brocken und berge ihre Energiekerne";
        let games: Vec<_> = entries
            .into_iter()
            .map(|name| GameEntry {
                name: format!("Doodle {name}"),
                description: description.into(),
                version: "0.4.0".into(),
                path: PathBuf::from(format!("doodle-{}.exe", name.to_lowercase())),
                has_meta: true,
            })
            .collect();
        let mut app = LauncherApp {
            games,
            scan: None,
            running: Vec::new(),
            status: String::new(),
            fit_on_start: false,
        };
        let mut size = vec2(0.0, 0.0);
        let mut input = egui::RawInput::default();
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .monitor_size = Some(vec2(1366.0, 768.0));
        let _ = ctx.run(input, |ctx| size = initial_size(ctx, &app.games));
        let screen = Rect::from_min_size(egui::Pos2::ZERO, size);
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let _ = ctx.run(input.clone(), |ctx| app.render(ctx));
        let frame = ctx.run(input, |ctx| app.render(ctx));
        let text: Vec<_> = frame
            .shapes
            .iter()
            .filter_map(|clip| {
                if let Shape::Text(shape) = &clip.shape {
                    Some((shape, clip.clip_rect))
                } else {
                    None
                }
            })
            .collect();
        for entry in &app.games {
            let (title, clip) = text
                .iter()
                .find(|(t, _)| t.galley.text() == entry.name)
                .unwrap_or_else(|| panic!("{} fehlt im Startfenster", entry.name));
            assert!(!title.galley.elided);
            assert!(title.pos.y + title.galley.size().y <= clip.bottom());
        }
        let descriptions: Vec<_> = text
            .iter()
            .filter(|(t, _)| t.galley.text() == description)
            .collect();
        assert_eq!(descriptions.len(), entries.len());
        assert!(descriptions
            .iter()
            .all(|(t, r)| !t.galley.elided && t.pos.y + t.galley.size().y <= r.bottom()));
    }
}
