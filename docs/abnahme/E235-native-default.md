# E235 – normaler Volume-Standardhimmel: isolierter nativer Fotobeleg

Stand der Runner-Vorbereitung: `dc3b0d0` (E235-NATIVE-DEFAULT, Slot 2).
Der normale statische Core-Himmel ist bereits integriert und im CPU-Verbund
geprüft, nicht aber durch diese neue native Probe. Die ältere E226-Rim-A/B-
Sichtprobe war ein ausdrückliches Art-Review und beweist nicht den Standardpfad.

## Genau eine neue, normale Spielrunde, aber isolierte Daten

`tools/review_e235_default.ps1` nutzt **ausschließlich** die vorhandene native
E234-Sandbox mit frischem Marker und dem regulären `--solo --volume`-Start.
`StaticSkyMode::select(Mode::Normal | Mode::Sandbox, false)` ist derselbe
produktive Himmelspfad; Sandbox hat andere Spielgeld-/Speicherregeln und ein
Testweltlabel, kein abweichendes Himmelspreset. Dies ist daher eine normale
Bildpfad-Probe in einer ausdrücklich gekennzeichneten Testwelt, **keine**
Probe des persönlichen normalen Profils oder einer bestehenden echten Runde.

Aufruf nur durch den Hauptagenten bei freiem GPU-Slot und ohne anderes laufendes
Eisplanet (Platzhalter durch den tatsächlich eingefrorenen Build ersetzen):

```powershell
pwsh -NoProfile -File tools/review_e235_default.ps1 `
  -GameDir $frozenGameDir -ExpectedCommit $fullCommit -ExpectedSha $exeSha256 `
  -RunDir $freshAbsoluteE235NativeDirectory
```

* `frozen.json` im GameDir, exakter vollständiger Commit und EXE-SHA256 müssen
  übereinstimmen, ebenso die vor Ort tatsächlich gezählte Asset-Dateizahl und
  Balancing-SHA256. `balancing.toml`, `painted.wesl` und `cloud-relief.png`
  zusätzlich als Git-Blobs gegen genau den eingefrorenen Buildstand geprüft
  (Text gemäß Git Clean-Konversion, Binärdaten exakt). Die tatsächlichen drei
  rohen SHA256 werden in der Ergebnisdatei festgehalten. Kein Ersatz für die
  vollständige Paket-/Asset-Dateiliste der separaten E234-Abnahme.
* `RunDir` muss ein neuer absoluter lokaler `e235-native-*`-Ordner sein, kein
  Link/Reparse-Ziel, kein Teil des Builds/Quellbaums oder Spielerdatenpfads.
  Der vorhandene `tools/test_world.ps1`-Marker `kind=sandbox`, frische
  `profile/Eisplanet`-Daten und ausschließlich der zulässige lokale Mute-Preset
  `master = 0.0` werden vor dem Start angelegt. Der E234-Guard wird NICHT
  umgangen: A/B-/Review-/Demo-Flags sind in diesem Modus unerlaubt. Keine
  Nutzerdaten werden gelesen, kopiert oder überschrieben. `USERPROFILE` bleibt
  zur produktiven E234-Pfadprüfung unangetastet.
* `ProcessStartInfo.Environment` ist die **nur dem Kind gehörende**
  Environment-Dictionary: Einträge `EISPLANET_*` / `LUNEX_*`, auch leere,
  werden tatsächlich entfernt. Nur der neue Testweltmarker wird als
  `EISPLANET_TEST_WORLD` gesetzt; `LOCALAPPDATA`, `APPDATA`, `XDG_DATA_HOME`
  zeigen auf dasselbe neue Profil. Kein `REVIEW_SIZE`, `REVIEW_PNG`,
  `REVIEW_CASE`, `E226_ART`, `DEMO`, `START` oder Review-Seed. Anders als bei
  `SetEnvironmentVariable(...,$null)` unter PS 7.7/.NET 11 entsteht kein
  present-empty Review-Flag. Das Eltern-Environment wird überhaupt nicht
  geändert, muss also nicht wiederhergestellt werden. Die normale
  Fenstergröße (derzeit 1600×900 logisch) bleibt unverändert; echte physische
  PNG-Abmessungen werden gegen den tatsächlichen Callback geprüft.
* Ein echter Prozess, unmittelbar vor Start und laufend auf andere
  Eisplanet-Prozesse geprüft. Richtige besitzende PID/HWND und tatsächlicher
  Vordergrund nötig. **Keine** globale Tastatur/Maus, kein Fokuszwang,
  keine Eingabe an einen fremden HWND. `WM_KEYDOWN/UP` nur an den überprüften
  eigenen HWND, gemäß bestehendem E77-Muster. Verlust des Fokus, Timeout,
  Guard-Ablehnung oder unerwartete Ausgabe bedeutet Fehlschlag, kein Retry.
  `WM_CLOSE` nur an dieses Fenster, im Fehlerfall höchstens das von uns selbst
  gestartete Kind beenden. Native Fokussierung kann bei einer gesperrten oder
  nicht interaktiven Windows-Sitzung tatsächlich fehlen; dann ist die Probe
  blockiert, nicht durch simulierten Fokus zu ersetzen.

## E183-Produktpfad und Abnahme

Der bestehende E183-Transaktionspfad prüft echtes Playing/Walk/grounded,
Fensterfokus, exklusive UI-Kamera, Epoche, Origin, erlaubte Layer (0/28/29),
RenderTarget und Dimensionen. Die temporäre echte `Camera3d` übernimmt die
Layer; `StarfieldPlugin` hängt auch dieser Kamera den bestehenden Kubemap an,
und die E235-Studio-Passfläche ist ein an der jeweiligen Kamera gerenderter,
frustum-unabhängiger Clip-Space-Triangle auf Layer 29. Der eigentliche
Sky/Core-Pfad bleibt der normale MainCamera-Adapter, kein zweiter Himmel,
keine Uhr, kein Wetter. Ob der tatsächliche Bildausschnitt die Atmosphäre
sichtbar zeigt und die Render-Pipeline für diese Kamera funktioniert, muss
am Originalfoto überprüft werden.

