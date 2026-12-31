# E347 / E341 — A Little Warmer: Quell-Übergabe

**Codefertig / native Abnahme offen.** Kein Build, Spielstart, keine neue native
Frame-Aufnahme, GPU- oder CPU-Testläufe auf Jans Rechner.

![Statische Kompositionsstudie](E347-doti-layout.jpg)

Die ausdrücklich beschriftete 1280×763 Studie zeigt 1280×720 Menükomposition und
einen separaten Herkunftshinweis. Logo V1 ist das vom Auftraggeber freigegebene
Original. Materialflächen sind die echten Foundation-Assets, Icons der bestehende
kanonische Bestand, Schrift Fira Sans. Der vollflächige Hintergrund ist ein
Ausschnitt aus dem früheren **echten** Spielnachweis
[homebase-leben/katze.jpg](homebase-leben/katze.jpg), oben links (Katze am Kamin).
Keine neue native Aufnahme; die neue Szene verwendet die originale Schlafanimation,
nicht ein statisches Bild als Laufzeitersatz.

## Umsetzung

- src/studio/cozy_menu/cabin.rs: vollflächiger, separater 1152×648 Offscreen-Render
  in exklusivem Render-Layer 60; Bildformat bleibt beim Cover-Crop erhalten.
  Eigene Kindkamera ohne Gameplay-Camera-/Listener-Tag. Links kompakte,
  hochwertig texturierte Navigation + echtes Logo, rechts freier Blick auf Katze,
  Kamin und Hütte. Schmale Fenster: Logo oben links, Szene im oberen Bereich,
  Feldbuch darunter, angepasste Kamera. Ultrawide-Crop ohne Bildverzerrung.
- Original Claude-Homebase, originale rote Katze und Korb, tatsächlich vorhandene
  Named Clips Schlafen und rein dekoratives Leben (12 s). Fortschritt wird
  ausdrücklich nicht gestartet. Originaler 6×4 bemalter Kaminfeueratlas,
  echte warme Lichtquelle mit Schatten, kühler Fensterakzent, begrenztes Fill.
  Keine neue Welt, kein Wallet-, Save-, Netzwerk-, Story- oder NPC-Persistenzowner.
  Der bisherige Produktentry muss unabhängig seine Gameplay-Vorinitialisierung
  nachweisen. Kein HomebaseLifePlugin, kein globaler Kamera-/ECS-Filter.
- Originale Mesh-Wurzeln bleiben bis zu tatsächlichem Asset-/WorldInstance- und
  Clip-Witness verborgen, RenderLayers auf allen tatsächlichen Nachkommen.
  Keine Black-Texture-Präsentation anhand bloßer CPU-Assetbereitschaft: zwei
  echte Render-Submission-Witnesses vor Freigabe. Kein GPU-Pixelreadback.
  30-Hz-Obergrenze für den offscreen aktiven Idle; bei reduzierter Bewegung
  feste echte Clip-Pose und abgeschaltete Kamera nach Render-Submission.
  Vollständiges Aufräumen von Stage, UI, Kamera und Render-Target beim
  Laden/Fehler/Gameplay/Pause, sauberer erneuter Aufbau bei Rückkehr.
- Bestehendes Lunex-Feldbuch, DE/EN, native Maus/Pad/Tastatur, reale Optionen
  und Save-Zustände bleiben. Echte lesbare Titeltext-Alternative
  A Little Warmer, Home-only Quit ohne aktive laufende Welt.
  E341 blocks_input schützt darunterliegende Aktionen auch gegen Quit.
  Der bestehende Ladevertrag bleibt erhalten, nur die Gestaltung verwendet das
  freigegebene Logo und dieselbe Foundation; keine zusätzliche Musik.
