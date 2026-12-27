# E236 – Gegenprüfung der 15 zusätzlichen Modellintegrationen

**Befund vor dem gemeinsamen nativen Lauf:** Auf den vier Integrations-Worktrees bestanden 4/4 frühe und 7/7 spätere Werkzeuge sowie 1/1 Transport- und 3/3 Arbeitsfahrzeuge die unabhängige CPU-Prüfung. Bei jedem der 45 Laufzeit-GLBs blieb der ursprüngliche Szenen-/Knoten-/Materialvertrag erhalten. Es wurden für diese Aussage weder der Renderer noch Cargo gestartet. Sie ist **kein Sichtnachweis**. Die älteren Bilder [aus E236](E236/) gelten nur für G-Klasse, Feuerstock und Feuerzeug.

**Gemeinsamer Gegenlauf auf `7f99403`** (Git-Stand vor und nach dem Durchlauf gleich): 18/18 Modelle, 54/54 LOD-Dateien, 678 Vergleiche der ursprünglichen lokalen und global zusammengesetzten Anker-/Gelenkmatrizen über alle drei Stufen, keine Abweichung. Der absichtlich nur verschobene Fahrzeug-Elternknoten ergab 19 erkannte Weltmatrix-Abweichungen bei unveränderter lokaler Seat_Driver-Matrix. Auch der Elternpfad-Wechsel bei gleicher Weltposition wurde erkannt; 8/8 bestehende Lint-Tests bestanden. Kein Render- oder Koop-Urteil.

## Wiederholen, ohne Spielstart

Aus dem integrierten Checkout (Python 3 + Git, offline):

~~~powershell
python -B tools/studio/e236_model_review.py --self-test
python -B tools/studio/e236_model_review.py --group all
python -B tools/studio/e236_model_review.py --json
python -B tools/studio/e236_model_review.py --cases
~~~

Die JSON-Ausgabe enthält Ursprungspfad und SHA-256, stabile Spiel-ID, tatsächliches Rust-Modul, vollständige Anker-/Gelenknamen, Pfade, SHA-256, Dreiecke und Primitive für jede Stufe. Die vier Fahrzeug-IDs heißen **cessna**, unimog, hovercraft, raumschiff; nur der Name der Kunstquelle zur Cessna lautet **buschflugzeug**. Referenz sind die Git-Blob-Inhalte aus **731124ef960f86c834d2dbadca7f16e6727b71d1**, nicht eine eventuell lokal abgeänderte Künstlerdatei. Keine Neu-Modellierung oder -Bemalung.

Die Prüfung liest das binäre GLB und zählt nur von Scene0 erreichbare Meshes und Primitive mit gültigem Material. Sie verlangt drei absteigende LODs, Dreiecksbudgets 45k/12k/3k (Fahrzeug) bzw. 15k/4k/1k (Werkzeug), unversehrte Szenen, Materialtabellen und Knoten samt Transformationen sowie explizite Pfadliterale im produktiven Rust-Modul. Zusätzlich vergleicht dieselbe E173/E174-Routine `compare_anchors` alle vollständigen Hierarchiepfade sowie lokalen und vom Szenenroot aus zusammengesetzten Weltmatrizen. Die reale Fahrzeug-Regression `--self-test` verschiebt allein einen Elternknoten um 12,5 cm bei unveränderter lokaler Sitzmatrix und prüft separat das Umhängen bei unveränderter Weltposition. Sie ergänzt, ersetzt aber nicht die echte Rust-Auswahl, den vorhandenen Geometrieexporter oder die Ingame-Abnahme. Die Standardprüfung auf Basis 922acf8 scheitert korrekt an allen 45 damals fehlenden Dateien. Positivkontrolle der drei ursprünglichen Modelle: 3/3 bestanden, u. a. exakt 44.955 / 11.947 / 2.832 Dreiecke für den Geländewagen.

## Minimaler tatsächlicher Spielnachweis (nur koordinierter GPU-Platz)

