# E112 – paralleler Native-Smoke, bewusst niedrig aufgelöst

Der Benutzer wünscht parallele technische Spieltests. `tools/review_parallel_smoke.ps1` nutzt **tatsächlich laufende eingefrorene native Solo-EXEs**, keine Renderattrappen. Bestehende strikte 720p-/Ultrawide-/Audio-/Koop-Abnahmeskripte bleiben unverändert. Kein neuer Gameplay-Testzustand. Zwei unabhängige Prozesse standardmäßig; `-Parallel 1` als exakte sequentielle Vergleichsvariante mit denselben Fällen, Build, Seed, Größe und Frames. **800×450 wäre kein zulässiger Modus:** die vorhandene `review_ui::size` akzeptiert Höhe ≥480 und würde andernfalls auf 1600×900 zurückfallen. Verwendbar `960x540` (Standard), `800x480`, `640x480`; tatsächliche PNG-IHDR-Maße werden zwingend geprüft.

## Start (nur bei freiem tatsächlichem GPU-Slot)

```powershell
# Rein synthetischer Parser-/Budget-Test, startet weder Spiel noch GPU:
& .\tools\review_parallel_smoke.ps1 -SelfTest
# Reale Pilotfälle, jeweils eindeutiger neuer RunDir:
& .\tools\review_parallel_smoke.ps1 -Exe '<frozen EXE>' -ExpectedSha '<vollständiger SHA256>' -Commit '<Git SHA>' -RunDir '<neuer Parallel-Ordner>' -Size 960x540 -Parallel 2 -Cases scanner,grove
& .\tools\review_parallel_smoke.ps1 -Exe '<dieselbe EXE>' -ExpectedSha '<derselbe SHA256>' -Commit '<Git SHA>' -RunDir '<neuer Sequenz-Ordner>' -Size 960x540 -Parallel 1 -Cases scanner,grove
```

Windows RTX 2070 SUPER 8 GiB: tatsächliche NVIDIA-VRAM- und Windows-RAM-Abfragen vor und während des Laufs (keine erdachten Kapazitäten). Standard 6.400 MiB maximale belegte VRAM, mindestens 6.144 MiB freier physischer RAM, zusätzliche konservative Startreserve 1.800/2.048 MiB. Der zweite Prozess startet erst nach dem Aufwärmintervall und neuer tatsächlicher Headroom-Messung, sonst reduziert sich parallele Belegung. Beobachtete Überschreitung beendet ausschließlich den zuletzt gestarteten eigenen Prozess zunächst per `CloseMainWindow`, danach nur bei Bedarf denselben Process-Handle; bei zwei parallelen Tests genau ein sequentieller Wiederholungsversuch mit frischem Ordner. Bei einem fremden Eisplanet-Prozess vor/nach Start werden keine weiteren Tests gestartet und nur die eigenen Prozesse beendet. Keine Änderung von Systemlautstärke, globalen Umgebungsvariablen, Fenstereingaben oder anderen Prozessen. Die tatsächliche GPU-Kapazität ist eine Abtastung; es kann zwischen zwei Messzeitpunkten kurzzeitig einen höheren Wert geben. Kein Garantieversprechen einer jederzeitigen Spitzenobergrenze.

Pro Prozess eigener Ordner mit isoliertem `LOCALAPPDATA`/`APPDATA`, frischen PNGs und separaten stdout/stderr-Dateien. `ProcessStartInfo.Environment` wird nur für diesen Child verändert, eigene Test-Preferences stumm, EXE `--solo --volume`, fester Seed 42, normale tatsächliche Bevy-Welt, kein Tunnel, kein Netzwerkpartner, keine Audiorekorder. EXE-SHA muss übereinstimmen, dazu vor/nach EXE-, Balancing-, Naturmanifest- und Ice-Shader-SHA verifizieren. Es wird keine globale Prozess- oder Volumeinstellung verändert. Rawlogs bleiben lokal im frischen RunDir (separate technische Fehleranalyse; kein Upload), begrenzte bereinigte Prüfzeilen in `results.json`.

## Technische Kriterien (nicht Grafikabnahme)

