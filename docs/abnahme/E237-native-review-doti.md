# E237 – Native Navigationsprüfung / Anschluss bestehender Reviews

## Prüfgegenstand und Status

Diese Änderung ergänzt ausschließlich die existierenden Review-Treiber, nicht die Menülogik, das Speichern, den Netzwerktransport oder eine zweite Oberfläche. Basis ist `2949dc2` mit dem E237-Menüdelta `7a35835`. Die Produktaktion aus `src/ui/session.rs` bleibt maßgeblich; die neuen Prüftreiber suchen reale, berechnete und sichtbare WidgetKeys und lösen native KeyboardInput-Events aus. Die alten E191-Paar- und übrigen Reviewpfade bleiben erhalten.

- E191-Paar: Home → Koop → Hostliste → Port (0) → neue Welt → echtes Starten; Gast Home → Koop → Einladung, anschließend bisheriger echter Reconnect bei offenem Einstellungsentwurf. Weiterhin 1 Host- und 6 Gastbilder, keine Aufnahme nichtleerer Einladungsfelder und kein abgespeichertes normales Profil. Ein isoliertes Testprofil darf keine benannten Spielstände hinterlassen.
- E191 lokal: dieselben ursprünglichen optischen Grenzwerte; aktuelles zentriertes Home mit echten Solo-/Koop-/Einstellungen-Buttons. Wegen tatsächlicher Kategorienreihenfolge sind Grafik und Sprache nicht künstlich nebeneinander angeordnet: zwei unabhängige native Aufnahmen mit exakt aktivem jeweiligem Einstellungswidget. `-CozyHomeCapture` verlangt nun 5 erste und 3 Neustartaufnahmen statt alter 4/2; ohne diese Option bleibt die alte Regel. Die früheren kalibrierten und negativen Bildtests werden nicht ersetzt.
- E198, E134, Homebase, FirstMinute sowie ungültiger Join: dieselbe Route auswählen und jeweils auf tatsächlich vorhandene neue Widgets warten, Altpfad nur wenn der alte echte WidgetKey existiert. Keine Dummybuttons oder direkten Sessionstarts zum Umgehen des Menüs.

**Noch kein nativer Run oder Cargo-Test in diesem Worktree**: gemäß zentraler Testkoordination keine weiteren GPU-/Cargo-Prozesse starten. Lokale Syntax-/Diffprüfung unten; der neue Nachweis muss auf dem integrierten sauber gebauten Binary stattfinden. Es handelt sich nicht um vollständige E33-/E191-/E237-Abnahme: physischer Gamepad-/Maus-Test, ein zweiter Rechner, normales offiziell berechtigtes Kampagnenprofil, vollständige Freeplay-Konfiguration/Creation sowie alle produktiven HUD-Gates bleiben separat. Die lokale Preview verwendet absichtlich einen isolierten Sandbox-Modus und keine Steam-Berechtigung.

## Neuer isolierter E237-Nativnachweis

Ein einziger echter lokaler Prozess zeigt 11 reale Zustände, einschließlich echtes Speichern und Wiederladen. Für `1280x720` und `2560x1080`, Deutsch/Englisch, wird jeweils ein neues markiertes Verzeichnis verwendet. Jeder Zustand muss die tatsächlich berechneten Glyphen/Clips, echten Aktions-WidgetKeys, aktive Kamera und lokal lesbare Pixel erfüllen. Kein Blind-Screenshot, keine View-Model-Nachbildung, keine erfundenen Weltmetadaten. Bei falschem Login/Netzstatus, unerwarteten Savepfaden/Prefänderungen, fehlenden Screenshots, unerwarteten Netzwerkaktionen oder Zeitgrenze wird nicht bestanden.

