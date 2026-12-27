# E191 – produktive Build-ID, lokale Bedienung und Berichtsanbindung

## Geprüfter Übergabestand

`4340938` enthält das vom Grafikteam **abgenommene E190**, nicht die Integration in das produktive Spiel. Die verbindliche Schnittstellenmatrix liegt in [E190-Übergabe](../studio/uebergabe.md). Der [native E190-ZIP-Beleg](../studio/e190/package.md) ist eine reale Solo-Version ohne produktive Studio-Registrierung und enthält absichtlich **null Studio-Assets**. Er kann weder das E191-Paket noch echte E191-Host/Gast-, Grafik-, Sprach- oder Fotoabnahme ersetzen.

## Produktionsadapter und Datenhoheit

- `build.rs` ermittelt den tatsächlich kompilierten Git-Quellstand, verfolgt Worktree-HEAD, Index, Ref sowie Cargo/source/assets. Nur validierte 40/64-stellige Hex-ID; kein Laufzeitpfad, manuelles Umgebungs-Override oder Manifest-Spoof. Unsaubere Builds tragen `+dirty`, fehlende Git-Identität wird als unbekannt gezeigt und Bericht gesperrt. Das Hauptmenü zeigt Version + zwölf Zeichen der tatsächlichen Commit-ID; der lokale Bericht enthält die **vollständige** ID. Clean-Release-ID muss mit E171s Manifest-Commit übereinstimmen. `rustc --edition 2024 build.rs` isoliert tatsächlich geprüft: `4c6e914d63bab6c5d1cb99e96e0c15baa8fbc2b8`, `clean=yes`, 9 Invalidierungspfade; kein Cargo-/GPU-Test dieser Änderung allein.
- `src/playtest_report.rs` und bestehende `src/ui/session.rs`: Main-/Pause-Menü öffnen ausschließlich durch ausdrückliche Aktion den echten E187-Dialog. Das normale Menü verschwindet vollständig (auch der Host-Einladungsdialog/Adresse), E187 besitzt die Eingabe; keine neue Kamera, kein zweiter Spielzustand oder Save-Zugriff. Escape bei Textedit bearbeitet entsprechend E187; sonst verwirft den lokalen Entwurf. Nach Export/Discard, Spielzustands-, Kamera-, Verbindungs- oder Snapshotwechsel Modal aufräumen. Nur tatsächlich gemessene, frische, manuell ausgewählte E172-Zahlen; keine Demonstrations-Netzwerte, Adressen, Verbindungsdaten, Rohlogs oder Save-Dumps. Keine automatische Bildaufnahme: Produktivfenster bleiben **Sensitive** mit `target=None`. E183 Foto ist getrennt, nie eine automatische Freigabe für E187. Export nur nach E187s expliziter Prüfung/Bestätigung in neuem Berichtspfad neben, nicht in, den Spielfiles. Kein Dateischreibvorgang beim Öffnen, keine Übertragung. Die E187-Schritttext-Redaktion bleibt zusätzliche Hilfe, keine Garantie beliebiger persönlicher Textbereinigung; der Spieler prüft die Vorschau.
- Haupt-, Koop-, Pausen-, Bestätigungs- und Optionsmenüs verwenden dieselbe lokale Preferences-Sprache (DE/EN), keine zweite Übersetzungseinstellung. Bestehende lokalisierte Rückmeldungen/Backendfehler bleiben teilweise Originaltext, vollständige E120-Übersetzung und E187-Panel-Sprache sind separat offen. Grafikpreset Performance/Balanced/Quality, reduzierte Blitze, echte Visieroptionen, Tastaturpreset und Controller-Bewegung sind dieselben lokalen Preferences-Felder der E191-Präsentationsadapter. Bestehendes Apply/Cancel/Neustart-Prinzip (keine neue Datei). Kein behauptetes Voll-Remapping oder riskantes Bildschirmmodus-Vorschau-Backend, kein E181-Controller-Urteil ohne echte Probe.
- Root registriert genau einmal `mod studio; mod playtest_report;` und `PlaytestReportPlugin` nach dem vorhandenen `StudioPlugin` und `MenuPlugin`; keine StudioDemo-, Probe- oder zweite Lunex-/Gameplay-Registrierung. `StudioInputs.build_id` wird beim Start gesetzt; andere Adapter dürfen nur ihre eigenen Felder aktualisieren.

