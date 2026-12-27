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