1. `01-home.png`: Startfokus Solo, echtes TAB auf Koop und ENTER.
2. `02-coop.png`: tatsächliche Host-/Join-Verzweigung; ESC eine Ebene zurück, Fokus wieder Koop.
3. `03-empty-worlds.png`: leere echte Weltenliste, keine behauptete Wiederaufnahme.
4. `04-create.png`: echter Seed-Eingabeweg, `42` bleibt als gewählter Seed.
5. `05-freeplay-editor.png`: echter modaler Editor, kein aktiver Create-Button dahinter; ESC zurück, ursprünglicher Fokus und Seed erhalten.
6. `06-pause.png`: echte laufende Volumenwelt mit isoliertem ModeRecord, Pause; tatsächliches Speichern über asynchronen Save-Worker; überprüfter benannter Slot.
7. `07-selected-world.png`: zurück zum Home, tatsächliche Solo-Weltenliste/Slotwahl, Laden desselben WorldId/Seed bei höherer SnapshotEpoch; Dateibytes bleiben identisch.
8. `08-settings-graphics.png`: echte Kategorien, Grafikregel sichtbar.
9. `09-settings-language.png`: tatsächlicher Sprachregel-Fokus via Scrollen zu nativen Widgets; ESC nur eine Ebene, Fokus zurück auf Einstellungen in Pause.
10. `10-host-worlds.png`: derselbe echte benannte Save im Hostzweig, keine Netzwerkverbindung gestartet.
11. `11-empty-join.png`: leere Einladungsform, Join deaktiviert. Danach ungültige reale Eingabe, ENTER und geprüftes Überspringen der deaktivierten Aktion per TAB; keine nichtleeren Einladungsfelder aufgenommen, keine externe Verbindung. Zweimal ESC → Home, tatsächliche Settings öffnen und per ESC schließen, Fokus zurück, keine Hintergrundaktion.

`navigation.ok` ist erst nach allen 11 Aufnahmen und erfolgreichem Rückweg verfügbar. `navigation.fail` dokumentiert den erreichten Stage bei Fehler; fehlende/quasi-leere Receipt ist kein Nachweis. Die originalen Prefs bleiben bytegleich. Die nach Prüfung gerahmte Dateiliste soll weiterhin exakt einen geprüften **isolierten** Slot enthalten. Kein Dateizugriff auf tatsächliche Nutzersaves.

### Windows-Beispiel (nur zentral ausführen; vorhandenes sauberes Release-Binary verwenden)

