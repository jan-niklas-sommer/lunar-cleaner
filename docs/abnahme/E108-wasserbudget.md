# E108: Freigelegtes Wasser hinter vielen trockenen Änderungen

Vorheriger Stand: `7016d11`, enthält den Übergabestand `4599482`. Zwei
Auswahlstufen begrenzten die nach Entfernung sortierten **geänderten**
Kacheln auf 96: die Grobfeld-Suche und die gemeinsame Grob-/Feinauswahl.
Die eigentliche Wassergeometrie wurde erst danach geprüft. Eine freigelegte
Senke hinter 96 näheren, nur angekratzten Kacheln fiel so auf Dauer aus
der Auswahl, auch bei ruhender Kamera. Der normale kleine Küstenprüfstand
hatte weniger als 96 nasse Kacheln und konnte den Fehler nicht zeigen.

## Änderung und Schnittstelle

- `src/planet/coast/render.rs`: Pro publizierter Terrain-Revision bleibt
  das Ergebnis der Wasserprüfung erhalten, auch wenn sie kein Mesh ergibt.
  Nur wirklich dargestelltes partielles Wasser kostet einen der 96
  Darstellungsplätze. Untersuchte trockene Kacheln verbrauchen keinen.
  Neue belegte Flächen verdrängen bei Bedarf die weiter entfernten. Eine
  ältere, gültige Wasserfläche bleibt bei einem ausstehenden Ersatz sichtbar.
- Lokale Grobsuche unverändert innerhalb 64 m in höchstens acht geladenen
  Feldern; Metadaten können jetzt mehr als 96 **Kandidaten** enthalten.
  Pro Frame höchstens 96 neue Teilkachel-Prüfungen, zwei Teilmesh-Bauten
  und ein eigener abgeschlossener Feldbau. Die Feindarstellung hat weiterhin
  Vorrang vor der groben. Keine Budgeterhöhung für dargestellte Wasserflächen.
- Keine Änderungen an Shader, Licht, Eisgeometrie, Werkzeugen, Wasserstand,
  Tiefenspeicher, Bewegung, Kollision, Netzwerk, Bilanz oder Speicherung.
  Das E229-Thema Nachbarinvalidierung und dessen spätere Messungen bleiben
  beim Kernteam; das hier behebt nur den Wasser-Auswahlfehler.

## Reproduzieren, ohne GPU

`src/planet/coast/water_budget_test.rs`: Produktionsprofil, Seed 42,
echte regionale Küste. In einer unter dem Meeresspiegel liegenden Zelle
ist der Boden vollständig freigelegt; 104 nähere Kacheln enthalten genau
eine um einen Millimeter angeschmolzene **nicht** freigelegte Zelle. Der
Test prüft beide echten Bevy-Owner-Wege (nur Grobfeld, dann Feinmeshes),
zwei Kamerapositionen und die Anzahl der veröffentlichten Wasser-Entities
einschließlich auflösbarem Mesh-Handle. Er verwendet weder ein gerendertes
Vergleichsbild noch eine erfundene Nassmaske.

```text
cargo test --locked --offline -j 2 --bin eisplanet planet::coast::
```

**Gemeinsamer Headless-Integrationsprüflauf `195e2ef`: 13/13 Küstentests
bestanden, 0 Fehler, 0,07 s Testlaufzeit.** Darunter
`farther_wet_surface_survives_more_than_96_nearer_dry_revisions` und die
bestehenden Prüfungen zu LOD-Übernahme, geschütztem Startbereich,
verbliebenem Eis, Eintauchen, Nebelwiederherstellung, Dampf und Ablauf.
Die Zeit ist die Testlaufzeit, kein Spiel- oder Renderbenchmark.

## Vorliegende Bildbelege, keine neue native Messreihe

| Prüfpunkt | Tatsächlicher früherer Beleg |
|---|---|
| Flug, Boden, 46°/12° Licht; 45 Wasser-Meshes auch im Flug, 1,377 m erhaltenes Randeis | [Bilder und Messungen b5208d7](E108-native-b5208d7.md) |
| Tiefe → Waten → trocken; optischer Unterwassernebel verschwindet am Ufer | [Bewegungsfolge b01475f](E108-native-b01475f.md) |
| Normaler heißer Treffer mit sichtbarer aufsteigender Dampffahne; getrennt bestätigte kurze Ablaufspur | [Steam und Runoff d0aaec9](E108-native-d0aaec9.md) |

Die älteren Fotos sind keine neuen GPU-Bilder der 105-Kachel-Regressionsszene.
Keine neue Aussage über Bildraten oder P95/P99. E108 bleibt über E107 und
dessen E105-Abhängigkeit an die tatsächliche Abnahme gebunden.