- E348 Shop-/Industrie-Brücke, Review/Selection und exact stale-order guard;
  InspectRank ist reine Ansicht, nie eine Bestellung. E350 Settings-Vertrag
  weitergenutzt. Tatsächlicher BrandedSelected-Zustand getrennt vom primären
  Aktionsbutton, unabhängiger realer Fokus; kleine Fokusanimation nur auf
  dekorativem Ring, reduzierte Bewegung ohne Animation. Veraltete
  oder nicht individuell freigegebene E346-Iconbank nicht standardmäßig
  aktiviert. E350 separate Entwurfsglyphen sind noch keine Nutzerabnahme.

## Quell- und Asset-Closure

Diese Originals sind in 57fcbb20 getrackt. tools/forest_preview_assets.py::selected
erfasst originale GLBs und die Effekte-PNGs, Alias art/claude-cozy/ → forest/claude/:

- art/claude-cozy/infrastructure/base/models/homebase_lod0.glb
- art/claude-cozy/tiere/katze_lod0.glb
- art/claude-cozy/tiere/koerbchen_lod0.glb
- art/claude-cozy/effekte/kaminfeuer.png

Logo V1 runtime PNG ist byteidentisch bestätigt: SHA256
98961E90A50E9ABEE935FEC6D460AF6AB25A229BF1C4061336BF3A71164D51A3.
Ein gemeinsamer exakter E345-Runtimemanifestvertrag ist in Arbeit; root
koordiniert die endgültige vollständige ausgewählte Closure aller Foundation-
und Settings-PNGs. Keine Kopie der existierenden Modelle oder alternative
Dateipfade.

Original GLB JSON-Header: Katzer enthält Gehen, Stehen, Sitzen, Putzen,
Schlafen; Homebase Leben (12 s, dekorativ) und Fortschritt (nicht genutzt).
Echte Deck-/Korbposition (0.95, 2.8, 3.02), Katze +0.062 m wie bestehende
homebase_life::cushion(BED). Analytische Kameraprojektion im 16:9:
Katze rechts bei NDC x≈+0.43, y≈−0.15…−0.34, Kamin x≈+0.43,
Fensteranker x≈+0.68. Schmale Kamera positioniert Katze im oberen Raum.
Diese statische Prüfung belegt keine tatsächliche GPU-Sichtbarkeit, natürliche
Materialien, Licht, verdeckende Geometrie, exakte Skinned Mesh-Auflage oder
Fensterinhalt.

## Native Restabnahme beim Kernteam / Lasse

1. Tatsächlich integrierten Kandidaten mit vollständiger versionsgebundener
   Asset-Closure bauen, Typen prüfen und vorhandene E347/E341/E348/E350
   Regressionen laufen lassen. E347 Tests book_cat_and_logo_never_overlap
   und menu_set_never_requested_during_play_or_without_authority.
2. 20–30 s tatsächlich neues Hauptmenü als Native-Video, schlafende Originalkatze
   mit geerdetem Korb und originalen 3D-Materialien, angenehmem Kamin + kaltem
   Fensterlicht. Kamerawinkel/Beleuchtung/Clipping bei Bedarf nacharbeiten;
   statische frühere Aufnahme ist ausdrücklich nicht Abnahme.
3. 720p/1080p/1440p/Ultrawide + schmal, DE/EN, Keyboard/Pad/Maus,
   reale Save- und Fehlerzustände, Neu/Fortsetzen/Host/Join/Split,
   Abbruch, reduzierte Bewegung, Pause/Rückkehr, Beenden.
   Keine Pop-ins, schwarze Targetfläche, Doppelkatze, Doppelkamera, unter
   E341 aktivierten alten Buttons oder unzulässigen Welt-/Save-Start.
4. Menükosten messen, 30-Hz-Render und Quiet-Camera-Off belegen, Handover
   und Asset-Cleanup prüfen; keine fremden Gameplay- oder Audio-Owners.
5. E347/E341/E352/E250 bleiben bis echte Native-Abnahme offen.

Quellprüfung: rustfmt --edition 2024 --config skip_children=true --emit stdout
(nicht schreibend; nur Parse), git diff --check. Keine Tests ausgeführt.
