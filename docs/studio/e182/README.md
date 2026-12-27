# E182 – Grafikprofile und barrierearme Darstellung

Eigenständige native Lunex-Vorschau (Bevy 0.20.1), keine produktive Registrierung und **keine Speicherung** lokaler Einstellungen. Keine Änderungen an `Cargo.toml`, `Cargo.lock`, der Engine, zentralem Menü, Spielzustand oder Save-System.

## Übernahme für das Kernteam

- `src/studio/display/mod.rs` trennt `Settings` (vollständige unveränderliche Kopierwerte: `Graphics`, `Access`, `Screen`) von `DisplayDraft` (Transaktion). `Settings` ist serialisierbar, aber das Modul liest/schreibt keine Dateien. Die produktive Preferences-Quelle bleibt beim Kernteam.
- `DisplayDraft::new` aus **tatsächlich bestätigten** lokalen Einstellungen; `change(Field, step)` bearbeitet nur `pending`. `effective` ist der live angewandte Zustand. Individuelle Renderer-Änderungen wechseln zu `Profile::Custom`. Die API gibt `committed`, `pending`, `effective` getrennt an. Die UI stellt Entwurf links und effektive Szene/Status rechts dar; `dirty()` bestimmt, ob unbestätigte Änderungen existieren.
- `preview(now)` ändert zunächst nur `effective`. Bei Bildschirmwechsel öffnet es eine unverlängerbare Vorschautransaktion mit `Trial { previous, candidate, deadline }`. `apply(now)` startet ebenfalls zunächst die sichere Vorschau, falls der Screen gewechselt wurde. Eine zweite `apply`-Anforderung reicht nicht. `confirm_preview(now, observed_screen)` erst nach expliziter Benutzerbestätigung und Rückmeldung der tatsächlichen Backend-Auflösung aufrufen; abweichender Modus führt zum vollständigen Rücksetzen.
- `tick(now)` in jedem Update mit monotoner Echtzeit `Time<Real>::elapsed_secs_f64`. Nach **8 s** ohne Bestätigung werden alle alten Werte atomar wiederhergestellt – auch bei ausbleibendem Benutzereingriff. `cancel()` / `backend_rejected()` stellen alle alten Werte wieder her. Kein Speichern während der Probe; erst beim Status `Applied` den persistierten Zustand des zentralen Adapters ändern.
- Der produktive Renderer entscheidet selbst über zulässige Bildauflösungen, Gerätelimits und Betriebssystemmodus. In der Probe bedeutet `Screen` ausschließlich das lokale Bevy-Fenster (logical 853×480 / 1680×720, native 1280×720 / 2520×1080 bei 150% Windows-DPI). Bei einem Wechsel fordert die Probe die exakten physischen Fensterpixel an (kein Abrunden bei 150% DPI). Das Desktop-Display wird nie umgestellt. Die Produktion muss die Bildschirmgrößen vom tatsächlichen Display und Modus ableiten; bei Backendfehler (oder Fokusverlust in riskantem Modus, falls erforderlich) `backend_rejected()` bzw. `cancel()` aufrufen. Der Testadapter prüft die tatsächliche Fenstergröße und sperrt Bestätigen zunächst.
- Rendereradapter der Probe: direkte `DirectionalLightShadowMap`/Schatten, `DistanceFog`, Kamerafarplane, 0/32/96 sichtbare Schneepartikel. Profile sind Ausgangspunkte, **keine Messgarantie** für Produktiv-FPS. E172 `MetricsSnapshot` liest reale Frames in der lokalen Vorschau, nicht vorgegebene Kennzahlen. E170 `Catalog::proposals` liefert gemeinsame lokalisierte Beschriftungen; neue DE/EN-Texte sind als lokale Vorschläge gekennzeichnet und können bei Übernahme in die zentrale Übersetzungsquelle verschoben werden.
- `Access::high_contrast` (dunkler, helle Lesetexte), `Vision`-Varianten (Standard, Deutan, Protan, Tritan, monochrom), `extra_symbols` (zusätzliche Roman-/Warnzeichen), `reduce_motion` und `reduce_flash`. `Palette::for_vision` dient als wiederverwendbare alternative Darstellungsfarbe semantischer Markierungen. Dies ist keine klinische Simulation, kein Vollbild-Farbfilter, kein Ersatz für Nutzertests. Grundsymbole (E147) und lesbare Textlabels sind **immer** sichtbar; Zusatzzeichen sind redundant. `warning_intensity()` variiert nur leicht und langsam, bei einer der Reduktionsoptionen konstant. Bewegungsreduktion friert die dekorative Schneebewegung ein, Spielphysik bleibt unverändert. Das Kernteam bindet die effektiven Optionen an eigene animierte HUD-/Effektmodule an; keine schnelle Blitzfolge hinzufügen.

