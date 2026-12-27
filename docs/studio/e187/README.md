# E187 — Lokaler Playtestbericht

**Eigenständiger E191-Anschluss, ohne Registrierung in der produktiven Spiellogik.** Das Beispiel verwendet die vorhandenen Fira-Schriften, die echte E152-G-Klasse und E172-Sampler; keine externen Assets, kein zusätzliches Cargo-Paket, kein Netzwerk oder Zugriff auf echte Speicherstände.

## Bedienablauf

1. Der Bericht startet mit **keinen** ausgewählten Messwerten und ohne Bild. Build-Version, 40-stellige Commit-ID und typisierte Szenenbezeichnung sind die einzige automatisch enthaltene Zustandsbeschreibung. Schritte eingeben, ändern oder leeren.
2. Frame-, GPU-, Prozess-CPU/RAM- und Netzwerk-Messwerte unabhängig wählen. Nur einzeln freigegebene, begrenzte numerische E172-Felder stehen in der Vorschau; GPU = gemessene Rendergraph-Zeit, keine Auslastung. Demo-Netzdaten werden nicht exportiert; nicht verfügbare Messungen bleiben ausdrücklich `nicht verfügbar`.
3. Optional „Bild hinzufügen“, dann **separat** „Bild separat bestätigen“. Vor dieser zweiten Aktion wird keine Spielansicht aufgenommen. Bei unbekannter oder vertraulicher Ansicht ist die Funktion gesperrt. Ein genehmigtes Bild bleibt bis zum Export ausschließlich im Speicher und kann wieder entfernt werden.
4. „Bericht prüfen“, Vorschau kontrollieren und erst dann „Lokal speichern bestätigen“. Jede Änderung, neue Ansicht oder erneute Bearbeitung invalidiert die alte Abschlussfreigabe. „Entwurf verwerfen“ hinterlässt keinen Berichtsordner; vorher genehmigte Bilddaten werden freigegeben.
5. Das Ergebnis besteht aus `report.txt`, `report.html` und ausschließlich bei separat bestätigtem Bild `screenshot.png`. HTML verwendet eingebettetes CSS, ausschließlich lokale relative Bildreferenz und restriktive CSP; kein JavaScript, externe Fonts oder Bild-/Netz-Downloads. Ziel ist ein **neuer** lokaler Ordner; bestehende Ziele werden nicht überschrieben. Staging + same-parent Rename; gewöhnliche Schreibfehler lassen kein fertiges Teilpaket zurück.

## Datenvertrag und Grenzen

- `src/studio/report/data.rs`: `BuildId`, `Scene`, `NumericMetrics`, `ReportSession`, `ViewStamp`, `ImageState`, `CaptureTicket`, `export_local`. Keine generische Zustandsserialisierung, keine Log-Sammlung, keine Adress-/Einladungs-/Kontofelder oder Dateien aus Saves; keine Netzwerk- oder Upload-Funktion.
- `src/studio/report/mod.rs`: `selected_numeric_snapshot(&MetricsSnapshot)` ist eine explizite Feldliste für E172. Nicht der vollständige Snapshot, keine Zeitreihen, IDs, Adressen oder Netzwerkobjekte.
- `src/studio/report/ui.rs`: `ReportPanel`, `ReportUiPlugin`, Bevy UI Widgets (Aktivierung/Tab, Tastatureingabe/Scroll) und Lunex-Fenstergrenzen; `Screenshot::image` ausschließlich für den vom Host mitgegebenen isolierten Render-Target. Kein Screenshot des Desktop oder der primären Game-UI zur Berichtsaufnahme. Die native Beispiel-Automation macht getrennt ausschließlich in der benignen Probe consent/preview-Prüfbilder der sicheren UI.
- `SafeSteps` prüft ganze Zeilen auf offenkundige Pfade, Einladungscodes, Adressen, URLs, Tokens, private Marker sowie passende Code-/Tokenmuster und ersetzt sie vor Darstellung oder Export durch eine neutrale Zeile. Begrenzung auf sechs Zeilen mit je 150 Zeichen. **Keine universelle Geheimniserkennung:** willkürliche unmarkierte Prosa kann nicht sicher semantisch klassifiziert werden. Der Host darf keine privaten Rohdaten automatisch als Schritte einsetzen; menschliche Sichtprüfung und explizite Freigabe bleiben nötig.
- Initiale Ansicht `Unknown` = fail closed. Der Adapter muss `CertifiedIsolated` nur nach tatsächlicher Klassifizierung setzen: keine sichtbaren Einladungs-/Verbindungscodes, Privatdaten oder vertraulichen Overlays, auch nicht im bereitgestellten Offscreen-Target. Bei `Sensitive`/`Unknown` und bei geändertem View-Epoch werden Screenshot-Consent, laufender Capture-Ticket und bereits genehmigte Vorschau ungültig. Auch der asynchrone GPU-Rückruf wird erneut geprüft. Kein OCR-/Pixel-Klassifikator und kein Ersatz für die Host-Klassifizierung. Der Offscreen-Target darf selbst während eines Pending-Captures nie vertrauliche Pixel erhalten.
- Zielordner außerhalb des Spielerprofilpfads, absolut und lokal, weder UNC/Netzlaufwerk noch Reparse-/Symlink-Pfad. Keine fremden Dateien überschreiben. Der Host ist zuständig für einen bewusst lokal ausgewählten, nicht automatisch mit einem Cloudservice synchronisierten Ordner. Keine Produktionseinstellungen werden geschrieben. Normale Prozess-/Schreibfehler werden behandelt; kein Schutzversprechen gegen einen böswilligen lokalen Administrator, der parallel Dateien austauscht.

