# E50 – Werkzeugton, bestätigter Zustand und Lifecycle

**Scope:** `src/audio/tools.rs`, Basis R25 `4c59cee` + vorhandene E51-Audio-Lifecycle-Helfer. Ausschließlich die lokale akustische Präsentation des fiktiven Spiels. Keine Änderung physischer / spielmechanischer Wirkungen, Auftau-/Trefferrechnung, Eingabe, Modelle, Kosten, Shader, Save, Netzwerkprotokoll oder Registrierungskeys. Bestehende 19 projektlizenzierte, nichtmusikalische WAVs bleiben unverändert; keine importierten Fremd-/Musikinhalte. `assets/audio/tools/CREDITS.md`: originale projektgenerierte Sounds, CC0-1.0; keine externen Samples.

## Konkrete Korrektur

- Vorher: Dauerquellen lasen `Players.using_tool` ohne tatsächlichen lokalen Menü/Kamera-/Gastverbindungszustand und konnten ihren alten Snapshot auffrischen. Jetzt gleicher echte Lifecycle-Gate wie E51: Solo-Pause stoppt alle eigenen Quellen, Hostmenü hält die Simulation und Partnerquelle weiter in Gang, lokale ausgehängte Eingabe/Sitz-/Kamerawechsel stoppt die eigene Quelle. Gastverlust, Staging und nicht fortschreitender bestätigter Volumenstand (>0,75 s Präsentationslease) stoppen kontinuierliche Quellen explizit; eine ältere Ticknummer verlängert die Lease nicht. Ein Snapshot ist niemals eine neue Zündung. Gültige bestehende Quellen werden mit demselben Player-Key weitergeführt, ein Werkzeugwechsel ergibt Existing-Mixer-Crossfade statt doppelter unabhängiger Stimme. Ungültige fremde Positionen sind stumm statt versehentlich lauter, nicht-räumlicher eigener Quelle.
- Der kurze Atem-Sound ist hörbare Anstrengung anhand des tatsächlich bestätigten gehaltenen Spielerzustands, selbst ohne neue Materialentfernung. Mindestabstand 0,58 s bei 0,520-s-Clip und ±6 % Pitchvariation; schnelles Loslassen/erneutes Drücken verlängert nicht dieselbe Stimme. Kein erfundener Materialkontakt, kein zweiter Ton auf lokale Action-Sendung. Eine eingeheilte gehaltene Pose ist zunächst nur Baseline.
- Einzelscrape verwendet ausschließlich die bereits vorhandene `StrikeEvents.latest.serial`-Ausgabe von `heat_tools::record_strikes`, danach im selben `SimSet::Output`. Kein zweites Ereignis durch Auswertung der letzten gehaltenen Auswahl oder durch Snapshot. Idempotenter Audio-Cursor, alte Seriennummern und alte beobachtete IDs lösen nicht erneut aus; Speicher für kürzlich beobachtete IDs auf 128 begrenzt. Bestehende Flugobjekt-IDs werden ausschließlich aus bestätigtem Zustand beobachtet. Eindeutige Kontakt-Sounds verwenden die real akzeptierte Positionsmetadaten und bei Volumen die tatsächliche präsentierte Oberflächenhöhe; keine neue Ziel- oder Wirkungslogik. Konservative Stille bei nicht sicher zuordenbarem historischen Gast-Ereignis. Es werden ausschließlich die vorhandenen Asset-Namen angesprochen.
- Nur Legacy-Flächenwelt: bestätigte `TickThaw.direct_m2`-Änderungen werden pro Ursache über alle Teilflächen vereint. Auto-Abschluss, Dev, nichtendliche oder fehlende Kontaktmetadaten erzeugen keinen Zischton; 0,11 s kurze Texturhaltezeit. E110 besitzt bereits den echten volumengeprüften Materialmix und dessen bestätigte Quittungen; kein generischer zweiter E50-Zischton auf der volumetrischen Spiegelbilanz.

## Protokoll7-Grenze (nicht verschleiert)

In der aktuellen **Volumen-Gaststrecke** überträgt `net/depth_sync.rs::apply_delta` den tatsächlich installierten Volumenstand und `TickVolume.receipt`, **nicht** das historische momentane `TickHits`/`TickThaw` oder `StrikeEvents`. `Projectiles`/`Players` sind bestätigte Zustandsressourcen, dürfen jedoch im Transport koaleszieren. E110s bestehender Kontaktframe besitzt tatsächliche Materialentfernung, nicht die genaue Identität eines transienten Werkzeuggeräusches. Daraus kann kein exakter fehlender einzelner Klang beim Gast rekonstruiert werden. `session::Replication::prepare_all` verlangt bei Protokoll7 exakt die registrierte Anzahl/Keys. Daher **keinen neuen verpflichtenden transienten Key** und keine stillschweigende Änderung des bestehenden Postcard-Formats; alte V4- und Protokoll7-Bytes bleiben unverändert. Das tatsächliche fehlende Gast-Ereignis ist ein klarer Restgate, keine vollständige E50-Abnahme. Für spätere abgestimmte Protokollerweiterung wäre ein zeitlich begrenzter, explizit opt-in kompatibler akustischer Ereigniskanal mit monotoner bestätigter Identität sinnvoll, ohne neue Gameplaydaten oder -authority. Keine allgemeine Aussage über die Korrektheit der physischen Spielsysteme aus diesen Audiotests.