## Quellen / Assets

Keine neuen externen Ressourcen: ursprüngliche GLB-Modelle (`models/transport/g_klasse.glb`, `nature/models/{pine_a,pine_b,birch_b,stone_cluster,bush_flowering,stone_tall}.glb`), bestehende E147-Monochromraster und Fira-Schrift aus dem Repository. Die Testlandschaft ist eine eigene PBR-Bevy-Komposition, keine eingeblendete Grafik. Keine Musik, keine Sounds: E182 definiert rein visuelle Bedienelemente, kein neuer Audiostandard.

Numerischer Kontrastcheck der definierten sRGB-Farben: helle Labelschrift #F0F7FC zu den 20 semantischen Feldfarben min. 4,68:1; selbst der gedimmte Warnmarker am unteren Pulswert (~#D6D6D6) min. 3,48:1. Zusatzformen und Text unterscheiden Markierungen auch unabhängig davon. Das ist eine Farbprüfung, keine klinische A11y-Zertifizierung.

## Native Probe

Vom Repository-Root:

```powershell
cargo test --locked --offline --example studio_e182
cargo run --locked --offline --example studio_e182 -- de compact
cargo run --locked --offline --example studio_e182 -- en wide
# Mit einem noch nicht vorhandenen Zielordner werden echte native Eingaben
# abgespielt und unveränderte PrimaryWindow-Aufnahmen angefertigt:
cargo run --locked --offline --example studio_e182 -- de compact C:\Temp\e182-de
cargo run --locked --offline --example studio_e182 -- en wide C:\Temp\e182-en
```

Interaktiv: Maus, Tab / Shift+Tab, Enter, Pfeiltasten links/rechts für Werte, Escape für vollständigen Abbruch. Die GUI-Vorschau ändert unmittelbar sichtbare Szenen- und UI-Werte.

## Nachweis

### R3: native Abnahme bestanden

Eigener Build SHA-256 `4c04893a333639d505eb5cf58055606939187dd05d906aa4187d222eed952678`. Windows 11 / GeForce RTX 5080 (Vulkan), Desktop-Skalierung 150%. Beide nativen Routen exit 0. `cargo test --locked --offline --example studio_e182`: 12 bestanden (5 Display, 3 Locale, 4 Metrics), 0 fehlgeschlagen; `cargo build --locked --offline --example studio_e182`: Erfolg. Keine gezeichneten Mockups, keine Bildretusche, keine vorgerenderten Szenen.

| Prüfung | DE Start 1280×720 | EN Start 2520×1080 |
|---|---|---|
| Native Bildschirmbelege | 22/22 | 22/22 |
| Layout/Text außerhalb Bildschirm oder eigener Button | 0 | 0 |
| Originalfenster, riskante Vorschau, Rückkehr, bestätigte Alternative | 1280×720 → 2520×1080 → 1280×720 | 2520×1080 → 1280×720 → 2520×1080 |
| Reale Zeit bis automatischer Wiederherstellung | 8,005 s | 8,004 s |
| ESC-Rückkehr, explizite verifizierte Übernahme | bestanden | bestanden |
| Reduzierte Bewegung: RT-Szenen-Crop zwischen Vorschau, Übernahme und Abbruch pixelidentisch | ja | ja |
| Reduzierte Blitze: tatsächlicher Warnsymbol-Crop zwischen denselben Aufnahmen pixelidentisch | ja | ja |