Die vorhandene Review-Routine in **src/review_ui.rs** startet den echten Solo-Pfad, löst den Kauf über die bestehende Spiellogik aus und zeigt die tatsächlich gewählte Figur/Ausrüstung. Pro Start kann sie nur **einen** Fall festlegen. Ein Build mit identischem Assetpaket reicht; sichere Untergrenze für einen primären Spielshot aller neuen Modelle sind 15 kurze serielle Aufnahmen. Wenn bereits zu genau diesem Build, Assetzustand und Szenario passende Belege vorliegen, wiederverwenden. Vorher-Bilder mit alter ausführbarer Datei **und deren eigenen passenden Assets**, gleicher Kamera/Seed/Frame; keinen Bildvergleich mit uneinheitlichen Einstellungen ausgeben.

Beispiel für **PowerShell 7 auf Windows** im integrierten Checkout. Einzige externe Eingaben: absoluter Pfad zum eingefrorenen Spiel mit danebenliegendem assets/-Verzeichnis sowie dessen beim Build protokollierter SHA-256. Das Beispiel nimmt keine Spielsaves mit, startet niemals Benchmark, Editor, Netzwerk oder fremde Prozesse. Kein Produktionsspiel überschreiben. Nur der jeweils eigens gestartete Prozess erhält die isolierte Umgebung. Ein Prozessfehler bricht ab; vor Neulauf Ursachen klären statt einen möglicherweise defekten Shot zu akzeptieren.

~~~powershell
# Zuvor EXE und Hash aus der Build-Übergabe setzen:
# $exe = 'C:\...\eisplanet.exe'; $expected = '<64 Hexzeichen des verifizierten Builds>'
$ErrorActionPreference = 'Stop'
if (!$IsWindows -or !$exe -or $expected -notmatch '^[a-fA-F0-9]{64}$') { throw 'Eingefrorene Windows-EXE und Build-Hash erforderlich.' }
$exe = (Resolve-Path -LiteralPath $exe).Path
if ((Get-FileHash -LiteralPath $exe).Hash -ne $expected) { throw 'Falsche EXE.' }
$game = Split-Path -Parent $exe
$frozen = Join-Path $game 'assets'
python -B tools/studio/e236_model_review.py --group new --frozen-assets $frozen
if ($LASTEXITCODE) { throw 'Fehlende Modelle oder nicht passender Assetstand.' }
$cases = @(python -B tools/studio/e236_model_review.py --cases)
if ($LASTEXITCODE -or $cases.Count -ne 15) { throw 'Fallmatrix fehlt.' }
if (Get-Process eisplanet -ErrorAction SilentlyContinue) { throw 'Spiel läuft bereits, nicht stören.' }
$run = (New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ('e236-'+[Guid]::NewGuid().ToString('N')))).FullName
. .\tools\test_world.ps1
New-EisplanetTestWorld -Root $run -Kind review
@("commit=$(git rev-parse HEAD)", "exe_sha256=$expected","frame=240 seed=42") |
    Set-Content -LiteralPath (Join-Path $run 'build.txt') -Encoding utf8
foreach ($case in $cases) {
    if (Get-Process eisplanet -ErrorAction SilentlyContinue) { throw 'GPU-Platz nicht frei.' }
    $dir = (New-Item -ItemType Directory -Path (Join-Path $run ($case -replace ':','-'))).FullName
    $prof = (New-Item -ItemType Directory -Path (Join-Path $dir 'profile')).FullName
    $si = [Diagnostics.ProcessStartInfo]::new($exe,'--solo')
    $si.WorkingDirectory=$game; $si.UseShellExecute=$false; $si.CreateNoWindow=$true
    $si.WindowStyle=[Diagnostics.ProcessWindowStyle]::Hidden
    $si.RedirectStandardOutput=$true; $si.RedirectStandardError=$true
    foreach($k in @($si.Environment.Keys)) {
        if ($k -match '^(EISPLANET_|LUNEX_)' -or $k -in 'CARGO_MANIFEST_DIR','BEVY_ASSET_ROOT') {
            [void]$si.Environment.Remove($k)
        }
    }
    $envs=@{LOCALAPPDATA=$prof; APPDATA=$prof; XDG_DATA_HOME=$prof; BEVY_ASSET_ROOT=$game;
        EISPLANET_TEST_WORLD=$run; EISPLANET_REVIEW_CASE=$case; EISPLANET_REVIEW_SEED='42';
        EISPLANET_REVIEW_FRAMES='240'; EISPLANET_REVIEW_SIZE='1280x720';
        EISPLANET_REVIEW_PNG=(Join-Path $dir 'view.png'); RUST_LOG='info'; NO_COLOR='1'}
    foreach($k in $envs.Keys) { $si.Environment[$k]=$envs[$k] }
    $p=[Diagnostics.Process]::Start($si)
    $out=$p.StandardOutput.ReadToEndAsync(); $err=$p.StandardError.ReadToEndAsync()
    try {
        if (!$p.WaitForExit(120000)) { throw "Timeout: $case" }
    } finally {
        if (!$p.HasExited) { $p.Kill(); $p.WaitForExit() }
        [IO.File]::WriteAllText((Join-Path $dir 'stdout.log'),$out.GetAwaiter().GetResult())
        [IO.File]::WriteAllText((Join-Path $dir 'stderr.log'),$err.GetAwaiter().GetResult())
        [IO.File]::WriteAllText((Join-Path $dir 'exit.txt'),[string]$p.ExitCode)
    }
    if ($p.ExitCode -ne 0) { throw "Spielprozess für $case fehlgeschlagen: $($p.ExitCode)" }
    $p.Dispose()
}
python -B tools/studio/e236_model_review.py --group new --frozen-assets $frozen --receipts $run
if ($LASTEXITCODE) { throw "Unvollständige Aufnahme, siehe $run" }
~~~