Der Runner wartet auf reale, vollständige Logzeilen in dieser Reihenfolge
(in einem Logstream, niemals aus fremden Logs zusammengesetzt):

1. `E235 CORE Volume static clear over original Skybox: actual sun elevation_deg=… azimuth_deg=… radial orbit=… fixed decorative phase; no weather/clock`
   mit gültigen Winkeln und Orbit < 1, plus passendem tatsächlichen
   `.eisplanet-test-profile`-Claim der E234-Bootstrap.
2. Nach kurzer Settling-Zeit tatsächliches **F10**, dann
   `PHOTO local transaction entered epoch=…`.
3. Tatsächliches **F12**, `PHOTO isolated target prepared …x…`, danach genau
   `PHOTO isolated callback accepted=true saved=true dims=…x…`.
4. Genau das neue `profile/Eisplanet/fotos/foto-0001/foto.png`: PNG-Header,
   eigenständiges Bitmap-Decoding, physische Callback-Maße, opaque RGB-Pixel,
   mindestens 24 Helligkeitsstufen Stichproben-Spannweite und mindestens 10 %
   nichtschwarze Stichproben. Auch das echte Spiel prüft selbst den Bildinhalt
   vor dem Speichern. Diese Prüfung erkennt leere/dunkelmonochrome Bilder,
   **nicht** automatisch die atmosphärische Gestaltung.
5. F10 verlässt die Transaktion, `PHOTO local transaction ended; no gameplay state changed`,
   eigenes `WM_CLOSE`, Exit 0. `receipt.json` enthält Commit, SHA, Assetdaten,
   E234-Modus, echte Sonnenwerte/Orbit, Photoepoch und -maße, Pixelstatistik,
   Originalfotohash und relativen Fotopfad. Die beiden Roh-Logs bleiben lokal
   im frischen Laufordner, nicht pauschal in Git. Es wird kein Spielstand
   wiederverwendet und kein normales Spielerprofil berührt.

Ein erfolgreicher Runner ist ausdrücklich nur `mechanical_native_pass_visual_review_pending`.
Der Hauptagent muss das **originale** PNG fachlich prüfen: echter normales
Volume-Spiel mit sichtbarem klaren gemalten Himmel (keine Sterne am
Bodenstand, kein schwarzer/falscher Hintergrund, keine Überdeckung des
Geländes), schlüssige Helligkeit und Atmosphäre im bestehenden Weltlicht.
Ist der natürliche Startblick durch die Basis verdeckt oder die Optik nicht
richtig, bleibt der Sichtnachweis offen. Kein Pose-/Licht-/Capture-Override
als Ausweichlösung und kein automatisch wiederholter GPU-Lauf. Die Probe
ist weder E226-Art-Endabnahme noch E235-Orbit/Tag-Nacht/Wetter- oder
Performance-Abnahme; kein Benchmark und kein echter Normalprofil-/Koop-Test.

## Tatsächlich ausgeführte Vorbereitung (CPU-only)

Windows / PowerShell 7.7.0: Parser **0 Fehler**. `-SelfTest` mit geerbtem
`EISPLANET_REVIEW_SEQUENCE=''` (vorhanden-leer) und `LUNEX_MOCK=sentinel`:
PASS. Geprüft: richtige zeitliche Receipt-Reihenfolge, unvollständige
Schlusszeile nicht akzeptiert, neun Negativfälle (Art-Review, voller Orbit,
Callback abgelehnt, nicht gespeichert, abweichende Dimension, fehlendes
Target/Enter/Callback, doppelter Callback), selbständig dekodiertes
**nur im Speicher** erzeugtes farbiges Test-PNG, falsche Maße und schwarzes
PNG abgelehnt; Kind-Argumente/Environment exklusiv und elterliche Werte
(einschließlich vorhandener leerer Variable) unverändert. Kein Game-/GPU-Start.
Read-only Kontrollprobe auf dem bereits vorhandenen älteren Freeze `a494da9`:
2110 tatsächliche Assetdateien stimmen mit dessen Manifest überein, alle drei
geforderten Git-Blob-Vergleiche PASS. Dies ist kein Nachweis eines späteren
Builds; der Runner prüft dessen Identität erneut vor einem tatsächlichen Start.

**Noch ausstehend:** Hauptagent startet exakt eine neue markierte Sandbox-
Volume-Runde mit tatsächlich freigegebenem Freeze, prüft mechanischen Receipt
und Originalfoto und dokumentiert den neuen Buildstand und die Bildqualität.
E235 bleibt bis dahin offen. Keine neue GPU-, Cargo- oder Performancemessung
in diesem Arbeitsauftrag.

### Reale normal-equivalent Default-Teilabnahme 4384a40
Ein frischer isolierter Sandbox-Run ohne Review-/Art-Flags, echte
E235 CORE Volume normal line, F10/F12 E183 tatsächlicher Callback
accepted=true/saved=true 1600x900, Exit0; Originalfoto einzeln eingesehen:
hellblauer Wolkenhimmel/Horizont an realer Startstation, keine UI und
keine Spielzustandsänderung. [Unverändertes Original+Receipt](../review/e235/4384a40/README.md).
Klarer Standardhimmel im tatsächlichen Spiel nachgewiesen; vollständige
Stimmungen/Orbit/Koop/Wetter-/Release-/Performance-Gates offen.
