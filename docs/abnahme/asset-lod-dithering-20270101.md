# Asset-LOD-Dithering: gemeinsame E256/E250-Abnahme

**Basis:** `863f1bbe`, natives Waldplanet-Spiel. Das ist eine Prüfanleitung mit kleinem Offline-Orakel, **keine bestandene Sicht-/Performanceabnahme**. Aktuellen Feature-SHA, Buildprofil, Startflags und tatsächlich freigegebene Assetgruppen vor dem Test ergänzen. Keine weitere Renderpipeline, Simulation oder zusätzliche Prüfsuite auf Jans PC.

## Was bereits getrennt existiert

| Eigentümer auf dieser Basis | Tatsächlicher Umfang, kein universeller Settings-Regler |
|---|---|
| `global_decor_stream::DecorSettings::globe_preview` | Vegetation 16/45 m, ±3 m Hysterese; Dorf 45/90 m, ±6 m. Eintritt/Austritt 140/160 m. Das sind Auswahl-/Residenzwerte, nicht automatisch Materialüberblendungen. |
| Native Flora/Dekor (`forest_session_decor_fade.rs`) | Originale freigegebene Steine/Totholz und ausgewählte ferne HD-Kronen, nicht jede gefrorene/animierte Baumstufe. Ausgewogen max. eine aktive Krone, High bis zum Gesamtbudget. Die bekannte Zeitpalette liefert 32 feste Range-Werte für 16 4×4-Phasen, keine kontinuierliche Transparenz. |
| HD-Fahrzeuge (`fleet/art_lod_fade.rs`) | Kanonisches 60/140-m-Modell mit ±4/8 m, besetzter Sitz erzwingt LOD0. Der zusätzliche zeitliche Blend auf dieser Basis betrifft den geprüften **geparkten**, fernen Solo-Fall, inklusive genau einer Original-Glasscheibe, nicht laufenden Flug oder Gast. |
| Roboter (`examples/support/robot_visuals.rs`) | Bereits native paarige Distanzbänder: klein 5–7/12–15 m; groß 10–14/24–30 m. Kein weiterer zeitlicher Fade obendrauf. |
| Objekteisschale (`ice_shell/material.rs`, `assets/balancing.toml`) | Eigener Nah-/Fern-Pass auf gleicher Geometrie, nah ab 6/10/15 m + Blendbreite 4/6/8 m je Profil; Ende 10/16/23 m. Kein Casting/Prepass in diesem Material. Keine zweite Sichtbarkeitsrange auf dieselbe Primitive schreiben. |
| Homebase/Werkzeuge/Gebäude | Existenz von GLBs oder historische Studio-Screenshots sind kein produktiver LOD-Nachweis. Je Familie aktive Auswahl, echte gebundene Meshes und Trefferpfad prüfen; ein reines LOD0-Modell klar als „kein LOD-Wechsel vorhanden“ zählen. |
| Terrain/Schnee | Separater E256-Owner für beweisbar pristine Paare. Laufende GPU-Schmelze nicht hier überschreiben. Terrain-/Objektübergänge dürfen sich weder Ranges löschen noch Renderzustand streitig machen. |

Bisherige Prüfgrenzen in [Decor](E256-decor-dither.md), [Fleet](E256-fleet-lod.md), [Terrain](E256-terrain-dither.md), [Profilen](E256-graphics-profiles.md). Die Sonnenschattenweiten 80/110/140 m sind **keine** Objekt-LOD-Weiten. Ein Grafikprofil darf optische Reichweite und Budget ändern, niemals kanonische Spawn-IDs, Kollision, Wärme-, Eis- oder Geldzustand. Für zukünftige Settings: Distanz/Projizierte Größe für jeden Assettyp mit Min-/Max-Band und Hysterese kalibrieren; keine pauschale Multiplikation der Spielresidenz. FOV und Splitscreen mitprüfen.

## Eine kurze native Route statt vieler Builds