**Wie die Bilder beurteilt werden:** Ein korrektes PNG allein genügt nicht. Fall + finale bestätigte Auswahl müssen im selben Lauf stehen (für Werkzeuge „REVIEW: player tool=…“, für Fahrzeuge „REVIEW: vehicle=…“); kein Ladevorgang darf mit „retaining fallback“ oder einem Fehler enden. Der Helfer lehnt außerdem fehlenden Exitbeleg, falsche Bildgröße, falsche Falllogs, beschädigte PNG-Chunks und byteidentische Bilder unterschiedlicher Modelle ab. Dann das Bild **wirklich öffnen**: mit der vorschau.jpg beim jeweiligen unveränderten Original und der alten Spielversion vergleichen, eindeutige Silhouette/Anbauteile sowie Griff- oder Sitzanschluss erkennen. Die produktive Registry kennt ModelReady, schreibt aber hierfür nicht generell einen positiven Pfadbeleg für jedes sichtbare Pixel. Wenn Werkzeug oder Fahrzeug im Bild fehlt, zu klein ist oder verdeckt wird: Modell **offen**, Blickwinkel bzw. benötigte Ansicht gezielt nachholen. Keine Übernahme von Blender-, Studio- oder reinen Quellenbildern als Spielnachweis.

**Vertiefung nur für die echte optische Abnahme:** Bei Fahrzeugen zusätzlicher Lauf **vehicle:<ID>** mit **EISPLANET_REVIEW_COCKPIT=1**, gleiche Achsen, Cockpit stofflich sichtbar, Sitz und Anzeigen prüfen. Bei Werkzeugen **tool-partner:<ID>** = isolierter **synthetischer** Partner; kein echter Koop-Nachweis. Nah-/Fern- und entscheidende Bewegungsstellungen mit demselben Objekt prüfen, bei Bedarf kleines Kontaktblatt statt großer Rohvideos. Gezielt auf falsch platzierte Hände, doppelte Räder, schwebende Teile, Lücken, Z-Fighting und harte Wechsel achten. Eine statische Aufnahme bestätigt keine Hysterese; Primitive zählen keine GPU-Drawcalls. Fehlen echte Nachweise, werden die konkreten Ansichten und der Zwei-PC-Test als offen übergeben.


## Tatsächlicher gemeinsamer nativer Nachweis

**Integration und statische Sichtbarkeit: 15/15 neue Modelle. Vollständige optische Ticketabnahme: weiterhin offen.**

- [Alle 15 tatsächlich sichtbaren Modelle](E236-doti-native/15-models-visible.jpg) – originale native Bilder, beschriftet und für das Kontaktblatt verkleinert; keine rekonstruierte 3D-Ansicht.
- [Erste 240-Frame-Aufnahmen, diagnostisch](E236-doti-native/initial-240-diagnostic.jpg) zeigen gerade auch die zunächst noch fehlenden/verdeckt dargestellten Modelle.
- [Zu frühe 150-Frame-Partneraufnahmen](E236-doti-native/partner-150-diagnostic.jpg) belegen das beobachtete Bereitschaftsproblem (teilweise selbst HUD-Texturen noch nicht sichtbar). Nur Unkrautbrenner war darin bereits klar zu sehen.
- [Kompakte maschinenlesbare Belege](E236-doti-native/receipts.json): stabile Fall-ID, View, Frame, exakte Bildgröße, Rohbild-Hash, Exit, bestätigte tatsächliche Auswahl, bekannte externe Startwarnung; keine privaten Dateipfade oder Rohlogs.

