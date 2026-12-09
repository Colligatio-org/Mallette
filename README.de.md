# Mallette

[English](README.md) · [简体中文](README.zh-CN.md) · [Français](README.fr.md) · **Deutsch** · [日本語](README.ja.md)

Offline-Werkzeugkasten für Windows: JSON, Regex, Kodierung/Hashing und Zeitstempel in einer einzigen nativen EXE von etwa 1,3 MB. Version 1.0.0-rc2, Lizenz GPL-3.0-or-later.


## Screenshots

Aufgenommen unter Windows 7 (Build 7600) beim Test eines 20-MB-Dokuments:

| | |
| --- | --- |
| ![Import und Formatierung einer 20-MB-JSON](docs/win7-json.jpg) | ![Info-Dialog](docs/win7-about.jpg) |
| Import und Formatierung einer 20-MB-JSON | Info: Version und Lizenz |
| ![SHA-256 der Testdatei](docs/win7-hash.jpg) | ![Zeitstempel-Umrechnung](docs/win7-timestamp.jpg) |
| Hash / Codec: SHA-256 | Zeitstempel: lokal und UTC |
| ![Live-Regex-Abgleich](docs/win7-regex.jpg) | |
| Regex: Live-Abgleich, 98 Treffer im sichtbaren Bereich | |

## Inhalt des Archivs

| Pfad | Beschreibung |
| --- | --- |
| `Mallette.exe` | Die Anwendung. Eine Datei, kein Installer, keine Laufzeitumgebung. |
| `README.md` | Dieses Dokument. |
| `README.zh-CN.md` | 简体中文 |
| `README.fr.md` | Français |
| `README.de.md` | Deutsch |
| `README.ja.md` | 日本語 |
| `LICENSE` | GNU General Public License v3, vollständiger Text. |
| `CHANGELOG.md` | Versionshistorie. |
| `source/src/main.rs` | Der gesamte Anwendungscode (eine Datei, keine Module). |
| `source/Cargo.toml` | Abhängigkeiten: `winapi` 0.3 (per Feature) und `regex` 1. |
| `source/Cargo.lock` | Feste Abhängigkeitsversionen. |
| `source/.cargo/config.toml` | Linker-Optionen für statische CRT (`+crt-static`). |
| `source/build.ps1` | Release-Paketierung: Build, Pfad-Remap, Zip, SHA-256. |
| `source/build.rs` | Übersetzt Icon und Versionsressource mit windres. |
| `source/src/mallette.rc` | Icon- und VERSIONINFO-Definitionen. |
| `source/src/mallette.ico` | Anwendungssymbol in mehreren Auflösungen. |

Das Verzeichnis `source/` liegt bei, weil die GPL verlangt, dass Empfänger der Binärdatei auch die Quellen erhalten können.

## Aus den Quellen bauen

Voraussetzungen: Rust stable und die GNU-Toolchain für Windows.

```powershell
rustup target add x86_64-pc-windows-gnu
cd <entpacktes Verzeichnis>\Mallette-1.0.0-rc2-win64\source
cargo build --release
```

Das Repository fixiert Rust 1.77.0 in `rust-toolchain.toml`. Neuere Toolchains binden Windows-10-APIs, und die EXE startet unter Windows 7 nicht mehr; bitte nicht anheben, ohne auf einem echten Windows 7 zu testen.

Icon und VERSIONINFO werden von `windres` aus den GNU binutils übersetzt. Liegt es nicht im `PATH`, zeigen Sie mit `WINDRES` darauf oder nehmen Sie das `bin`-Verzeichnis von MinGW in den `PATH` auf; ohne windres baut das Projekt weiterhin, aber die EXE erhält weder Icon noch Versionsfelder.

Ergebnis: `target\release\mallette.exe`. Bitte über Cargo bauen, nicht über `rustc`, sonst greifen die Optionen aus `.cargo/config.toml` nicht.

Um ein verteilbares Archiv neu zu erzeugen:

```powershell
.\build.ps1
```

`build.ps1` übergibt beim Bauen `--remap-path-prefix=<Ihr Profil>=/build`, damit die eingebetteten Abhängigkeitspfade keinen Benutzernamen enthalten, und bricht das Paketieren ab, falls der Name doch auftaucht. Verschieben Sie diese Option nicht in `.cargo/config.toml`: Diese Datei wird mit den Quellen ausgeliefert.

Release-Profil: `opt-level = "z"`, `lto = true`, `strip = true`, `panic = "abort"`, `codegen-units = 1`.

## Ausführen

Windows 7 x64 und neuer. Doppelklick, nichts zu installieren. Kein .NET, kein VC++-Redistributable, kein WebView2. Die Binärdatei bindet nur System-DLLs und öffnet keine Netzwerkverbindung.

Vier Arbeitsbereiche teilen sich eine Reiterleiste; jeder behält seine Eingabe, Ausgabe und Zusatzparameter.

| Bereich | Zweck |
| --- | --- |
| **JSON** | Formatieren (2 Leerzeichen) oder minimieren, mit farbiger Code-Ansicht und **Baum**-Ansicht. |
| **Regex** | Live-Abgleich mit roter Hervorhebung und Trefferzähler, 150 ms entprellt. |
| **Hash / Codec** | Base64, URL, MD5 und SHA-256 — von Hand geschrieben, ohne Krypto-Bibliothek. |
| **Zeitstempel** | Unix-Sekunden ⇄ UTC-/Lokalzeit-Strings. |

Zwei Oberflächensprachen, Chinesisch und Englisch, jederzeit über das Menü **Language** umschaltbar.

### JSON

JSON in *Input* einfügen oder importieren, dann **Execute**.

- *Extra* leer → Formatierung mit 2 Leerzeichen.
- `compact` (oder `压缩`) in *Extra* → minimieren: Leerraum außerhalb von Zeichenketten wird entfernt.
- **Code** → **Tree** für die Baumansicht, aufgebaut bis 100 KB Eingabe.

Formatieren rückt neu ein, es validiert nicht: Fehlerhafte Eingaben werden trotzdem umgebrochen. Die Baumansicht zeigt, ob die Struktur parst.

### Regex

Die Rollen sind umgekehrt: *Input* enthält das Muster, *Extra* den Testtext (oder **Import**).

Der Abgleich läuft beim Tippen, 150 ms entprellt; Treffer werden rot markiert und in der Statusleiste gezählt (`Live matches: N`), begrenzt auf 10.000. **Execute** erzwingt einen Lauf. Kompilierfehler erscheinen in der Statusleiste.

