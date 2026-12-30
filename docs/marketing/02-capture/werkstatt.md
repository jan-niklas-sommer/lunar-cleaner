# Die Aufnahme wiederholen

Die vorliegenden Vorabexporte bleiben intern. Das freigegebene Spielprofil scheitert noch an den [Einstiegstests](kernteam.md). Für Bild und Schnitt wurden zwei separat protokollierte Spielstände von Main benutzt. Alle nachfolgenden Pfade beziehen sich auf einen **eigenen, leeren Arbeitsordner** mit der vollständigen Medienübergabe `Eisplanet-Intern` darin. Vor dem Spielen das GPU-Fenster prüfen. Bei laufender Abnahme des Kernteams mit dem Schnitt vorhandener Bilder fortfahren. Außer dem einen synchronisierten Host-Gast-Paar läuft immer nur eine Spielinstanz.

## Einen Schnitt aus den Quellen bauen

Windows, Python 3.11.18, [verwendete Pakete](post/requirements.txt), FFmpeg 9 mit x264, AAC und loudnorm. `$D` verweist im Beispiel auf diesen Ordner im Marketing-Checkout. Der Schnitt braucht keine Spielinstallation, kein Netzwerk und keine persönlichen Einstellungen. `--out` zeigt auf eine **neue** Ausgabe. Bestehende Filmstände bleiben erhalten.

```powershell
$D = (Resolve-Path .\quellen\docs\marketing\02-capture).Path
$E = (Resolve-Path .\Eisplanet-Intern).Path
$env:FFMPEG = (Get-Command ffmpeg).Source
python -B "$D/post/schnitt.py" "$D/schnitt/atem-hoch.json" "$D/schnitt/atem-quer.json" --root "$E" --raw "$E/02-capture/raw" --out .\ref-neu
python -B "$D/post/stand.py" .\ref-neu atem-hoch atem-quer
python -B "$D/check/varianten.py" .\ref-neu atem-hoch atem-quer
```

`schnitt.py` öffnet die Aufnahmen in ihrer Originalgröße. Eine geänderte Auflösung fällt vor dem Export auf. Pro Sprachfassung liegen PNG- und SVG-Titel, Untertitel, Schnittentscheidungen und eine Bildliste mit Quellbezug vor. Die Spuren und die Mischung stehen im jeweiligen Projekt unter `ton/`. Der fertige Film verwendet den separat gemischten Ton. Bei ausgeschalteten Untertiteln ist `clean` einschließlich des Schlussbildes ohne Werbetext. Spielinternes HUD bleibt bei den dafür bestimmten Aufnahmen erhalten. Die Logovorlage liegt in `09-key-art/lettering/`. Der Schnitt lässt sich bei einem Titelwechsel aus der neuen Vorlage bauen.

- Die Bildzählung beginnt im Schnitt bei 0. `cuts` enthält jeweils Take, erste absolute PNG-Nummer, Dauer in Ausgabebildern und optional den Schritt. 1 ist Echtzeit bei 30 fps. 0 hält das echte Bild fest. Eine abweichende Zeitbehandlung erfordert eine ausdrückliche Kennzeichnung.
- `text` enthält erstes und erstes nicht mehr sichtbares Bild, vertikale Mitte, Deutsch, Englisch und Stil. `|` trennt die Zeilen. Die Untertitelzeiten folgen denselben Grenzen. `splits` gibt synchron zu einem Schnitt die zweite Quelle und den Ausschnitt an. Bei geteiltem Bild sind beide Originale HUD-frei. Die Trennlinie gehört zum Schnitt.
- Ein Eintrag in `sound` beginnt mit Startbild, Quelldatei ohne Endung und Zielpegel. Darauf folgen Länge in Bildern (0 nutzt das verfügbare Material), Panorama, Abspielrate, Ein- und Ausblendsekunden, Quellstart in Sekunden, Spurgruppe und gegebenenfalls Lautstärkepunkte relativ zum Einsatz. [Tonarchiv und Rechte](audio/README.md).
- [Vollständige Prüfung](check/README.md) nach dem Export. `varianten.py` vergleicht auch die AAC-Pakete und die Bildbereiche außerhalb der Titel. Der Sichtungsbogen dient der Nachkontrolle, insbesondere bei ruhenden Motiven und kleinem UI.

### Nach dem Referenzschnitt

Der [Zwei-Werkzeug-Vergleich](post/vergleich.py) prüft vor der Montage Build, Bank, Kamera, Eingaben, Takt, Maßstab und fehlendes HUD. Der [Koop-Gegenschnitt](post/geteilt.py) akzeptiert zwei tatsächlich zueinander gehörende Kameraquellen. Die Querformat-Variante `wide` verlangt denselben Abstand zu den Startmarken. Das Skript [rollen.py](check/rollen.py) berechnet die Montage für das Quellenprotokoll noch einmal und prüft die resultierende Bildfolge. `frames.csv` führt die erste Spur, `gegenblick.json` oder `vergleich.json` die zweite. `letter` ruft den [Titelentwurf für die Breitwand](post/brief.py) auf.