## Lokales Release-Paket: konkrete Übernahmegrenze

E171 `tools/studio/build/Package-Library.ps1::Get-AssetPlan` verwirft heute bewusst **alle** `assets/studio/` (Quelle E190). Deshalb ist ein unverändert damit erzeugtes E191-ZIP kein korrektes produktives E191-Paket. Die geschützte Studio-Datei ist für die Kernteam-Arbeit unverändert. Kein zweiter kompletter Packer, keine nachträgliche ZIP-Ummutation, keine breite Studio-Kopie. Stattdessen `tools/e191_runtime_assets.json` als exakte Erweiterung des kanonischen Plans **vor** dessen Staging/Hashing/Manifest/ZIP:

| Eingebundener Pfad | Laufzeitdateien | Herkunft/Begrenzung |
|---|---|---|
| E169 Sky | `sky.wesl`, README | Originalshader, [E169](../studio/e169/README.md). |
| E176 Wetter | `precip.wesl`, README | Originalshader, [E176](../studio/e176/README.md). |
| E177 Visier | `steam.png`, `frost_edge.png`, `frost_corner_ne.png` | Projekteneigener deterministischer Generator unter Projektlizenz; [Herkunft E177](../studio/e177/README.md#originale-assets), kein `burner_reference.png` aus der Probe. |
| E179 Metallfunken | `spark.wesl`, README | Originalshader, [E179](../studio/e179/README.md). |
| E180 Ambiente, **nur wenn Mixeradapter live aktiv** | vier konkrete WAV, `CREDITS.md`, `manifest.json` | vollständig originale nichtmusikalische Spiel-SFX CC0, bestehende E110-Quellen mit Herkunft im Credits-Text; keine Demo-Loops oder zusätzliche Engine. |
| E172/E187 Bericht | bereits vorhandene Fira-Schriften | Kein neuer Studio-Assetpfad, keine privaten Berichte im ZIP. |

Die Studio-Basisplugins werden bei E191 einmal registriert und benötigen ihre Assetreferenzen selbst bei einer zunächst deaktivierten Darstellung. Nur tatsächlich zusätzlich integrierte Familien dürfen in die explizite Liste aufgenommen werden (z. B. E184 oder E185 erst nach nachgewiesener Nutzung). Alle artist source/preview/proof-Dateien, private Daten, Reports, Save, Logs und Demo-EXEs bleiben wie bei E171 draußen. E177 Herkunftstext muss im finalen Paket neben den vorhandenen Projekt-Credits/Notices erkennbar bleiben (keine fremde Lizenzbehauptung).

Read-only Ergänzung für den finalen Packer:

```powershell
python -B tools/verify_e191_package.py --self-test
python -B tools/verify_e191_package.py --plan --ambience
# Nach dem vorhandenen vollständigen E171 Verify-Playtest.ps1:
python -B tools/verify_e191_package.py --verify '<frisch entpacktes E191-Release>' --ambience
```

Weglassen von `--ambience` wenn E180 nicht wirklich registriert ist. Die Prüfung kontrolliert die **exakte** Studio-Dateimenge im E171-Manifest sowie tatsächliche Bytes/SHA; fehlende oder unerwartete Familien sind Fehler, kein Fallback. E171 weiterhin vollständige ZIP-/Manifest-/Pfad-/DLL-/Lizenz-/Update-/Rollback-Verifikation, diese Prüfung ist nur die neue E191-Extension. Die kanonische atomare Paketierung soll diesen Plan beim Staging konsumieren; bis zur tatsächlichen Ausführung, echten Build-ID-Anzeige aus entpacktem ZIP und Upgrade/Rollback bleibt die Produktionspaket-Abnahme offen. Kein Upload.

## Noch offen

- Integrierten Build mit E191-Adaptertests und nativen Menü-/720p-/Ultrawide-/EN/DE-Neustartprüfungen, tatsächlichem Report-Datensatz und lokalem Export/Discard durchführen. Sprach-/Input-/Grafik-/Foto-/Audioadapter live prüfen, keine Screenshots in E187 ohne separat zertifiziertes Target.
- E190-Prüfberichte sind nur Ausgangspunkt. Vorgeschriebene tatsächliche Host/Gast-/Wiedereintritts-/Sturm-/Spuren-/Foto-Szenen mit korrekt integrierten Studioadaptern, zwei Geräte soweit vorgegeben, keine doppelten Buchungen oder synchronisierten Kosmetikdaten. E191 bleibt offen bis alle technischen Pflichtnachweise belegt sind.

### Vorbereiteter nativer Zweiprozess-Test (noch nicht ausgeführt)

`tools/review_e191_local.ps1 -Executable '<matching frozen EXE>' -ExpectedSha '<vollständiger SHA256>' -ReviewRoot '<neuer e191-native-* Ordner>' -Size 1280x720` (optional zweite Wiederholung bei 1680×720, neuer Ordner). PowerShell-Syntaxprüfung bestanden; **kein Spielstart/kein Cargo** bei der Vorbereitung. Nur bei exklusivem GPU-Slot ausführen. Distinct `EISPLANET_E191_REVIEW=prepare|restart` wird vom bereits vorhandenen `PlaytestReportPlugin` aktiviert; keine gemeinsam genutzten E104/E110/E178-/Eis-/Review-Flags. Guard verlangt expliziten frischen Marker-Ordner, als Child-`LOCALAPPDATA`, frischen Proof-Ordner, keine CLI-Runde/anderen Review-Flags/Spielstände. Starter prüft unveränderten EXE-SHA, startet zwei eigene Prozesse nacheinander, bricht nur den eigenen Handle bei Timeout ab, kein Eingriff in fremdes Spiel oder globale Eingabe/Lautstärke. Nur Testprofil stumm.

1. Native DE-Hauptmenü-ID, realer Fokus und Enter-Events durch InputSystems, Einstellungen öffnen; Grafik/EN-Draft und Cancel → alte Ressourcen/Originaldatei unverändert. Zweite echte Änderung und Apply → EN/Balanced/Arrows und tatsächliche Controller-/Flash-Toggle-Werte in derselben Datei. Keine direkte Preferences-Injektion oder fiktive Bestätigung. Programmatischer semantischer Fokus ersetzt Mauszielfindung, keine behauptete physische Controller-/Mausprobe.
2. Tatsächlicher E187-Dialog zweimal aus Main-Menü betätigt. Erster Discard, kein Paket. Zweiter Edit mit harmloser ausschließlich als Test markierter Schrittfolge über echte native KeyboardInput-Events; Frame-Metrik über sichtbaren Schalter. Reportbild-Schalter **tatsächlich disabled**, keine Bildanforderung, Hauptmenü verdeckt/entfernt, kein Verbindungsdialog. Vor Review/Bestätigung kein Ordner. Ausschließlich reales ConfirmExport schreibt genau TXT/HTML; echte >0 Frames und genau die gewählte Frame-Zahlengruppe, keine Netzwerte/Bild, vollständiger Build-Hash, explizite Testschritte. Keine Raw-Log-/Fullsave-/Secret-Ausfuhr.
3. Zweite tatsächliche EXE-Ausführung mit demselben isolierten Testprofil: bereits gespeicherte EN/Balanced/Arrows/Toggles aus normalem Ladevorgang, sichtbare EN-Main-/Optionsbeschriftung. Normales Rückkehr-Menü. Starter vergleicht Datei-SHA von Einstellungen und beiden zuvor bestätigten Report-Dateien vor/nach Neustart. Alle sechs abgesonderten UI-Belegbilder sind echte Screenshots des frischen lokalen Menüs/harmlosen Testdialogs – **nicht** das Bild im privaten Bericht; kein Invite-/Netz-/persönliches UI. Proof-Marker `prepare.ok`/`restart.ok` enthalten nur begrenzte unpersönliche Prüfdaten; Fehler/Timeout kein Erfolg. Menschlicher Bildvergleich und echte E191-Koop-/Physik-/Audioabnahmen bleiben getrennt.