## E191-Handoff

`ReportSession::new(BuildId::new(version, commit)?, Scene::…, selected_numeric_snapshot(snapshot))`; `commands.insert_resource(ReportPanel::new(session, approved_new_local_dest, isolated_target_option, ui_camera)); app.add_plugins(ReportUiPlugin)` in einer bewusst geöffneten Reportansicht. Build-ID aus E171 und stabilen Szenenwert aus der Kernlogik geben. `ReportPanel::replace_steps`, `replace_metrics` und `set_view` sind die Host-Eingänge; die Metrics-Snapshot-Werte beim Öffnen bewusst einfrieren, statt die Freigabe laufend zu invalidieren. Der Host setzt den View-Status in einem System **vor** `ReportUiPlugin`-Eingabe/Redraw und entzieht Zertifizierung **vor** dem Rendern sensibler Ansichten; E191 muss alle echten Code-/Einladungs-/Profilansichten konkret zuordnen. Ist kein zweifelsfrei isolierter Target verfügbar, `None` belassen. Host kümmert sich um Öffnen/Schließen des Panels und die eingegrenzte lokale Zielwahl; diese Beispiele verändern `main.rs` und die Spiellogik nicht.

## Reproduzierbare Probe

Im E187-Arbeitsverzeichnis (Windows, bestehende `assets/`):

```powershell
$env:CARGO_TARGET_DIR = 'C:\dev\eisplanet-graphics-target'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_INCREMENTAL = '0'
cargo rustc --locked --offline --example studio_e187 -j4 -- --cfg eisplanet_e187_audit
rustc --edition 2024 --test src/studio/report/data.rs -o "$env:TEMP\e187-tests.exe"
& "$env:TEMP\e187-tests.exe"
$base = 'C:\dev\eisplanet-studio-report-proof'
$commit = git rev-parse HEAD
$exe = Join-Path $base 'e187-audit.exe'
New-Item -ItemType Directory -Force $base | Out-Null
Copy-Item "$env:CARGO_TARGET_DIR\debug\examples\studio_e187.exe" $exe
$cases = @(@('benign','R2 Benign 720','853x480'),@('benign','R2 Benign UW','1680x720'),@('sensitive','R2 Sensitive','853x480'),@('unknown','R2 Unknown','853x480'),@('cancel','R2 Cancel','853x480'),@('stale','R2 Stale','853x480'))
foreach($case in $cases){
  $r = Join-Path $base $case[1]
  New-Item -ItemType Directory $r | Out-Null # frische Ordner, nie vorhandene überschreiben
  & $exe $case[0] (Join-Path $r 'Local Report') $r $commit $case[2] *> "$r\native.log"
  if($LASTEXITCODE -ne 0){ throw "E187 Probe fehlgeschlagen: $($case[1])" }
}
python tools/studio/report/verify_e187.py $base R2 $exe
```

Die angegebenen Fenstermaße sind **logische** Pixel für den Testmonitor mit 150% Windows-Skalierung und ergeben nativ 1280×720 bzw. 2520×1080; auf anderem DPI entsprechend anpassen. `interactive` öffnet dieselbe Ansicht ohne automatisierte Aktionen. Das native Beweisprogramm verwendet reale Widgets, KeyboardInput zum Editieren, E172-Sampler und eine gerenderte isolierte Szene statt nachgebauter Standbilder. Die manuell eingegebenen sensiblen Prüfwerte sind ausschließlich künstliche Fixtures.

## Abnahme und Belege