Die abschließenden Belege zeigen den echten Fensterwechsel mit exakten physischen Pixeln, gemessenen Echtzeit-Countdown und vorherigen Zustand bei Nichtbestätigung. Bei risikobehafteter Vorschau ist *Zurücksetzen/Revert* der sichere Standardfokus; erst nach bestätigter tatsächlicher Größe wird Keep aktiv. Der automatische Ablauf verwendet native Bevy-Key-Events und `InputFocus`/`Activate`, keine direkten Aufrufe der UI-Callbacks. Der Review hat R1 mit falsch umgebrochenen Labeln abgelehnt; R2 hatte einen zu früh eintreffenden automatisierten Bestätigungsversuch und eine DPI-Rundung um einen Pixel. R3 behob beide Fehler. Er zeigt das vollständige native Auto im Testfeld, Doppelkontur des Fokus und alle semantischen Namen/Symbole lesbar.

Auswahl unveränderter Original-PNG-Belege:
- [720p Ausgangsbild](proof/compact/00-initial.png), [Qualitätsentwurf noch nicht wirksam](proof/compact/01-draft-quality.png), [effektive Quality-Vorschau](proof/compact/02-preview-quality.png), [individuell 0 Schatten / 0 Partikel / 35 m](proof/compact/03d-custom-preview.png), [Performance-Abbruch](proof/compact/03b-performance-cancelled.png).
- [Deutan](proof/compact/04-deutan-preview.png), [Protan](proof/compact/04b-protan-preview.png), [Tritan](proof/compact/04c-tritan-preview.png), [720p monochrom](proof/compact/06-mono-preview.png), [Ultrawide monochrom](proof/wide/06-mono-preview.png). Auch ohne Farbe sind Eiswürfel, Gletscherzacken, gebrochene Schwarzeisform und Warndreieck klar verschieden; weiße Doppelkontur für Tastaturfokus.
- [720→UW Bestätigung](proof/compact/09-risk-countdown.png), [echtes Timeout/Rückkehr](proof/compact/10-timeout-restored.png), [expliziter Abbruch und Rückkehr](proof/compact/12-cancel-restored.png), [bestätigter UW-Modus](proof/compact/14-kept-local-mode.png).
- [UW→720 Bestätigung](proof/wide/09-risk-countdown.png), [UW nach Timeout](proof/wide/10-timeout-restored.png), [UW nach Abbruch](proof/wide/12-cancel-restored.png), [bestätigte 720p-Größe](proof/wide/14-kept-local-mode.png).

[Manifest](proof/manifest.json) enthält alle 44 erfassten Belege mit SHA-256, Größe, Zeit und Status; 30 repräsentative Original-PNGs (~7,74 MB) liegen im Repo, übrige Screens wurden nur im separaten lokalen Proof-Lauf aufbewahrt. [DE-Native Route](proof/compact-route.txt), [EN-Native Route](proof/wide-route.txt), [Testprotokoll](proof/test-r3.txt). In der nativen Ausgabe erschien die schon bekannte Vulkan-Loader-Warnung zu einem fehlenden Epic-Overlay-JSON; keine Runtime- oder E182-Validierungsfehler. FPS des kleinen Testfeldes lagen am 240-Hz-Limit; kein Spielperformance-Benchmark. E182 ist lokal ausführbar und technisch-visuell geprüft, die produktive Registrierung und echte lokale Einstellungen bleiben beim Kernteam.