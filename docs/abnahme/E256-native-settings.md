# E256 – Reale native Grafik-/Master-Regler und E251 Host-Witness

**Quellstand, nicht ausgeführt.** Kein Launch, kein Test, kein Build, keine
CPU-/GPU-Sicht-, Leistungs- oder Hörabnahme. Nur expliziter realer
`FOREST_FIELDBOOK=1`-Entwicklungspfad; kein Legacy-/Normalstartwechsel.

## Einstellungen: echte Owner, keine Mock-Buttons

- `ForestBookSettings` erscheint nur mit konsistentem tatsächlichem
  `NativeVisualRig`, `GlobalWaterSettings` und echtem Bevy `GlobalVolume`.
  Der Owner publiziert aktuellen Applied-Readback nach tatsächlicher
  Änderung; fehlende oder inkonsistente Ressourcen blenden die Aktion aus.
  Keine bloße UI-Zielpräferenz. `SetGraphics` und `SetMasterVolume` werden
  nur in sichtbar geöffneten Einstellungen akzeptiert.
- Niedrig/Ausgewogen/Hoch: bestehende `CozyOptions.quality`/echte
  Camera3d-Komponenten und tatsächlicher unveränderter GlobalCamera,
  Existing Sun-Cascade-Konfiguration auf demselben `NativeVisualSun` (kein
  zusätzlicher Key), tatsächliche Wasserqualität; bestehende E253 HeatPool-
  und E255 LivingNature-Budgets lesen das aktuelle Profil. E264 dekorative
  Flake-Budgets GroundLow vs. VolumeHigh nur wenn echte bestätigte
  Weltzeit/Assets/Witness vorhanden, keine zusätzliche ungetestete GPU-
  Volumenoption. E263 eigenes bereits existierendes Qualitäts-/Tool-Asset-
  Setup bleibt ausdrücklich separat. Reduced Motion bleibt eigener Regler.
- High ist kein künstlicher Capability-Nachweis: aktuelle vorhandene
  `ssao_verified=false`/`ssao=false` bleiben unverändert, auch kein echtes
  SSR behauptet. Vor Wechsel tatsächliche eindeutige Camera/Sun und Water-
  Owner bestätigen, validierte Rig-Bundle-Vorbereitung; aktualisierte
  Kamerakomponenten aus dem bisherigen `configure_camera` auf derselben
  Entity anwenden. Keine zweite Szene, Uhr, Licht-Economie oder Renderkamera.
- Master 0/25/50/75/100 setzt tatsächlich `GlobalVolume.volume`; vorhandene
  SessionAudioBridge stoppt bestehende Voices auf wirklichen Gainwechsel,
  Bevy übernimmt den neuen Master für neu angelegte Quellen. 0 ist tatsäch-
  liche Stummschaltung. Kein doppeltes Gain und keine falsche Reduced-Motion-
  Audiobedeutung. Nicht persistente Native-Entwicklungseinstellungen;
  produktive Save-/Options-/Controller-Abnahme bleibt separat.

## E251 – Host echte Vorher-Witnesses

`NativeSessionPlay::notice_session_wetness` behält Solo mit echten gepaarten
BeforeTiles/Receipts. Host liest erstmals die tatsächlich akzeptierten und
validierten `confirmed_direct_receipts()`-Zeilen (E269/E249, 7cfb62f1) und
meldet nur dort mit `Some(before)` die tatsächliche positive neue Änderung
an den vorhandenen bounded MeltWetness-Adapter. Der Host-Before-Witness ist
nur dessen begrenzte tatsächliche Tile-Präfix-Teilmenge; fehlende Zellen
bleiben trocken. Kein Ableiten aus bloßem Nachherdelta, kein Gast-Snapshot-
Ersatz, kein Sound-/Akteur-Trick, keine Änderung an Frost/Ledger. Validierungs-
fehler verwerfen den gesamten Wetness-Read ohne Fake-Visual.

## Noch offen

- Native Live-Settings bei aktiver Runde/Pause, tatsächlich aktive
  Renderkomponenten, Wasser/Heat/Nature/Wetter-Profile, Master-Mute und
  Voice-Neustart nach sicherem Stufenwechsel; gezielter Vergleich derselben
  echten Szene bei 720p/1080p/Ultraweit und der geplanten RTX2070S-Zielgruppe.
- Echte Host-/Guest-Quittung mit begrenztem tatsächlichem Before-Witness,
  positive neue Schmelzstelle und fehlende Teilzellen bleiben korrekt trocken.
- Persistente Produktoptionen, tatsächliche Hardware-Support-/Performance-
  Gates von High, sichtbare E253 Lichtvolumina und echter E264 erweiterter
  Weltzeit-/Wetterowner bleiben ausdrücklich separat. Keine erledigt-Behauptung.