`mastering: lookahead` wählt eine gemeinsame Hüllkurve beider Stereokanäle. Die Pegelsteuerung reagiert vor dem Anschlag und kehrt zwischen den Tönen gleitend zurück. Die Originalspuren vor der Summenbearbeitung sind weiterhin verlustfrei. [Vier Signaltests](post/test_ton.py) prüfen Stille, leise Passagen, Impulse an den Rändern und Kanalverhältnis. Bei älteren Projekten ohne diese Option bleibt die ursprüngliche weiche Spitzenbegrenzung erhalten. Beide Verfahren messen zusätzlich die probeweise komprimierte AAC-Spur.

Die [Zuordnung der Abspielberichte](sichtung/nachweis.py) vergleicht den Seitenhash und alle ausgewählten MP4-Prüfsummen mit dem Exportindex. Bei einer Teilsichtung dieselben Dateifilter wie beim Browser an `--only` übergeben. Weder Browserdurchlauf noch Dateiprüfung ersetzen die Sichtung und das Hören.

## Einen neuen internen Kameralauf bauen

`capture` und `paid-main` sind saubere vollständige Git-Arbeitsbäume mit dem angegebenen Stand. `prepare.py` verwendet ausschließlich Git-Blobs, erstellt ein getrenntes Archiv und lässt die Arbeitsbäume unangetastet. Alle Einfügungen mit Vorher- und Nachher-Hash stehen in `film-build.json`. `--compat` ist ausschließlich für die beiden genannten Stände erlaubt. Die Archivfassung enthält begrenzte Kompilierhilfen. Sie ist kein Release-Build.

| Filmrolle | Quellstand | Eintritt | Inhalt |
| --- | --- | --- | --- |
| `korn` sowie die vorherigen Kameraausgaben | `546b4eb0593f4ee735841e65fee639b0b3eb05a2` | `--compact`, Bank `wald` | Feldbuch, Wind, Solo und echte V12-Sitzung, bezahlte Werkzeuge |
| `hofbau` und vorherige Industriekamera | `cb18269055c43aba87b0616dcf756e516700c02a` | `--industry`, Bank `bots` | Bezahlte Karriere mit Industrie vor E288. Kein Nachweis für Energieversorgung |
| `cat-…` | `546b4eb0` | `--gesamtprobe`, Bank `home` | [Separate Wohnraumstudie](director/home.md), von Gameplay und Produktnachweis ausgeschlossen |

```powershell
$W = (Get-Location).Path
New-Item -ItemType Directory -Path probes, tmp
python -B "$D/prepare.py" capture film2 --compat
python -B "$D/prepare.py" paid-main film-bots --rev cb182690 --compat
$env:CARGO_TARGET_DIR = "$W/target"
$env:TEMP = "$W/tmp"
$env:TMP = $env:TEMP
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = 32
$env:CARGO_PROFILE_RELEASE_OPT_LEVEL = 2
$env:CARGO_PROFILE_RELEASE_DEBUG = 0
$env:CARGO_PROFILE_RELEASE_INCREMENTAL = "false"
foreach ($work in @("film2", "film-bots")) {
    $label = if ($work -eq "film2") { "korn" } else { "hofbau" }
    Push-Location $work
    try {
        cargo rustc --release --locked --offline --example forest_planet_global_play -j 10 -- "-Copt-level=1" "-Ccodegen-units=128"
        if ($LASTEXITCODE) { throw "Build fehlgeschlagen" }
        Copy-Item "$W/target/release/examples/forest_planet_global_play.exe" "$W/probes/$label.exe"
        Copy-Item film-build.json "$W/probes/$label.json"
    } finally { Pop-Location }
}
```

Bei Bedarf zuerst die in Cargo.lock gebundenen Abhängigkeiten lokal bereitstellen. Die benutzte Rust-Version war 1.99.1 auf Windows GNU. `Eisplanet-Intern/02-capture/build/<Kamera>/` enthält die zu den Bildern gehörenden Regiefassungen. Bei der Wiederholung älterer Aufnahmen nach dem Archivieren im **externen** Ordner die dortige Version von `examples/campaign` und das zugehörige `film-build.json` verwenden. Änderungen am Regieordner oder abweichende Compiler machen die ausführbare Datei zu einer neuen Fassung. Der ursprüngliche Binär-Hash steht im jeweiligen `take.json`. Der Vorlauf `pilot` für `first02` wird über seine eigene Quittungsfolge und seinen gespeicherten Zustand ausgewiesen. Seine Bilder werden in keinem Schnitt eingesetzt.