Gleicher Binärstand, Seed, Pfad, Grafikprofil, Kamerawinkel, Auflösung und Geschwindigkeiten. Zuerst kanonischer Handoff ohne Fade als Vergleich, danach Feature. In beiden Richtungen **auf Augenhöhe in Bewegung** durch Baum, Dorf und zu einem geparkten Fahrzeug. Bremsen mitten im Band, zurücklaufen, Kamera rasch drehen, dann schnell durch zwei Grenzen fahren/fliegen. Captures/Video vor, im und nach dem Übergang; **nicht** allein Screenshot vom Endzustand. Statische Prüfbilder ohne TAA/MSAA separat, tatsächliche Zielqualität mit zeitlichen Effekten eingeschaltet. Host/Gast müssen nicht die gleiche Grafikstufe, wohl aber gleichen Spielzustand haben.

| Prüfung | Beobachtung / Fehlerkriterium |
|---|---|
| Bereitschaft und Umkehr | Kalter GLB-Cache, verzögertes Ziel, dann LOD0→1→0 und LOD0→2. Altes vollständiges Modell bleibt bis zum echten Ersatz. Keine leeren Frames, kein neutraler Rig, kein drittes sichtbar gebliebenes Modell. Phase darf kein sichtbar dunkles/helles Pulsieren verursachen. |
| Ortswechsel / Einstellungen | Weltwechsel, Rebase, Fokus-/Qualitätswechsel und Teardown mitten im Fade: nur Eigentümer-Leases zurücknehmen, kein Wegputzen inzwischen fremder Ranges, kein verwaister Mesh-/Schattenpass. |
| Mehrere Ansichten | Zwei aktive Viewports: gegensätzliche Blickrichtungen/Distanzen und ein einzelnes sichtbares Objekt erleben. Bei nicht unterstützter Konstellation sicheren Handoff **als Fallback, nicht als bestandenen Blend** melden. Keine gegenseitige Entfernung des Modells. |
| Material/Schatten/Komposition | Schnee/Blätter (Alpha-Cutout), windbewegte Kronen, Glas, Eis (Nah/Fern), opakes Blech, betroffene Custom-Materialien bei Sonne und vor hellem Himmel. Kein Mesh verschwindet nach Rückgabe der Range; Materialkomponente nur bei Wechsel der Shader-Spezialisierung markieren. Kein Schattenblitz/Doppelcaster und keine doppelte AO im Ortswechsel; Stock-Schatten-Dither nicht ungeprüft voraussetzen. |
| Picking und Simulation | Mit Hauch zweifach denselben Ast bzw. dieselbe Tür anvisieren, Fahrzeug/Maschine benutzen. Selektions-ID, Trefferposition im bestehenden Toleranzbereich, Wärme-Receipt, m², Wallet, Animations-/Arbeitszeit bleiben gleich. Altinstanz rein optisch; kein zweites Hit-/Audio-/Emitter-Ereignis. |
| Last/Lebensdauer | Nahaufnahme ruhend, viele Paarwechsel beim Gehen, danach ruhend. Frametime-P50/P95/P99, aktive Paare, Draws, Material-/Range-Anzahl, GPU-Zeit und VRAM vorher/nachher auf gleichem Build angeben. Kein Preis pro *aller* Weltmeshes bei null aktiven Wechseln, keine neuen Materialhandles pro Frame; Lifetime-Range-Katalog auch nach Wiederholungen strikt begrenzt (Uniform-Fallback 64). Mehrfach zusammen: Roboter + Eisschalen + Dorf/Flora/Fahrzeug. Nur tatsächliche Messung als Speedup ausweisen. |

### Optionaler genauer Pixelcheck (vorhandenen Debug-/RenderDoc-Capture verwenden)

