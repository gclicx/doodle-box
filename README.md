# Doodle Box

Eine kleine Spielesammlung in Rust mit eigenem **Launcher**: Der Launcher
findet alle Spiele dieses Workspaces automatisch und startet sie als eigene
Fenster. Neue Spiele werden einfach als Crate im Ordner `games/` angelegt –
ohne Änderung am Launcher.

## Spielesammlung

| Spiel | Beschreibung | Steuerung |
|---|---|---|
| **Doodle Snake** | Klassische Schlange: fressen, wachsen, sich nicht selbst beißen | Pfeiltasten / WASD, ESC |
| **Doodle Jumper** | Springe auf Plattformen immer höher | Pfeiltasten / A+D, ESC |
| **Doodle Flappy** | Flattere zwischen den Röhren durch | Pfeil hoch / Leertaste / Klick, ESC |
| **Doodle Pong** | Pong gegen den CPU-Spieler, bis 7 Punkte | Pfeiltasten hoch/runter / W+S, ESC |
| **Doodle Breakout** | Zerlege die Mauer mit Ball und Schläger | Pfeiltasten / A+D, Leertaste / Klick für den Aufschlag, ESC |
| **Doodle Orbit** | Wechsle zwischen drei Umlaufbahnen, meide Sperren und sammle Sterne | Pfeiltasten hoch/runter / W+S, ESC |
| **Doodle Echo** | Merke dir Lichtfolgen und gib sie vorwärts oder rückwärts wieder | Pfeiltasten / WASD, ESC |
| **Doodle Balloon** | Lenke einen Ballon durch Wolkenbögen, Seilslaloms und wandernde Lücken | Pfeiltasten / A+D oder Maus ziehen, ESC |
| **Doodle Salvage** | Zerlege Meteore und birg Energiekerne für den nächsten Sektor | Pfeiltasten / WASD, Leertaste zum Feuern, ESC |

Der Launcher zeigt Name und Beschreibung jedes Spiels. Im Tooltip stehen
Version und Programmdateipfad. Laufende Spiele erscheinen mit dem Status „Läuft“. Bestwerte
abgeschlossener Runden werden pro Spiel im Benutzerprofil gespeichert.
Die Fenstergröße wird beim ersten Scan an die Spieleliste angepasst. Titel
und Beschreibungen stehen jeweils auf einer Zeile.
Launcher und Spiele verwenden einen schwarzen Hintergrund. Jedes Spiel hat
eine eigene Akzentfarbe für seine Symbole und Schaltflächen.

In **Jumper** wechseln sich Treppen, Slaloms und weite Sprünge ab. Grün
markiert die durchgehende Route, Blau bewegt sich, Orange bricht und Lila
federt dich höher. Rote Stacheln sind Landefallen, flackernde Bretter tragen
in ihrer hellen Phase. In **Flappy** wechseln Steigflug, Sinkflug, Slalom und
bewegliche Lücken. Die Röhren werden schneller und ihre Abstände variieren.
Flappy und **Breakout** warten auf den ersten Flügelschlag bzw. Aufschlag.
In **Orbit** beschleunigt der Umlauf mit der Zeit.

## Download & spielen (ohne Rust)