## Spielbanken und Aufnahme

```powershell
foreach ($verify in @("erst", "kontrolle")) {
    $option = @()
    if ($verify -eq "kontrolle") { $option = @("--verify-only") }
    Push-Location "$W/capture"
    try {
        python -B tools/forest_fleet_assets.py --rev 546b4eb0 --fieldbook --weather --out "$W/wald" @option
        python -B tools/forest_fleet_assets.py --rev 546b4eb0 --out "$W/home" @option
    } finally { Pop-Location }
    Push-Location "$W/paid-main"
    try { python -B tools/forest_fleet_assets.py --rev cb182690 --fieldbook --weather --out "$W/bots" @option }
    finally { Pop-Location }
}
```

Vor der Aufnahme `forest/asset-manifest.json` mit `02-capture/banken/<Bank>/asset-manifest.json` abgleichen. [Die Herkunftsmatrix](herkunft/README.md) weist die relevanten Projektdateien aus.

[launch.py](launch.py) verlangt für jeden Versuch einen neuen Rollennamen. Die privaten Filmprofile werden unter dem persönlichen Benutzerordner in `.eisplanet-film/private/<Rolle>` neu angelegt. `--slot-copy` akzeptiert ausschließlich einen Solo-Filmstand unter diesem Pfad. Für eine Wiederaufnahme auf einem anderen Rechner die unveränderte Checkpoint-Datei unter `02-capture/solo/<Rolle>/` in einen neuen solchen Unterordner kopieren und den Hash im passenden `take.json` vergleichen. Die kopierten Dateien werden vom Spiel selbst geöffnet. Kein Produktverzeichnis verwenden. Für einen Neustart ohne gespeicherten Fortschritt `--slot-copy` weglassen.

```powershell
python -B "$D/launch.py" herz-neu --exe korn --compact --fps 30 --mode rail --clean --slot-copy first02 --recipe "$D/scenes/ernte-herzspur" --resolution 1080 1920 --frames 474 672 1 --max 690 --mood clear-ice-day --setting CROUCH 1
python -B "$D/pair.py" zwei90 --compact --exe korn --fps 30 --resolution 1080 1920 --clean --frames 120 4900 1 --max 7000 --mood clear-ice-day --recipe "$D/scenes/see-paar-keim" --setting ON_SLATE 1
python -B "$D/check/duo_proof.py" . --take zwei90 --out .\ref-neu\pruefung
```

- **Bildtakt.** Bevy erhält einen festen Zeitschritt. Aufnahmen laufen mit 30 Schritten pro Spielsekunde unabhängig von der Rechenzeit. Die Erwerbsfahrten mit 5 oder 8 Schritten belegen den Spielstand und dienen nicht als flüssiges Echtzeitvideo. Die Kamera liest die tatsächliche Spielszene. `--clean` verbirgt die obersten UI-Knoten bei geschlossenem Buch. Die Eingaben gehen durch die normalen Spielsysteme. [Kamera](director/mod.rs) und [Eingabe](director/rail.rs) sind getrennt.
- **Verläufe.** `first02` kommt aus einer frischen Partie, danach `pfad01` oder je eine unabhängige Kopie für Ast, Fenster und Herz. `atem01` ist ein eigener Einstieg. Die zweite Karriere läuft über `eisern02 → 03 → 07 → 08 → 09 → 10 → 11 → 12 → 13 → 14b → 15 → 16`. [Bezahlte Karriere](director/industry/earn/aufnahme.md). Regieanweisungen sind relativ zum Beginn der aktiven Steuerung, die Bildnummer im Dateinamen ist absolut. Erst Quittung, Speichermeldung und neuer Hash gemeinsam belegen einen fortsetzbaren Kauf.
- **Netz.** [pair.py](pair.py) hält die lokale Einladung ausschließlich im privaten Filmverzeichnis. Die gemeinsame Startmarke richtet die Kameras aus. Beginn und Ankunft der Netzwerkantwort können zwischen Läufen variieren. Die [Zweispielerprüfung](check/duo-pruefung.md) verwendet die tatsächlich empfangenen Zustände. Keine Einladungen im Medienordner.
- **Archiv.** [archiv.py](archiv.py) speichert die Originalbilder unter `02-capture/raw/<Take>` samt Bildnummern, Größen und SHA-256. Die PNGs besitzen auf demselben Laufwerk zwei Dateinamen für denselben unveränderten Inhalt. Zur Bearbeitung eine Kopie anlegen. `--copy` erzeugt beim Erstaufbau getrennte Dateien. Nur kontrollierte Ereigniszeilen werden übernommen. `--solo` nimmt ausschließlich separate Filmspielstände auf. Keine vollständigen Sitzungsprotokolle weitergeben.
