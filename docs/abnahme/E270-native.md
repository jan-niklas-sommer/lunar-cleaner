# E270 – Nativer Session-/Feldbuch-Ton (Quellintegration)

**Nur Quellimplementierung.** Kein Launch, kein Test, kein Build, kein Render,
keine native Hörabnahme. Nur die ausdrücklich aktivierten E249-Session- und
E265-Feldbuch-Entwicklungspfade. Bestehende Legacy `GlobePlay/globe_audio`-
Routen und der normale Produktstart bleiben unverändert.

## Reale Autorität und Original-Foley

- `examples/forest_planet_global_play.rs` beobachtet den einzigen erfolgreichen
  echten `ControlsTick` nach `tick_scene` mit dem bereits vom realen Menü- und
  Karteninput gefilterten `ControlFrame`. Keine zweite Eingabewertung,
  Bewegungs-/Wärmesimulation, Story oder Zahlung. Eine Bildseriennummer pro
  tatsächlichem Dispatch, eine monotone Audio-Lebensdauer bei akzeptiertem
  Start/Wiederaufnahme und Gastgeneration/-bindung; kein Netzwerk-Pose-Tick
  als lokales Audio-Ereignis. Vor jedem Dispatch alter Frame-Read gelöscht.
- `examples/support/forest_session_audio.rs` benutzt `SessionAudioRead` und
  die vorhandene `SessionAudioBridge`/`GlobalPreviewAudio` unverändert als
  einzigen Session-Tonbesitzer. Die tatsächliche akzeptierte bodengebundene
  Strecke, Grounded, bestätigte echte Körperrichtung und kanonische Frost-
  Probe bestimmen Fußschritte (Schnee vs. trockener Boden); kein intendierter
  Tastendruck oder Kamerawackler. Aktuelle lokale Werkzeugaktivierung kommt
  auch ohne Frostkontakt aus der gefilterten tatsächlichen Eingabe. Positiver
  lokaler Receipt bestimmt getrennt vom Startgeräusch den echten Melt-Cue;
  keine Hiss-Attribution für beliebige Gast-/Fremd-Deltas, keine neue due-
  Attribution ohne ursprünglichen Actor-/Werkzeugnachweis.
- Gast erhält nur Wind/Ambiente aus tatsächlich bestätigter aktueller Pose
  und Surface; kein erfundener eigener Fußweg, Werkzeugbesitz oder Receipt.
  Keine künstliche Objekt- oder Fahrzeugwärmequelle. Altbekannte original
  direkte Werkzeugbank, Wind, Fußtritte, Ignition und Eis-Hiss werden beim
  nativen Start einmal aus demselben `FOREST_ASSET_ROOT` validiert geladen.
  Fehlende Bank bleibt stumm mit konkreter Ladefehlermeldung, kein Ersatz.
- Wirkliche aktuelle Szene-, Schnee-, Kamera-, Objektmarkierungs- und
  Gastgeneration-Gates vor Dispatch und nach Native-PostUpdate. Das Audio-
  System läuft **immer**, auch wenn kein Session-Owner vorhanden ist, und
  verwirft den konsumierten Frame-Read; bei Ladefehler, unbestätigter Szene,
  Fokusverlust, Menü-/Kartenmodal, Pause, Disconnect/Leave oder Fault stoppt
  es seine eigenen Voices. Kein verbleibender Wind-, Zünd- oder Melt-Loop
  nach Session-Ende, kein Replay eines veralteten Receipts.
- Bevy `GlobalVolume` bleibt einziger vorhandener Master/Mute; Änderungen
  stoppen bestehende Voices und neue Quellen nutzen den echten Master ohne
  doppelte Verstärkung. `FieldState.quiet` bedeutet reduzierte Bewegung,
  nicht erfundene Ton-Stummschaltung. Echte persistente Audiooptionen/Mix-
  Profile bleiben Produktgate. Keine Hintergrundmusik, keine neuen Samples.

## Feldbuch-/Karten-Foley aus tatsächlichen Aktionen

- Nur das reale `FOREST_FIELDBOOK=1` lädt die vorhandenen sechs Original-WAVs
  `audio/menu/{focus,activate,back,reject,purchase,connection_error}.wav`
  aus --fieldbook-Staging. Keine weiteren Dateien oder generierten Töne.
- Eine begrenzte Cue-Queue pro Frame, vorhandener `SessionMenuAudio` besitzt
  maximal eine tatsächliche kurze Voice mit bisherigem Priority-/Focus-
  Debounce. Fokuswechsel nur auf real vorhandenen aktivierten Buttons; keine
  wiederholten Layoutframes. Bestehende aktivierte Navigationsbuttons,
  tatsächliches Kartenöffnen/-schließen, Werkbank-B und echte akzeptierte
  Start/Save/Resume/Pause/Leave-Aktionen sind Quellen; keine Akustik, die
  bereits vor einem Befehl eine Autoritätsbestätigung suggeriert.
- Kauf-Cue ausschließlich nach tatsächlich bestätigtem `ShopOutcome.purchased`;
  Ausrüsten allein normale Aktivierung. Fehlgeschlagener/abgewiesener Kauf
  Reject; echte Join-/Host-Fehler und Gastdisconnect ConnectionError. Kein
  Fake-Transaktionserfolg an deaktiviertem Button. Menü-Foley darf die echte
  Übergangsaktion gerade beim Schließen des Feldbuchs hörbar abschließen.
  Fokusverlust/Mute stoppt auch die eigene Menü-Voice. Keine zweite Musikspur.

## Spätere gemeinsame Abnahme

- Echte Bank-/Codec- und Staging-Prüfung inklusive neuer Original-Menü-Cues;
  vollständiger Native-Build sowie gezieltes reales Hören: Gehen/Schnee vs.
  trockener Boden, tatsächlicher Trigger bei Miss, confirmed Melt bei echtem
  lokalem Receipt, Gast/Remote kein falsches Hiss, Menu/Map/Focus/Leave und
  wiederholter Start keine hängenbleibenden Voices, tatsächlicher Master-Mute.
- Echte konfigurierte/Objekt-/Fahrzeug-/Wetter-/Industrie-Audio- und räumliche
  Mehrspieler-Attribution benötigt die jeweiligen realen bestätigten Owner-
  Schnittstellen; kein bloßer Quellcode als Hörbeleg. Kein Anspruch auf
  endgültige Soundabnahme, vollständigen Produktstart oder Feature-Complete.
