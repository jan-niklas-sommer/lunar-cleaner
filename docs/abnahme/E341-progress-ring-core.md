# E341 — kreisförmiger Ladefortschritt am Winterwald

## Umsetzung (Kernteam)

Ausgangsstand `ae0df859`, freigegebene Winterwald-Miniatur `dbcee9e4`,
Git-Blob `75e333c2e0b14b6001a6de6f767ea1f35df34964`. Die GLB, die 16-Sekunden-
Drehung, separate 448px-Kamera und die Bildposition (208,125; 184×184 UI-Pixel)
bleiben unverändert. Der Ring liegt transparent in derselben quadratischen
Bildfläche und enthält keine neue Modellgeometrie. So bleibt die bestehende
vertikale Hierarchie der Feldbuchseite (Text ab y=310) erhalten.

- Beginn bei 12 Uhr, im Uhrzeigersinn bis zum tatsächlich bestätigten Anteil.
  Kontinuierliche Farbfolge Eisblau → gedecktes Rot → warmes Orange mit dunkler,
  subtil abgesetzter Spur und radialer Kantenglättung. Vollständig bestätigt:
  geschlossener Ring. Keine künstliche Prozentzahl und kein Ladetimer.
- Ausschließlich die vorhandenen sechs `LoadingScreen.gates.ordered()`-Flags
  bestimmen das Höchstziel; die Reihenfolge/Gate-Logik des Eigentümers bleibt
  unverändert. Sechs vorgerasterte Zwischenstufen pro bestätigtem Gate glätten
  allein die Darstellung. Rücknahme, neue Epoch, Fehler, Ruhemodus und 100 %
  folgen sofort der autoritativen Begrenzung; keine verzögerte Weiterführung
  nach einer Rücknahme, kein Aufholen durch einen langen blockierten Frame.
- Der unveränderliche 2240×1920-sRGB-Atlas umfasst 37 Zustände mit 320×320 px
  (17.20 MB RGBA8 einmalig, inklusive leerer Fächer). Nur der Bildausschnitt
  wechselt bei einem Zustandswechsel; keine pro Frame angelegte Textur und kein
  laufender Pixelupload. Linearer Sampler unabhängig von der Spieltexturwahl.
  Beibehaltung der alten Ladeblende über `LoadingArt`, des Welt- und UI-Kamera-
  Layerings, der Bedienblockade, Fehlertexte und des Zurück-Buttons.
- Der vorhandene gerade Balken bleibt echter Fallback: nur wenn sowohl das
  aktuelle Winterwald-Mesh als auch der Ring im UI verfügbar sind, wird sein
  Track über die vorhandene `Meter`-Kindrelation ausgeblendet. Beim fehlenden
  Mesh erscheinen wieder das alte Logo und der gerade Balken; beim fehlenden
  Ring bleiben Planet und gerader Balken sichtbar. Kein Eingriff in `loading.rs`,
  Weltbereitschaft, Ladezeitgrenzen, Render-Receipt oder Koop.

## Prüfergebnisse

- **3/3 direkte reine Rust-Tests bestanden (0.02 s, einzelner Thread):** echte
  Raster-/Gatefunktionen aus `planet.rs` mit vorhandenem Bevy-Math 0.20.1;
  Uhrzeigersinn, transparente Mitte und Außenkante, vollständiger Atlas ohne
  überlappende Ausschnitte, tatsächlicher Zieldeckel, Rücknahme, Epochenwechsel,
  Ruhemodus und nicht-finite Zeitdifferenz. Kein Cargo- oder GPU-Lauf.
- Die vollständige geänderte `planet.rs` inklusive Systemsignaturen,
  Atlas-/ImageNode-API und zusätzlichem headless ECS-Fallbacktest mit dem
  vorhandenen Bevy-0.20.1-Metadata-Cache typgeprüft (`rustc --test --emit metadata`,
  Exit 0, schmaler Parent-Vertragsadapter). Der Fallbacktest ist bewusst noch
  **nicht ausgeführt**, weil der Kernteam-Build parallel läuft. Rustfmt und
  `git diff --check` sauber. Keine behauptete native/visuelle Abnahme.
- Quellvergleich: genehmigte GLB aus `dbcee9e4` ist bitidentisch im Ausgangsstand;
  sie ist nicht Teil dieses Feature-Diffs.

## Restnachweis E341 / E250

Im gemeinsamen nativen Build die tatsächlichen Schritte 0, mindestens zwei
Zwischenstände und 6/6 vor Reveal bei 720p, 1080p und Ultrawide aufnehmen,
auch Neu/Weiter/Koop-Split sowie Fehler/Zurück und Ruhemodus prüfen. Sichtprüfung
auf Text-/Globusüberlappung, Farben, gleichmäßig geschlossene Ringkante,
segmentfreie Darstellung und sichtbaren Rückfall auf Logo/Balken bei fehlendem
GLB. Headless ECS-Fallbacktest im gemeinsamen Rust-Testlauf ausführen. Echte
Ladezeit und Frame-Thread-Responsivität bleiben getrennte technische Gates;
dieser Ring ändert diese nicht und gibt E341/E250 nicht selbst frei.

## Genuine final artwork and ring native proof, 22:37 CET

Build `5bc63f4fefb304e361173fb5179b993d65038e4a`, exact normal Opt2 Exit0 after 412.802s, EXE SHA256 `88bab877e8cac0dd9d8fdb52fb9bb22edb964b562d692ed2684a6979bc580353`. User-approved artwork Git commit `dbcee9e4c3d7445f9a109d4312567e043649a58a`, original blob `75e333c2e0b14b6001a6de6f767ea1f35df34964`, separate verified final QA-only manifest `2d0e6b0bac5845358bb4bed0f6c8d269e6253b23ea0a8931123f4b3e73d7f0c0`, 985 source files / 987 actual package files. Explicitly not canonical shipping package approval.

Actual Medium fresh native proof Exit0, elapsed7372ms, total launcher27.331s, profile6d4b2a71916c1edf, genuine opaque cover receipt, current local spawn render assets, verified partial/complete reveal and three stable frames all true, no save or paid Fleet assertion. Actual native two unedited screenshots `loading-final-01.png` (1280x800 SHA256 `2e714139ffcc7aee8c7f86577dbd7e0ccf267a56903524a2bb533b5766ded8a1`) and `loading-final-02.png` (1280x800 SHA256 `2648eac8b1ca942f577053f7849a288ac9cab0cc81703bd792af72d8105125d2`) captured from game during opaque cover; visually inspected, empty dark ring and completed clockwise color gradient, changed globe orientation, no duplicate horizontal meter, correct ready text. Both delivered to user. Evidence log `E341-final-globe-5bc63f4f-medium-native.log`. No manual loading time inflation or fabricated visuals.

Same exact build opened at user's request as separate interactive Medium private 500k preview without autoproof or auto-exit, actual responsive window verified PID27752. This is a preview, not a full release gate; final Small/Large art+async retest, paid/Fleet/save/Koop/audio and matched road async diagnostic remain pending. Do not disturb live user preview with additional native GPU runs.