Die Engine ist die Rust-Crate [`regex`](https://docs.rs/regex): lineare Laufzeit, kein Backtracking, also keine Rückwärtsreferenzen oder Lookaround.

### Hash / Codec

*Input* ist der Text; die Operation wählt eine Teilstring-Suche ohne Beachtung der Groß-/Kleinschreibung in *Extra*:

| In *Extra* | Operation |
| --- | --- |
| `md5` | MD5 über die Bytes → 32 Hex-Zeichen, klein |
| `sha256` | SHA-256 über die Bytes → 64 Hex-Zeichen, klein |
| `b64d` oder `Base64解码` | Base64 dekodieren |
| `urld` oder `URL解码` | URL dekodieren |
| `url` | URL kodieren |
| *(leer)* | Base64 kodieren (Standard) |

Die Eingabe gilt als UTF-8; Dekodieren ist verlustbehaftet (ungültige Folgen werden ersetzt), daher ist der Bereich für Text gedacht, nicht für Binärdaten.

### Zeitstempel

*Input* ist eine Zahl oder eine Datumszeichenkette.

- **Zahl** → Unix-Sekunden. Ausgabe `Local: …` und `UTC: …`; `utc` oder `local` in *Extra* zeigt nur eine Zeile.
- **Datumszeichenkette** (`YYYY-MM-DD HH:MM:SS`, `T` erlaubt) → Unix-Sekunden, als UTC gelesen wenn *Extra* `utc` enthält oder die Zeichenkette auf `Z` endet, sonst als Lokalzeit.

Millisekunden werden nicht erkannt. Die Lokalzeit folgt dem aktuellen Windows-Zeitzonen-Bias.

## Menüs und Tastenkürzel

| Ort | Befehl | Wirkung |
| --- | --- | --- |
| File | Exit | Schließt das Fenster |
| View | Always on Top | Schaltet `WS_EX_TOPMOST` um, in `Mallette.ini` gespeichert |
| Language | 中文 / English | Wechselt die Oberflächensprache |
| Tools | Get Current Timestamp | Füllt *Input* mit Epoch-Sekunden, zeigt UTC und Lokalzeit |
| Help | Instructions | Eingebaute Kurzreferenz |
| Help | About | Version, Credits, Haftungsausschluss |

| Tastenkürzel | Aktion |
| --- | --- |
| `Ctrl+Alt+L` | Fenster einblenden / ausblenden (global) |
| `Ctrl+Alt+T` | Immer-im-Vordergrund umschalten (global) |
| `Esc` | Fenster ausblenden |

`Esc` und `Ctrl+Alt+L` blenden nur aus; erst **File → Exit** oder das Kreuz in der Titelleiste beendet den Prozess.

## Konfiguration

`Mallette.ini` neben der EXE, beim ersten Start angelegt:

```ini
[ui]
topmost=0
```

Mehr steht nicht darin. Sprache, Fenstergeometrie und Reiterzustand werden bei jedem Start zurückgesetzt. Datei löschen setzt alles zurück.

## Bekannte Einschränkungen

- **Die Ausgabe ist eine selbstgezeichnete, schreibgeschützte Ansicht** — kein Markieren, kein Kopieren. Verwenden Sie **Export**.
- Zeilen über 1.024 Bytes werden für die Anzeige umbrochen, und der Export folgt dieser Ansicht: Ein sehr langes minimiertes JSON kann Zeilenumbrüche dazugewinnen.
- **JSON-Formatierung validiert nicht**; die Baumansicht ist die Strukturprüfung.
- Der Baum-Parser ist minimal: `\uXXXX`-Escapes werden nicht dekodiert, oberhalb von 100 KB ist die Baumansicht deaktiviert.
- Regex-Hervorhebungen sind auf 10.000 Treffer begrenzt (der Zähler zeigt `10000+`).
- Zeitstempel gibt es nur in Sekunden.
- Base64-/URL-Dekodierung ist UTF-8-verlustbehaftet; Binär-Roundtrips werden nicht unterstützt.
- Import liest Rohbytes als UTF-8 in 1-MiB-Blöcken: keine GBK-/UTF-16-Erkennung, kein BOM-Strippen. Export ist UTF-8 ohne BOM.
- Kein Drag-and-Drop, kein Tray-Symbol, keine Einzelinstanz-Sperre, keine Zuletzt-verwendet-Liste.
- Es wird ein einziger Schriftstapel (`Microsoft YaHei` + `Consolas`) vorausgesetzt.

## Lizenz

Mallette ist freie Software: Weitergabe und/oder Änderung unter den Bedingungen der **GNU General Public License, Version 3 oder jeder späteren Version** — vollständiger Text in [LICENSE](LICENSE).

Verteilt in der Hoffnung, dass es nützlich ist, aber **OHNE JEDE GEWÄHRLEISTUNG**; ohne sogar die implizite Gewährleistung der Marktgängigkeit oder Eignung für einen bestimmten Zweck.

## Danksagung

In Rust geschrieben, mit den [winapi](https://crates.io/crates/winapi)-Bindings und der [regex](https://crates.io/crates/regex)-Engine. Sonst ist kein fremder Code gelinkt.

© 2026 Colligatio.