| Fall | Tatsächlicher vorhandener Spielpfad / erforderlicher Befund |
|---|---|
| `scanner` | `volume:scanner`: realer positiver Volumenabtrag/Erlös, Scannerstufe 4 und tatsächliche gültige Nahprobe, sichtbare exakte geänderte Patches. Kein Ersatz für E106 vollständige Karten-/Tool-/Koop-Prüfung. |
| `grove`, `biome-highland` (optional Küste, trocken, vulkanisch, Pilzwald) | tatsächliche geplante freigegebene Kandidaten-ID, richtiger Biomtyp, gegebener Bodenanker, echte geladene sichtbare Meshparts, positive Abtragrate/erwirtschafteter Erlös. Keine optische Wurzel-/Kronen-/LOD-Abnahme und kein Rejoin. |
| `mixed` | zwei unterschiedliche tatsächlich freigegebene sichtbare Kandidaten an der natürlichen Biomgrenze, reale Grenz-/Normalwerte, positiver Erlös/Abtrag. Der vorhandene Fixturepfad setzt Seed 42 aus der Prozessvariable, emittiert jedoch in diesem Stand keine separate Seed-Zeile; Manifest unterscheidet angefordert/bestätigt. Kein visueller Paarvergleich. |
| `flight` | `volume:flight` tatsächlicher Luftkamera-Blick auf geändertes Gelände, positiver Abtrag/Erlös und exakte sichtbare Owner. Keine Behauptung realer Flugzeugsteuerung. |
| `machines` | reale host-/helper-Volumenarbeit, Strecke, Bewegung, Treibstoff, frischer bezahlter Abtrag, beide tatsächlichen PNGs. Kein Ersatz für E109 Reifen-/Geländesichtprüfung. |
| `utility` (optional) | lokale reale Gasfreigabe, wirklich verdientes Geld, vier Bauten, Speicherladung, echte Leitung und Senke, beide PNGs. |

Alle Fälle erzwingen Exit 0, vollständig geleerte eigene Logstreams, tatsächliche fallbezogene Mechanik-Logmarker, keine erkannten panics/ERROR-/Shader-/DeviceLost-/Fixture-Fehler, PNG-Signatur/Abmessung/Inhalt/SHA. Fehlende, abgebrochene oder durch fremdes Spiel verhinderte Fälle bleiben explizit offen; kein Abschluss aus einem allein vorhandenen PNG. Nicht gestartete Fälle und abgebrochene Versuche werden protokolliert. Standardfälle verwenden 720 Renderupdates, E109-Maschinen/Utility den vorhandenen 6000-Frame-Fallback mit eigener tatsächlicher Abschlussbedingung. Der Root-Koordinator liest die tatsächlichen Bilder separat, wenn volle Auflösung/visuelle Abnahme erforderlich ist.

`batch_wall_s` ist die tatsächliche Wandzeit des gesamten Laufs, `duration_s` je Versuch ist Laufwandzeit **inklusive konkurrierender Last**, kein isolierter FPS-/CPU-/GPU-Latenzvergleich. Nicht die Summe paralleler Einzelzeiten als sequentielle Basis verwenden; gleiche Fallmenge zweimal mit `-Parallel 1` und `-Parallel 2`, unveränderte Hardware/Build und keine fremden Prozesse, tatsächliche Batch-Walltime und beobachtete Peak-Belegung vergleichen. Der Lauf ist technisch schneller oder langsamer, sagt allein nichts über Spielqualität. VRAM/RAM-Spitzen sind **beobachtete Stichproben**; keine Behauptung vollständiger GPU-Auslastung oder Vergleich mit 720p. Keine Ticketabschlussfreigabe aus diesen Smoke-Läufen.

## Stand

`270ebf0`: PowerShell-Parser und isolierter synthetischer Parser-/Budget-Selbsttest erfolgreich, inklusive Dezimalzahlen mit echten Einheiten und fehlenden/fehlerhaften Szenenbedingungen. Keine Spiel-/GPU-Ausführung in dieser Vorbereitungsprüfung. Reale Pilotläufe und tatsächliche Ergebnisse werden durch den Hauptagenten separat protokolliert, nicht vorweggenommen.

### Tatsächlicher Pilot 16009ac (960×540)

[Originaler Ergebnisbericht und beide ungeänderten Screenshots](E112-parallel-smoke-16009ac/README.md): 27.12.2026, tatsächlich `scanner,grove` parallel mit 2 belegten Prozessen, beide Exit 0 / echte Mechanik und PNG-Maße bestätigt, Seed42 explizit bestätigt, kein Fehler und unveränderte eingefrorene Assets. Batch 16,55s; individuell 12,70s / 12,62s unter gemeinsamer Last. RTX 2070 SUPER Ausgang 2.109 MiB / höchste **beobachtete** Belegung 4.131 MiB, geringster beobachteter freier RAM 15.202 MiB. Kein Vergleich mit sequentiellem Baseline-Lauf (auf Nutzerwunsch bis zum Ende aufgeschoben), keine FPS-/Performanceoptimierungs- oder Vollauflösungs-Abnahme. Kein zusätzlicher GPU-Lauf durch den Dokumentationsagenten.