`python -B tools/qa/asset_lod_dither_test.py` führt drei kleine Orakel-Selbsttests aus. Optional `--engine PFAD_ZUR_bevy_pbr-0.20.1` prüft zusätzlich die Zellenmatrix und Diskretisierungs-/Discard-Regeln **gegen den installierten Originalshader**; das ist kein GPU-Lauf.

Für eine geeignete opake, ausreichend große Primitive aus einem festen Renderzustand: tatsächliche Darstellungsmaske des alten/neuen Originalmeshes einmal voll und einmal in derselben Blendphase auslesen (z. B. isolierte Draw-Replays; Szene, Transform, Projektion, Cutout, Viewport **identisch**). Vier lineare binäre Graustufen-PNG, 255 = abgedeckt, keine Farbscreenshots, keine Tiefentests gegen das jeweils andere Paar, keine Nachbearbeitung/MSAA. Für ausgeschnittene Rechtecke `--origin X Y` mit dem linken oberen Fragmentkoordinaten-Ursprung im tatsächlichen Framebuffer übergeben. Erforderlichen K-Wert aus dem tatsächlichen Shaderlevel beziehen; nicht aus Aufnahmezeit schätzen.

```text
python -B tools/qa/asset_lod_dither_test.py --masks old-full.png new-full.png old-phase.png new-phase.png --phase 8 --origin 0 0
```

Erwartet: `holes=duplicate=wrong_old=wrong_new=0`. Bei unterschiedlicher Silhouette wird jede Seite gegen **ihr eigenes** Vollbild verglichen. Echte Überdeckung muss alle 16 Ränge enthalten, eine leere Aufnahme besteht nicht. Fehler in der Schablone → Exit 1; ungeeignete Eingabe → Exit 2. Nicht auf transparente Farbpixel, Wind von verschiedenen Frames, TAA-Finalbilder, Schatten- oder Masken mit mehreren unterschiedlichen Shader-Leveln anwenden. Ohne geeigneten Draw-Capture: „Pixelbeleg offen“, keine simulierten Masken als Spielergebnis verkaufen.

### Was nach diesem Pass lohnend wäre (Vorschlag, nicht implementiert)

Ferne Gruppen hoher, komplexer Bäume als erste **Impostor-Probe**, gegen das billigste vorhandene 3D-LOD im echten Dorf-/Wald-Fahrpfad messen. Mehrere Azimut-/Höhenansichten oder räumlicher Ersatz, justierte Silhouette, korrekte lokale Höhenachse auf der Kugel und Sitzungseiszustand. Große undurchsichtige Häuser haben billige Dach-/Fassadenmeshes: zuerst dieses grobe 3D testen, nicht auf Verdacht eine flache Karte. Keine Impostors für Sitz/Kollision, nahe bewegliche Teile, aktive Schmelze oder die große UFO-/Eis-Silhouette ohne besonderen Nachweis. Echte Verdeckung/Tiefen, Ränder im Gegenlicht, Atlas-VRAM, Fragment-Overdraw zwischen dicht überlappenden Bäumen, Nacht-/Tageslicht, Eis→frei und saubere Überblendung bei seitlicher sowie hoher Kamera gegen Mesh-Lösung vergleichen. Nur wenn gemessene Gesamtzeit **und** Bildqualität überzeugen, separat integrieren.


## Doti-Quellkandidat (01.01.2027)