R1: alle sechs Datenschutz-/Export-Proben technisch erfolgreich; die tatsächliche 720p-Sichtprüfung entdeckte unsichtbaren Schritttext im Scrollfeld und überlaufende Consent-Karte, daher R2 (explizit breite Textzeilen im Scrollbereich, kompakte einzeilige Controls und verbesserte echte Bildkomposition). Keine Abnahme allein aus Build/Hash ableiten.

**R2 PASS, 2026-12-27.** Basis `57ec2905f47f4baf9ccdb1997b5e4f278360f689`; Beispiel inklusive Ticketänderungen, Entwicklungsbuild 8,74 s, `e187-r2.exe` SHA-256 `0fb2f8f1f077e09afbe7a22140b643c344abfff07b60f9bb02230fffe8023ec7`. Native Vulkan-RTX-5080-Zielszene, echte G-Klasse mit Materialien, sichtbarer Karosserie, Cockpit und Kontaktschatten. Die systemweite Vulkan-Warnung zur nicht installierten Epic-Overlay-JSON war bereits vorhanden und blockierte keine Probe; keine Fehler beim Laden von Modell oder Schriften. Die CPU-/GPU-Messwerte hier sind echte isolierte Probenwerte, **kein** Hardware-Performance-Benchmark für das Hauptspiel.

| Native Probe | Capture-Anfragen / angenommen | Bericht | Ergebnis |
|---|---:|---|---|
| Benign 720p | 1 / 1 | HTML, TXT, PNG | sichtbar bearbeitet, separate Bildfreigabe, finale Bestätigung |
| Benign Ultrawide | 1 / 1 | HTML, TXT, PNG | identischer Ablauf, native 2520×1080 |
| Sensitive (künstliche Einladung, Pfad, Token) | 0 / 0 | HTML, TXT | drei ganze Zeilen entfernt; Rückruf gar nicht angefragt |
| Unknown | 0 / 0 | HTML, TXT | fehlende Zertifizierung blockiert Bild |
| Cancel (zuvor freigegebenes Bild) | 1 / 1 | **kein Paket** | Entwurf und Bild verworfen |
| Stale (nach genehmigter Aufnahme sensible Ansicht) | 1 / 1 | HTML, TXT | Bild vor Export widerrufen, nicht enthalten |

- **8/8 Rust-Einzeltests**: Datenvalidierung/HTML-Escaping, nur ausgewählte Messwerte, Redaktionsfilter, getrennte Consent-Tickets/Epoch, Review-Version, Export-Readback und Schutz bestehender Ziele, Schreibfehler-Rollback, Verwerfen/stale Plan.
- **6/6 nativer Offline-Readback** durch `verify_e187.py`. Reale UTF-8-Berichte erneut lokal eingelesen und HTML mit Standardbibliotheks-Parser geprüft: nur freigegebene Frame+GPU-Felder, drei redigierte synthetische Zeilen, keine Rohcodes/Pfade/Tokens, keine externen Quellen/aktiven Tags, CSP vorhanden. Exakt vorgesehene Dateien, zugehörige lokale Bildreferenz und PNG-Maße; Abbruch ohne Ordner/Staging. [Native Mess-/Datei-Hashes](proof/native-readback.json).
- **Sichtabnahme** (Belege aus nativen Screenshots ohne Bildretusche; verlustfrei WebP, jedes RGB-Pixel mit Original verglichen): [720p separate Bildfreigabe](proof/720p-consent.webp), [720p finale Berichtsvorschau](proof/720p-preview.webp), [Ultrawide separate Freigabe](proof/ultrawide-consent.webp), [Ultrawide Vorschau](proof/ultrawide-preview.webp). In beiden Größen lesbare eingegebene Schritte, vollständige ausgewählte Messwerte und Schaltflächen, kein Kartenüberlauf, echte klare Bildvorschau. Das freigegebene Foto ist eine **isolierte native 800×450-Bevy-Spielszene**, nicht ein Desktop/UI-Screenshot. Keine Screenshot-Belege aus gesperrten Ansichten angefertigt.
- **Tatsächlich erzeugte Offline-Pakete**: [benign HTML](proof/benign/report.html), [benign TXT](proof/benign/report.txt) samt [genehmigtem Bild](proof/benign/screenshot.png); [geschützter Fall HTML](proof/sensitive/report.html) und [TXT](proof/sensitive/report.txt), bewusst ohne Bild. Diese Dateien sind unveränderte native Ausgabe, ausschließlich aus synthetischen Testdaten und geprüfter isolierter Spielszene.

Der E191-Adapter und echte Host-/Gast-Playtests bleiben beim Kernteam; die unabhängige E187-Probe hat keinen realen Spielstand, Einladungscode oder echten Benutzer-/Kontoinhalt gelesen oder angezeigt. Kein persönliches Freigabewarten. Kein Soundauftrag in diesem Reportmodul.