Der koordinierte Build von **7f99403** bestand `cargo build --offline --locked --bin eisplanet`; eingefrorene EXE SHA-256 `C28ABF2DB3D51933B22E93AC083B691A49007E555E228B9B69C9071367FA5483`. Alle 54 kopierten Modellbytes erneut gegen den integrierten Checkout verglichen. Windows/RTX 5080/Vulkan, Seed 42, frische E234-Review-Welt und pro Fall separates lokales Testprofil, nur prozesslokaler Mute-Preset. Native **Legacy-Solo**-Szene (`--solo`, kein `--volume`); keine echte Netzverbindung. **Nicht** als Abnahme der jüngeren produktiven UI, des Volumenpfads oder der Koop-Simulation ausgeben. Die später zusammengeführte Revision 49f4fc4 enthält nach zentraler Koordinatorprüfung die Kernänderungen bis 262ae16; dort waren 592 Tests erfolgreich, 0 fehlgeschlagen und 13 ignoriert. Diese CPU-Prüfung ist nicht der Bildstand des eingefrorenen Builds.

Bei Windows 150 % DPI ergaben 1280×720 logische Fensterkoordinaten zunächst 1920×1080 physisch; das ursprüngliche Bild blieb lokal erhalten, die Abnahmematrix verwendet **853×480 logisch / exakt 1280×720 physisch**. Keine Systemauflösung geändert. Alle 15 ursprünglichen Frame240-Aufnahmen bestanden die technische Receipt-Prüfung; Sichtbefund war nicht für alle ausreichend. Die 11 zusätzlichen synthetischen Partneraufnahmen Frame150 (rein kosmetischer Blickwinkel -18°) bestanden die Auswahlprüfung, aber nur eine davon war vollständig sichtbar. Die 10 übrigen Werkzeugansichten und Unimog wurden darum einmal gezielt bei Frame900 aufgenommen. Alle neuen Werkzeuge sind nun in der Partnerhand im tatsächlichen Spielbild erkennbar, vier neue Fahrzeuge in der Nachlaufkamera vor sichtbarem Terrain samt Schatten. Sehr kleine Props (insbesondere Sturmfeuerzeug und Plasmapistole) erlauben aus diesem Winkel keine feine Nahdetailprüfung. Werkzeugeffekte sind nicht Bestandteil dieser Abnahme.

Die bekannte externe Vulkan-Loaderwarnung über eine nicht vorhandene Epic-EOS-Overlay-JSON trat vor dem erfolgreich erkannten RTX-5080-Adapter auf, trotz bereits projektüblich prozesslokal unterdrückter impliziter Vulkan-Layer. Das Originalprotokoll bleibt unverändert. `--allow-eos-overlay-warning` behandelt ausschließlich den konkret geprüften zusammenhängenden Startup-Block bei danach vorhandenem Adapter als explizit dokumentierte Umgebungswarnung; alle anderen Fehler/Fallbacks bleiben Fehler. Keine Treiber-/Registry-/Systemänderung. `--partner` wertet die bestätigte Auswahl von PlayerId(1) im synthetischen Solo-Fall aus, kein Koop-Beweis. Ohne diese bewussten optionalen Schalter gelten die strengen ursprünglichen Gates.

**Rest-Gates:** vollständige Nahdetails inklusive Handkontakt in der eigenen Ego-Ansicht; Cockpits/Sitzposition/Instrumente; Bodenkontakt und Fahrwerk in Bewegung auf verschiedenen Geländeformen; langsame LOD-Wechsel in beiden Richtungen, Bewegungs- und Gelenkfolgen, Z-Fighting in Streiflicht; produktive Volumenwelt und echter Zwei-PC-Koop inkl. Wiedereinstieg. Die gezeigte Statik und 678 unveränderten globalen/lokalen Anker sind dafür keine Ersatzmessung. E236 bleibt offen; eine isolierte Testversion kann die nachfolgenden Playtests unterstützen.