## Medieninventar: tatsächliche lokale Dekodierung

Alle 19 Dateien via Python `wave` dekodiert: PCM16, Mono, 48 kHz, voller Framecount, kein Fullscale-Sample. Kurze Hashpräfixe und Dauer zur eindeutigen Zuordnung:

| Asset (ohne `.wav`) | s | SHA256 prefix |
|---|---:|---|
| atem | 0.520 | a593a7f6e3ac |
| bunsenbrenner | 1.300 | ae1b6e8bf4ff |
| doppel_unkrautbrenner | 1.300 | d111dce022cd |
| feuerstock | 0.190 | 95a7952a42e7 |
| feuerzeug | 1.300 | 72ef23ebbbc0 |
| feuerzeug_ignite | 0.150 | cc271d0099ad |
| flammenwerfer | 1.300 | 392fe209b45f |
| grosser_flammenwerfer | 1.300 | 2c8dc955f320 |
| ice_hiss | 0.850 | 4000ab865fd3 |
| impact_lava | 0.440 | 4a5337488cbe |
| impact_plasma | 0.260 | 87e1c753135c |
| impact_plasmaball | 0.600 | bb102a2b24cd |
| lava_gun | 1.300 | d05f720e3126 |
| lavawerfer | 0.350 | deeec4e669e0 |
| plasmagewehr | 0.170 | 42c2d342c9b3 |
| plasmapistole | 0.200 | 4d8d76fb2282 |
| plasmawerfer | 0.540 | 309b6d9dfbb5 |
| sturmfeuerzeug | 1.300 | 2b340e523e7d |
| unkrautbrenner | 1.300 | d057c8d5edbf |

Loop-Endpunkt-Sprung bei acht Dauerquellen 21–1620 ADC-Werte (normiert max. 0,04944), generisches Legacy-Zischen 1562; mediane benachbarte Sprünge der unregelmäßigen Klangtextur 46–1862. Diese Messung prüft Daten, **kein hörbares subjektives Nahturteil**. Bestehender Mixer startet/überblendet und erneuert den bereits laufenden Sink, keine neu generierten Plastikgeräusche oder Ersatzassets. Bei tatsächlicher Hörabnahme auffällige periodische Textur korrigieren, nicht allein anhand eines Zahlenwertes freigeben.

## Verifikation und Restabnahme

`rustfmt --edition 2024 --config skip_children=true src/audio/tools.rs`, `git diff --check` erfolgreich. 7 neue zielgerichtete CPU-Regressionsprüfungen im tatsächlichen ECS-Ausgabepfad/Audio-Cursor: Atem auf freier Fläche, schnelle Wiederholung, Lifecycle Menü/Sitz/Verlust/Wiederkehr, alte bestätigte Seriennummern, beschränkte akustische ID-Historie, Gast-Lease, ein tatsächlicher Legacy-Direct-Ereigniscluster mit explizitem Ablauf, fehlende fremde Position. Zentrale Ausführung `cargo test --lib --bins audio::tools` bzw. `e50_` zusammen mit den tatsächlichen bestehenden E51/E87/E110/E118/E119/E191/E238-Checks; **kein konkurrierender Cargo-/GPU-Lauf hier**. Bestehende alte E50/E87 Tests bleiben erhalten. Keine veränderte Gameplay-Funktion wird durch diese Prüfung getestet.

Native gezielte Hörroute: echte kurze Einzel-/Dauer-Klangfolge auf Eis und freier Fläche, Wechsel/Loslassen, beide realen Blickrichtungen und Distanz aus echten 2-Spieler-Aufnahmen, Verbindungsabbruch und Wiedereinstieg, Mischung einschließlich E110 und E51. Die vorher dokumentierten echten Teilaufnahmen (E104/E110/E225) sind valide Teilbelege, aber kein neuer E50-Vollbeweis. Protokoll7-Gasttransienten wie oben bleiben bis abgestimmter Lösung offen; E50 nicht als `erledigt` oder vermeintlich nur auf persönliches Feedback wartend markieren.