- Gemeinsamer unveränderlicher 32-Werte-Palette (16 Phasen) und gemeinsamer 240-ms-Smoothstep; maximal 46 bekannte Lifetime-Werte einschließlich Eis, Roboter und Legacy-Felsbänder unter dem 64-Werte-Fallback. Gültige native LOD-Owner dürfen nun gleichzeitig laufen. Exakte aktive Lease, Entität, Mesh/Material und Phase statt bloßer numerischer Gleichheit; Pipeline-Spezialisierung beim Ein-/Austragen, nicht pro Phase.
- Natur: verifizierte ruhige originale niedrige Pflanzen und HD-Kronen, echte aktuelle Bandgrenzen, dicht begrenzte Vorauswahl und O(log N)-Zugriff auf veröffentlichte Decor-IDs; kombinierte aktuelle Frost-/Eis-/Eiszapfenfreigabe. Bewegte/überfrorene oder nicht ausreichend bereite Modelle fallen weiterhin atomar zurück.
- Statische Gebäude und V2-Props: beobachteter tatsächlicher gestageter Scene-Wechsel und vorheriges sichtbares Original; keine zweite Hausautorität oder Kopie der Frost-/Eisphysik, nur referenzierte visuelle Primitive. Drei Paare, höchstens 320 Überblend-Draws. Inventur sechs originaler Hausfamilien 107–142 Draws je LOD, größtes benachbartes Paar 283. Aktive Animation, spezielle/aktive Eishaut, transparente/unbelegte/zu große oder unwitnessed Wechsel bleiben atomar. Station LOD0 unverändert.
- Lokale geparkte HD-Fleet und Guest-Ansicht des bestätigten Host-Fahrzeugs: ein kanonischer Sitz/Arbeitszustand, alter Render-Only-Rig mit gleicher Gelenkprobe, keine zweite Treffer-/Audioquelle. Roboter haben native Distanzbänder; ausgerüstete Handwerkzeuge LOD0. Avatare und bewegte lokale Fahrzeuge nicht als vollständig abgedeckt behaupten.
- Pristine Mid/Far Gelände-Paar: ausschließlich bestehender Presenter, kein GPU-Schnee-, CPU-Lease-, Terrain-Authority- oder Spielstandseingriff. Alte und neue Meshes mit exakten veröffentlichten Range-Leases.
- Bestehendes explizites FOREST_GRAPHICS_PROFILE_CANDIDATE=1 bleibt erhalten. Low, mehrere Kameras sowie nicht hinreichend geprüfte Frost- und Bewegungskonstellationen bleiben teilweise atomar; kein Claim für universelles Dithering, keine automatische Release-Aktivierung.
- Statische Prüfbefunde: 50.176 per-pixel XOR-Prüfungen gegen die installierte Bevy 0.20.1 Shader-Schablone, 32 feste Werte, 3/3 separate Python-Orakel-Tests; unabhängige Rust-Syntaxprüfungen. Kein Cargo-/GPU-/Windows-Gameplay-Test und kein gemessener FPS-Gewinn.

## Folgeoption: optische Qualitätsstufen & Impostors

Der Bestand nutzt für Flora 16/45 m und ±3 m sowie Dorf 45/90 m und ±6 m. Kein vorhandener Natur-Impostor-Atlas; der alte Tiefen-Voxel-Impostor ist verworfen. Einstellungen dürfen nicht die physische HD-LOD0-Kontaktgarantie (Flora mindestens 13 m), gemeinsame Koop-Contact-Coverage, kanonische IDs, Schmelzflächen oder Weltprogression reduzieren. Grafische LOD-Bänder und Distanzbudget getrennt vom physischen Auswahlpfad; UI an bestehendes Low/Balanced/High, keine zweite Einstellungsquelle. Erste Probe: nur weit entfernte komplexe Waldgruppen/Steine, mehrfach von verschiedenen Azimuten und Höhen vorgebackene Original-Textur + Tiefen/Normalen, korrekte lokale Up-Achse, klarer und vereister Zustand getrennt; MeshLOD2 als Fallback. Häuser bevorzugt grobe echte 3D-Silhouette. Gemessene Fragmentlast, VRAM, Drawcalls, Wind/Beleuchtung und sichtbare Parallaxe auf identischer Route gegen bestehende GLBs prüfen. Keine Implementierung dieses Folgeexperiments in diesem Kandidaten.

Kernteam integriert und führt den echten bewegten Sicht-/GPU-/Koop-Test auf dem kombinierten Stand aus; erneute E256/E250-Abnahme bleibt offen. Keine vollständige Produktfreigabe aufgrund dieser Quelle.
