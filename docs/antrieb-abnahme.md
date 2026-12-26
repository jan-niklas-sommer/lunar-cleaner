# E85 – Straßenantrieb: Messwerte und Übergabe

## Vorher / nachher

Basis `9f55341`: G-Klasse und Unimog steuerten auf `Pedal × Höchsttempo`. Beschleunigung konstant 1,8 s von Null auf Höchsttempo, Bremsung bis Null in etwa 0,7 s; keine Gänge, kein durch das tatsächliche Drehmoment bestimmter Zug. Unimog grundlegend nur 8 m/s (gleich Sprint). Das neue Profil ist ein **Spielmodell**, keine Hersteller-Spezifikation: Drehmomentkennlinie, Masse, Rad, 6 Übersetzungen + R/N, Achse, Wirkungsgrad, Roll-/Luftwiderstand und begrenzte Zugkraft. Schaltpausen unterbrechen den Zug, Drehzahl folgt dem Zielgang, Pedal beeinflusst Last. Teillast schaltet früher, Rückschalten nur mit ausreichender Drehzahlreserve; Kickdown wird beim Übertreten der konfigurierten Lastgrenze ausgelöst, nicht in jedem Netzpaket.

## Reproduzierbare Getriebekernmessung

E85-Worktree, Daten aus `assets/balancing.toml`, exakt dieselben Kernfunktionen `RoadTelemetry::advance` aus `src/vehicles/gearbox.rs` im isolierten std-only Rust-Probe-Programm vor gemeinsamem Build (kein Bevy-/Liveanspruch). Jeweils Vollgas aus Stand bis 99 % der Sollgeschwindigkeit, danach volle Gegenpedal-Bremse bis Null. Alter Stand nach alter Formel mit alter Ausbaustufe, neuer Stand nach tatsächlicher Strecke der Integration. Ideale Arbeitsfläche Breite × erreichbares Tempo, ohne Wegverluste/Gasstopps. Alle acht Läufe erreichten Gangfolge N→1→2→3→4→5→6; nach Stillstand R ohne vorzeitiges Umkehren.

| Fahrzeug/Stufe | vorher m/s | vorher t99/Bremsweg | jetzt m/s (km/h) | jetzt t99/Bremsweg | ideale m²/s vorher → jetzt |
|---|---:|---:|---:|---:|---:|
| G 0 | 12 | 1,80 s / 4,00 m | 18 (64,8) | 5,13 s / 18,44 m | 0 → 0 |
| G 1 | 15 | 1,80 / 5,00 | 23 (82,8) | 6,57 / 29,99 | 0 → 0 |
| G 2 | 18 | 1,80 / 6,00 | 27 (97,2) | 8,00 / 41,13 | 0 → 0 |
| G 3 | 22 | 1,80 / 7,33 | 32 (115,2) | 10,27 / 57,55 | 0 → 0 |
| Unimog 0 | 8 | 1,80 / 2,67 | 13 (46,8) | 7,27 / 13,24 | 40 → 65 |
| Unimog 1 | 9 | 1,80 / 3,00 | 16 (57,6) | 9,33 / 20,04 | 54 → 96 |
| Unimog 2 | 10 | 1,80 / 3,33 | 18 (64,8) | 11,10 / 25,32 | 70 → 126 |
| Unimog 3 | 12 | 1,80 / 4,00 | 21 (75,6) | 14,40 / 34,30 | 96 → 168 |

Kontrafaktische alte lineare Bremse bei neuen Caps: 6,00 / 7,67 / 9,00 / 10,67 m (G); 4,33 / 5,33 / 6,00 / 7,00 m (Unimog). Damit ist die deutliche Bremswegverlängerung nicht nur Resultat höherer Geschwindigkeit. Beim Unimog ist der Basisbetrieb nun 46,8 km/h statt 28,8 km/h Sprinttempo. Die Fahrt muss vorausplanen; langsame Kurven und Versorgungsstopps bleiben nötig. Alte Saves behalten ihre ursprünglichen Tempo-Arrays; Getriebe wird passend zum gespeicherten Cap und Tempo rekonstruiert.

**Technisch vor Integration:** 3/3 direkte Kernregressionen bestanden: acht Gänge-/Brems-/Rückwärts-Szenarien; Teillast ohne endloses Hin-und-Herschalten, 0,1-s-Schritt gegenüber 3×1/30 s in Strecke und Tempo identisch, Wiedereinsetzgänge; Helfer bei 50 % Solltempo auf ±0,35 m/s. Zusätzlicher Bevy-Festtick-Test in `vehicles::flame::vehicle_supply_tests::fast_unimog_same_ice_lane_at_30_and_10_render_fps` vergleicht 1 bzw. 3 feste Ticks pro gerendertem Frame auf echten Eispixeln (Resultat erst nach zentralem Lauf behaupten). Replizierter flüchtiger Getriebestand `strassenantrieb`: Gang, Zielgang, RPM, Last, signiertes Tempo, einmalige Schaltnummer und verbleibende Schaltpause. Host rechnet, Gast liest; Save-Daten selbst bleiben Fleet plus Balancing.

**Noch zu bestätigen:** gemeinsam gebautes Spiel, tatsächliche Tacho- und Firing-Order-Klangkopplung, volle Fahrt/Schub/Gegenpedal und Helfer-/Gastfahrt auf sichtbarem Eis mit Kameraperspektive. Keine subjektive Fahrabnahme oder erfolgreiche Live-Koop-Probe aus dem Kernbenchmark ableiten.