Fertige Windows-Builds gibt es unter
[Releases](https://github.com/gclicx/doodle-box/releases/latest)
(Windows 10/11, 64-Bit): ZIP entpacken, `Doodle Box.exe` doppelklicken,
Spiel anklicken – fertig. Die Exe ist nicht signiert; falls SmartScreen beim
ersten Start warnen sollte: *Weitere Informationen* → *Trotzdem ausführen*.
Unter Linux (x86-64, gebaut auf Ubuntu 22.04) das Archiv
`DoodleBox-Linux-x64.tar.gz` entpacken und den Launcher in einer
grafischen Sitzung starten.

```sh
tar -xzf DoodleBox-Linux-x64.tar.gz
cd doodle-box
./doodle-launcher
```

Falls unter Ubuntu 22.04 die X11-Tastaturbibliothek fehlt, installiere sie
mit `sudo apt install libxkbcommon-x11-0`.

## Auf GitHub bauen

Unter [Windows Build](https://github.com/gclicx/doodle-box/actions/workflows/windows-build.yml)
oder [Linux Build](https://github.com/gclicx/doodle-box/actions/workflows/linux-build.yml)
startet **Run workflow** einen Build für den gewählten Branch. Beide
Workflows laufen auch bei Pushes auf `main` und bei Pull Requests.
Nach einem erfolgreichen Lauf findest du das Paket unter **Artifacts**
als `DoodleBox-Windows-x64` bzw. `DoodleBox-Linux-x64`.

## Bauen & Starten

```sh
cargo build --workspace
cargo run -p doodle-launcher
```

(Der erste Build dauert einige Minuten.) Für einen schlanken Release-Build:

```sh
cargo build --workspace --release
cargo run -p doodle-launcher --release
```

Alle Spiele liegen nach dem Build neben der Launcher-Programmdatei unter
`target/release/` (bzw. `target/debug/`) – genau dort sucht der Launcher.

## Fertige Exe (Doppelklicken)

Ein verschiebbarer, startfertiger Ordner mit Launcher und allen Spielen
entsteht so:

```sh
powershell -ExecutionPolicy Bypass -File scripts\bundle.ps1
```

Danach liegt im Projektordner:

```
Doodle Box\
├── Doodle Box.exe        ← einfach doppelklicken
├── doodle-jumper.exe
├── doodle-snake.exe
├── doodle-flappy.exe
├── doodle-pong.exe
├── doodle-breakout.exe
├── doodle-orbit.exe
├── doodle-echo.exe
├── doodle-salvage.exe
└── doodle-balloon.exe
```

Der Ordner darf beliebig verschoben werden – der Launcher findet die
`doodle-*.exe` immer neben seiner eigenen Datei. Nach dem Hinzufügen neuer
Spiele einfach das Bundle-Skript erneut ausführen, dann erscheinen sie dort
und in der Liste.

## Neues Spiel hinzufügen (Checkliste)

1. Neuen Crate unter `games/` anlegen, der Name beginnt mit `doodle-`
   (z. B. `games/doodle-flappy`), und ihn in die `[workspace] members`-Liste
   der `Cargo.toml` im Hauptordner ergänzen:
   ```sh
   cargo new games/doodle-flappy
   ```
2. In `games/doodle-flappy/Cargo.toml` die Abhängigkeiten eintragen:
   ```toml
   [dependencies]
   macroquad = { workspace = true }
   doodle-core = { workspace = true }
   ```
3. In `main.rs` ganz oben das Metadaten-Makro einbinden (liefert dem Launcher
   Name, Beschreibung und Version):
   ```rust
   doodle_meta!("Doodle Flappy", "Beschreibung …", env!("CARGO_PKG_VERSION"));
   ```
4. Ein `#[macroquad::main]`-Fenster schreiben. Titelbildschirm, Game-Over,
   Farbpalette und Bestwert-Speicherung liefert `doodle-core` fertig mit
   (siehe `games/doodle-snake` als Vorlage).
5. `cargo build --workspace` und dann `cargo run -p doodle-launcher` ausführen.
   Das Spiel erscheint automatisch in der Liste.

## Wie der Launcher Spiele findet

- Suchorte (in dieser Reihenfolge, doppelte Einträge werden entfernt):
  1. Ordner aus der Umgebungsvariable `DOODLE_GAMES_DIR` (optional)
  2. Ordner neben der Launcher-Programmdatei + dortiger `games/`-Unterordner
  3. `games/` relativ zum aktuellen Verzeichnis
- Kriterium: reguläre Programmdatei, deren Name mit `doodle-` beginnt
  (der Launcher selbst wird ausgenommen).
- Jede Datei wird einmal mit dem Argument `--doodle-meta` gestartet und
  antwortet mit einer JSON-Zeile: `{"name":…,"description":…,"version":…}`.
  Das Makro `doodle_meta!` aus `doodle-meta` erledigt das **vor** der
  Fenstereröffnung, damit kein Fenster aufblinkt.
  Die Suche läuft im Hintergrund. Nach 900 ms ohne Antwort beendet der
  Launcher die Abfrage. Spiele ohne gültige Antwort erscheinen mit Hinweis
  und deaktiviertem „Spielen“-Button in der Liste.

## Workspace-Struktur

```
.
├── Cargo.toml            # Workspace (alle Crates + gemeinsame Versionen)
├── doodle-meta/          # Metadaten-Handshake zwischen Launcher und Spiel
├── doodle-core/          # Palette, Titelbildschirm, Game-Over, Bestwerte, Seed
├── launcher/             # GUI des Launchers (egui/eframe)
└── games/                # Spielesammlung (je ein Crate pro Spiel)
    ├── doodle-snake/
    ├── doodle-jumper/
    ├── doodle-flappy/
    ├── doodle-pong/
    ├── doodle-breakout/
    ├── doodle-orbit/
    ├── doodle-echo/
    ├── doodle-salvage/
    └── doodle-balloon/
```

## Tastenkürzel

- **F5** – Spieleliste im Launcher aktualisieren
- **ESC** – laufendes Spiel schließen (zurück zum Launcher)