```powershell
# PowerShell 7; Repository-Root der exakt gebauten Ausgabe / Assets.
$repo = (Get-Location).Path
$commit = (git rev-parse HEAD).Trim()
$exe = 'C:\absolute\path\to\clean-built\eisplanet.exe'
# Vor dem Start SHA256 und übereinstimmenden Build-Commit protokollieren.
Get-FileHash -LiteralPath $exe -Algorithm SHA256
. (Join-Path $repo 'tools/test_world.ps1')
$root = Join-Path 'C:\dev\eisplanet-graphics-target' ('e237-native-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $root -ErrorAction Stop | Out-Null
New-EisplanetTestWorld -Root $root -Kind review
$profile = Join-Path $root 'profile'
$proof = Join-Path $root 'proof'
New-Item -ItemType Directory -Path (Join-Path $profile 'Eisplanet'),$proof -ErrorAction Stop | Out-Null
# Deutsch; für Englisch genau: "master = 0.0`nlanguage = `"en`""
[IO.File]::WriteAllText((Join-Path $profile 'Eisplanet/einstellungen.toml'), 'master = 0.0', [Text.UTF8Encoding]::new($false))
$envs = @{
    LOCALAPPDATA=$profile; APPDATA=$profile; XDG_DATA_HOME=$profile;
    EISPLANET_TEST_WORLD=$root; EISPLANET_VOLUME='1';
    EISPLANET_REVIEW_E237_NAVIGATION='1'; EISPLANET_REVIEW_E237_COMMIT=$commit;
    EISPLANET_REVIEW_SIZE='1280x720'
}
# Nicht das globale Terminalprofil ändern; isolierte native Child-Umgebung.
$psi = [Diagnostics.ProcessStartInfo]::new()
$psi.FileName=$exe; $psi.WorkingDirectory=$repo; $psi.UseShellExecute=$false; $psi.CreateNoWindow=$true
foreach($k in @($psi.Environment.Keys)) { if($k -match '^(EISPLANET_|LUNEX_)') { [void]$psi.Environment.Remove($k) } }
foreach($k in $envs.Keys){$psi.Environment[$k]=$envs[$k]}
$process = [Diagnostics.Process]::Start($psi)
if(!$process.WaitForExit(390000)){throw 'E237 native review did not exit within its bounded deadline.'}
if($process.ExitCode -ne 0){throw "E237 native review exit $($process.ExitCode)"}
Get-Content -LiteralPath (Join-Path $proof 'navigation.ok')
Get-ChildItem -LiteralPath $proof -File | Select-Object Name,Length
```

Für einen wiederholten Run immer neuen Root verwenden. Das bestehende Paar-Script `tools/review_e191_pair.ps1` mit genau diesem Commit und das bestehende lokale Script `tools/review_e191_local.ps1 -CozyHomeCapture` bleiben zusätzliche (nicht ersetzte) Gates. Das lokale GPU-Raster muss gezielt an den beschriebenen Screenshots visuell geprüft werden; der neue Receipt ist kein Ersatz für ästhetische oder physische Beurteilung.

## CPU-Vorschlag für zentralen Suite-Lauf

- `cargo test --lib --bins e237_` (bestehende Seiten-/Metadata-, neue Real-Widget-Route- und gesplittete Settings-Spezifikationstests).
- Vorhandene E191-Review-/Pixel-Negativtests unverändert mitlaufen lassen.
- Kein alter Screenshot wird als neue Abnahme ausgegeben. Keine Event- oder Pacing-Metrik außerhalb echter produktiver Route verwendet.

## Tatsächlicher R27-Nativlauf (27.12.2026)

- Source `6187aa18f8476e138565facb86193a99aad7625d`, SHA256 `94838ECBFD9392A122EBB587BFE2DDF2EDFEA35B98CA7EE5B80E950F6B58FDD3`, 894 CPU-Tests grün / 0 Fehler / 13 ignoriert. Normaler Spielbuild erfolgreich.
- Isolierter Review `C:/dev/eisplanet-graphics-target/e237-native-6187aa18-r27b/proof`, Deutsch 1280×720, Prozess exit 0, `navigation.ok`: 11 tatsächlich gerenderte Screenshots; echte Tab-/Zurück-Fokuswege, Editor-Abbruch, namentlicher Sandbox-Slot gespeichert und geladen, gesperrter Modus, Einstellungen, Host-/Join-Wege und inert übersprungener leerer Join bestätigt; keine externe Verbindung. Erster Lauf mit zu kurzer Commit-ID wurde korrekt verweigert und ist kein Nachweis.
- Visuell einzeln angesehen. Home, Coop, Weltenliste, Pause, Optionen/Sprachseite, leere Einladung lesen sich klar im eigenen Cozy-Stil. **Noch nicht abgenommen:** Screenshot 05 zeigt weißen Atlasbereich während der Vorschau und unharmonisch geschichtete Buch-/Editorflächen; Screenshot 04 Neuerstellung hat unteren Scrollrand sichtbar abgeschnitten. Targeted UI-Korrektur ist vergeben; keine technische oder ästhetische Gesamtabnahme behauptet. Englisch/Ultrawide, physischer Controller/Maus sowie tatsächlicher zweiter Rechner bleiben offen.

## R27 visuelle Fehleranalyse und Korrektur (Editor, Welterstellung)
Die tatsaechlichen R27-Aufnahmen 04-create.png und 05-freeplay-editor.png zeigten eine am unteren Buchrand abgeschnittene Welterstellung und eine weisse Atlasfläche in einem unpassend geschachtelten Feldbuch. Technische Ursache des Atlas-Fehlers: die beiden Default-ImageHandles adressierten dieselbe globale weisse Fallback-Textur. Beide Atlas-Layer erhalten nun unabhaengige, eigene, wiederverwendbare ImageHandles; die echte generierte RGBA-Textur wird mit nearest sampling auf die markierte 2:1-Atlasfläche gelegt. Der globale Bevy-Fallback bleibt unveraendert. Das Editor-Feldbuch nutzt denselben echten handgezeichneten Cover-Asset und Nine-Slice-Rand wie das breite Cozy-Settings-Buch, transparent ausserhalb des Covers, mit stabiler Breitenbegrenzung, einem echten scrollbaren Regelinhalt und fester Aktionszeile. Bestehende Regeln, Suche, Presets, native Fokus- und Back-Identitaeten bleiben erhalten; logischer Scrollstand bleibt bei gleichbleibendem Editorzustand erhalten. Die Welterstellung hat ein responsives breites Buch (2 Karten nebeneinander am 720p-Desktop, eine bei kleiner logischer Breite) mit festem Back-Button ausserhalb des scrollbaren Inhalts.
Neue CPU-Regression e158_owned_atlas_layers_never_mutate_shared_default_white_image prueft exakte Bytes beider aus dem echten Generator erstellten Texturen, unterschiedliche eigene Handles und unveraenderten Default; e237_rendered_atlas_gate_rejects_white_or_wrong_texture prueft die Pixelerkennung. Der native E237-Driver akzeptiert Bild 05 erst wenn der originale aktuell generierte Atlas-Assetstand, ein tatsaechlich sichtbarer, nicht abgeschnittener Atlas-Node und die aus realer ScreenshotCaptured-Ausgabe abgetasteten Generatorfarbwerte zusammen nachweisbar sind. Weisse Platzhalter werden explizit abgewiesen. Bild 04 fordert zusaetzlich die sichtbaren Freeplay-/Sandbox- und festen Back-Aktionen. Keine GPU-Aufnahme in diesem Worktree; zentraler R28/R29-Nativnachweis und echte Betrachtung weiterhin erforderlich.

## Einstellungen: fester Kategorienindex statt Suchen im langen Scrollformular
R27 08-settings-graphics.png / 09-settings-language.png zeigen bereits das passende Cozy-Artwork und feste Abbrechen/Uebernehmen-Aktionen, aber die Audio-, Steuerungs-, Sprach-, Komfort- und Cockpitoptionen sind ohne langes Scrollen nicht auffindbar. Der neue durchgaengig sichtbare Index bietet die sechs tatsaechlichen Category::ALL-Gruppen kompakt in DE/EN, einschliesslich aller acht E134-Cockpitparameter. Native Activate/Enter springt anhand des echten berechneten Abschnitts im vorhandenen ScrollArea und gibt im folgenden Frame Fokus an dessen ersten wirklichen Wertknopf; Scrollrad/Tab/Controller halten den sichtbaren aktiven Abschnitt mit amberfarbener Buchmarke und eigenem Punkt aktuell. Keine neue Options-Transaktion, kein Spiegelkatalog, keine neuen Belegungen, keine Aenderung der gespeicherten Werte, Audio-Vorschau, Zurueck-/Apply-/Controller-Rebind-Semantik; der Sprung ist sofort, auch bei reduzierter Bewegung. Unabhaengige alte Action-IDs bleiben fuer bestehende Reviewrouten und Tests erhalten. Alte Save-Statusmeldungen belegen nicht mehr den Einstellungsfooter.
CPU-Regression e237_settings_category_native_scroll_and_focus_preserve_draft benutzt die echten nativen Activate- und Fokusfunktionen, kontrollierte virtuelle Layoutkoordinaten fuer den Sprung, alle sechs zugelassenen Tabaktionen, den sichtbaren Auswahlpunkt und unveraenderte Preview-/Cancel-Transaktion. E191 Vollkatalog-Test erwartet sechs zusaetzliche native Navigationselemente, saemtliche 31 vorhandenen Werte und sechs Sound-Previews weiterhin exakt. E237 native neue Screens verlangen alle sechs Kategorieaktionen sichtbar; 09 Language wird ueber echten Kategoriebutton/Enter erreicht statt programmatisch verborgenes Language+ zu fokussieren. Native 720p DE/EN und weitere Aufloesungen muessen zentral erneut angesehen werden. Kein GPU-Lauf in diesem Worktree.

## Tatsächlicher R30b-Nativlauf (27.12.2026)
Build `1c8cd1390d2d45fefdfe366cf0a5c17ec6edea20`, SHA256 `EC2C67AF1712169B01493BE75832F78BBB23424124907045F6947102541DB7FA`, isolierter Ordner `C:/dev/eisplanet-graphics-target/e237-native-1c8cd139-r30b/proof`. Exit 0, `navigation.ok` bestätigt 11/11 reale DE-720p-Screenshots und die gleichen tatsächlichen semantischen Aktionen. `04-create.png` zeigt alle drei Moduskarten und festen Zurück-Button; `05-freeplay-editor.png` zeigt die echte farbige Weltatlas-Textur im passenden Cozy-Cover, kein Weißplatzhalter oder doppelt verschachteltes Buch. Beide tatsächlich visuell geprüft, deutliche Verbesserung. Horizontale/vertikale Scrollbereiche bleiben funktionsfähig, alle Fenstergrößen/EN und die neue sechs-Tab-Settings-Fassung separat nachweisen; E237 nicht pauschal erledigt. R30b Full CPU hatte drei isoliert angegangene Regressionen, daher noch kein Main-Stand.

## R31 echte native Nachprüfung: Sprachnavigation und EN-Startprofil
R31 (26d135d3): 08-settings-graphics.png zeigt tatsächlich alle sechs neuen Kategorien, eindeutigen Grafik-Auswahlpunkt und feste drei Fußaktionen. DE 1280x720 hat Stufe 201 jedoch nach 90 s ohne akzeptiertes Bild 09 abgebrochen. Die alte Stufe protokollierte keine Einzelbedingung; die exakte Ursache dieses einen Laufs ist deshalb nicht aus dem Log beweisbar. Ein konkreter Quellcodefehler wurde unabhängig gefunden: der geforderte ScrollPosition-Wert ist nicht zwingend der tatsächlich bereits vom Bevy-Layout angewandte Scrollzustand. Die Berechnung verwendet jetzt ComputedNode.scroll_position (physisch aufgelöst), wartet auf die tatsächliche nächste Layoutposition und übergibt erst dann den Fokus. Der CPU-Regressionstest prüft ausdrücklich zweimal unveränderte Layoutgeometrie ohne vorzeitige Fokusübergabe und erst anschließend die berechnete neue Position. Die native Stufe 201 verlangt weiterhin den echten Kategorie-Enter, tatsächliche Ziel-Fokusübertragung, sichtbaren Zielknopf und echten Pixelnachweis; ein bedingungswechselnder Diagnose-Log macht Tab-Sichtbarkeit, Auswahl, Fokus, Ziel-Sichtbarkeit, Textwitness und tatsächliche/ausstehende Geometrie getrennt nachvollziehbar.
EN-Ultrawide R31 wurde bereits im E234-Bootstrap abgewiesen, weil normale neue Testprofile ausschließlich die Stummschaltungs-Vorgabe zulassen. Der exakt definierte E237-Review-Einzelfall akzeptiert jetzt ausschließlich die zwei fest vorgegebenen Zeilen master = 0.0 und language = "en": echte markierte Review-Welt, E237-Flag, exakter kompilierten Commit, zulässige Auflösung, Volume, keine weiteren EISPLANET-/LUNEX-Flags, exakte lokale Profilwurzeln und kein gewöhnlicher Spielstart. Alle bestehenden Pfad-/Hardlink-/Claim-/reguläre-Datei-/frische-Spielstand-Gates bleiben bestehen. Der zusätzliche CPU-Negativtest prüft denselben echten Bootstrappfad gegen generisches Profil, andere Sprache, extra Wert, falsche Lautstärke, andere Bytes, falschen Commit, weiteres Reviewflag und Sandbox. Erneute native DE/EN-Abnahme bleibt erforderlich; kein neuer GPU-Lauf in diesem Worktree.
