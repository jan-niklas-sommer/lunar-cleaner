# E107 – Regionale Natur: Belegkette und Headless-Koop

**Vorbereitete Teilabnahme, kein Ticketabschluss.** Ausgangsstand `7016d11` auf Basis des vereinbarten Übergabestands `4599482`. Unverändert: produktive Naturplatzierung, Assets, Terrain, Kontakte, Save, Netzwerk, Balancing und Registrierung. Einzige Einbindung ist ein reines Testmodul unter `#[cfg(test)]`.

## Bestehende native Sichtbelege (wiederverwendet)

- [Sechs tatsächlich gerenderte Regionen, Boden und Flug, Seed 42](../review/e104/d0aaec9/NATIVE.md): die 12 Biom-PNG-Referenzen mit ihren SHA-256 im [ursprünglichen Manifest](../review/e104/d0aaec9/biomes-result.json) abgeglichen; alle 12 stimmen. Für Nadelwald sind die dort bezeichneten `grove-` Bilder dieselben Dateien. Erkennbare Formen: dichte Kiefer, Küstenbirke, lichte Trockenkiefer, Hochgebirgsfels, Basalt und Pilzturm. Die isolierten kleinen Lichtungen sind **kein** Nachweis für großflächige Modellvielfalt. Kein neuer GPU-Lauf.
- [Gemischter Wald-/Gebirgssaum über die Felder 899 und 881](../review/e107/16009ac/MIXED.md), [Originalmanifest](../review/e107/16009ac/results.json): Vorher, Boden und Flug ebenfalls SHA-256-identisch (3/3). Zwei konkrete verschiedene GLB an derselben Grenze. Der Flugblick zeigt die Grube, aber verdeckt die Motive; ECS-Sichtbarkeit ist kein Pixelbeweis. Die diagonale türkise Linie im Bodenbild ist nach der [späteren E99-Untersuchung](../review/e99/bbfb512/README.md) eine gewollte Scanner-Markierung, **kein** Biomsprung. Wandfacetten und die grobe Fernansicht sind getrennte Terrain-/Sichtfragen. Die zuerst im alten Mischzonenbericht geäußerte Vermutung nicht als Naturbug weiterreichen.
- [Nativer lokaler Host/Gast und Wiederbeitritt](E104-koop-769cc64.md): acht übereinstimmende Boden-/Flugbeobachtungen derselben freigelegten Kiefer. Das ist keine neue Grafikabnahme der anderen fünf Arten und kein externer Zwei-PC-Test.

## Neu: echter Host, Gast, vollständiger Wiederbeitritt

Dateien: [isolierter Regressionstest](../../src/planet/e107_nature_regression.rs), [Testmodul-Einbindung](../../src/planet/nature_view.rs). Keine neue Abhängigkeit. Aus dem Projektstamm:

```text
cargo test --locked --offline --bin eisplanet e107_six_native_regions_and_ecotone_survive_host_guest_delta_and_fresh_rejoin -- --nocapture
```

Der Test öffnet eine lokale Koop-Sitzung an einem vom Betriebssystem vergebenen Port. Die acht im historischen Bildmaterial festgehaltenen Kandidaten werden unabhängig auf jeder Welt neu aus Seed/Profil/Manifest generiert, **nicht** kopiert oder eingesetzt. Nur auf dem Host räumt ein beschleunigtes, bewusst nicht spielzeitrepräsentatives Plasmaangebot über `VolumeRound::process` sieben Bereiche frei. Gast 1 erhält zunächst die unveränderte Eiswelt, dann die Änderung über den produktiven Transport. Eine unveränderte Snapshot-Epoche unterscheidet den echten Live-Delta-Pfad von einem unbemerkten Ersatzsnapshot. Nach bestätigter Trennung lädt eine neu erzeugte Gast-App dieselbe Welt über den Wiedereinstiegs-Snapshot.

Verglichen werden alle freigegebenen Records der berührten Felder mit ihren Gruppenschlüsseln, IDs, Modellen, Biomen, Maßstab, Drehung, Normalen und absoluten Bodenankern; die Bodenabfrage muss an jeder freigegebenen Wurzel exakt eisfrei sein. Die sechs Referenzobjekte und beide gemischten Nachbarobjekte müssen ausdrücklich vorhanden sein (kein leerer Gleichheitstest). Zusätzlich pro dominierendem Biom ein gemischter realer Hexrand mit mindestens zwei Anteilen > 5 %: Abfragen in verschiedenen Eigentümerfeldern, 0,1 mm auseinander, L1-Gewichtssprung < 0,001, gleiche Ergebnisse auf Host, Gast und Ersatzgast. An der festgehaltenen Wald-/Gebirgsgrenze wird der Abstand separat auf < 1 µm eingegrenzt.

**Ausführung bestanden:** zentraler kombinierter Headless-Prüfstand auf Basis `195e2ef` mit den zu integrierenden E107-Testdateien. 1/1 gezielter Test erfolgreich, 0 Fehler, 2,32 s, ohne GPU-Lauf. Tatsächliche Testausgabe:

```text
E107: 6 native biomes + 2 native ecotone IDs; 39 real released objects / 18 stable groups equal after delta + fresh guest rejoin.
```

Damit sind die deterministische Naturevaluierung, die sechs repräsentativen Klimagrenzfälle und der konkrete Mischbiom-Nachbarfall nach realer lokaler Deltaübernahme und frischem Gast-Snapshot technisch belegt. Der Test untersucht Records vor Instanziierung der GLB-Meshes; er ersetzt weder die historischen Bildbelege noch eine aktuelle visuelle Gesamtprüfung.

## Offene fachliche Grenzen

E105 ist ein echtes Abhängigkeits-Gate. Die 6+1 nativen Bildpaare werden nicht künstlich wiederholt; den alten geometrischen Befund nicht ohne aktuelle Sichtprobe als erledigt erklären. Sofern zum Abschluss ein aktueller Sichtbeleg fehlt, reicht ein eng gerahmter Blick auf die konkrete Mischlichtung ohne Verdeckung im aktuellen Kernteam-Build. Kein GPU-Benchmark und keine Vollserie. Kein Urteil über zwei physische Rechner, LAN-Latenz oder sämtliche möglichen Regionen/Startseeds.
