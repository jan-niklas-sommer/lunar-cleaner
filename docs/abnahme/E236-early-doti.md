# E236: Vier frühe Handmodelle – Integrationsnachweis

**Stand:** Teilpaket ab Main `922acf8`. Die vorhandenen vier Spielschlüssel verwenden in `src/models/early.rs` jetzt die GLBs aus `assets/models/e226/`. Das lokale Modell bleibt wie die beiden Startwerkzeuge auf der Nahstufe; nur die Partnerdarstellung wechselt mit der bestehenden Hysterese. Keine Änderung an Originalen, Greifposen, Effektpunkten, Animationen oder Spielregeln.

| Schlüssel | Dreiecke nah / mittel / fern | Partner-Schwellen (m) | Größte Ausdehnung auf LOD0 |
|---|---:|---:|---:|
| sturmfeuerzeug | 14.554 / 3.937 / 870 | 5 / 16 | 0,210 m |
| bunsenbrenner | 14.966 / 3.957 / 957 | 6 / 20 | 0,255 m |
| unkrautbrenner | 14.997 / 3.922 / 906 | 10 / 32 | 0,535 m |
| doppel_unkrautbrenner | 14.946 / 3.940 / 966 | 10 / 32 | 0,532 m |

Die Schwellen orientieren sich an der sichtbaren Ausdehnung, nicht an Spielreichweite oder Leistung. Bei 720 Bildzeilen und beispielhaften 60° vertikalem Sichtfeld entsprechen die Fernschwellen etwa 8–11 Pixeln für die größte Achse. Dies ist eine Projektionsrechnung, keine Spielaufnahme.

## Durchgeführt

- `python -B tools/models/lod_e226.py --check --audit sturmfeuerzeug bunsenbrenner unkrautbrenner doppel_unkrautbrenner`: alle zwölf Dateien innerhalb der Budgets. Keine überlagerten Dreiecke auf den exportierten Stufen. Die Zählung verdächtiger Kantenrichtungen ist je Modell auf allen Stufen identisch mit der Rohquelle (20/0/28/56).
- Zweiter frischer Export nach temporärem Verzeichnis und kompletter Binärvergleich: **12/12 bytegleich**, insgesamt **2.611.836 Bytes**.
- Die Grip-, Nozzle- und Gelenknamen sowie ihre lokalen Translationen stimmen zwischen Quelle und jeder Exportstufe exakt überein (5/5/5/6 Knoten pro Modell). Der feste rechte Ursprung und die bestehenden ein- bzw. zweihändigen visuellen Anker bleiben erhalten. Das ist kein visueller Bewegungsnachweis.
- Alle Nah- und Mittelstufen haben wie die Originale eine gemeinsame Bounding-Box-Gruppe. Auf der Fernstufe meldet das bestehende Topologieaudit für Sturmfeuerzeug fünf, für Bunsenbrenner vier getrennte Gruppen (statt jeweils einer). Größter AABB-Abstand einer Gruppe zur nächsten: 6,50 bzw. 3,09 mm. Der Hüllabstand ist **nicht** der exakte Meshabstand. Die beiden längeren Werkzeuge bleiben auf allen drei Stufen bei einer Gruppe.
- `rustfmt --edition 2024 --check src/models/early.rs` und `git diff --check` bestanden. Regressionsfall für tatsächliche lokale Slots, vollständige Partner-Tripel und stabile Schlüssel: `models::early::tests::echte_fruehe_modelle_binden_stabile_ids_und_nur_partner_lods`. Rust-Sammellauf und native Prüfung: zentraler Integrationslauf, hier nicht als absolviert behauptet.

## Offene Sichtprüfung

Staubfreie lokale Egoansicht und Partner in Ruhe und Bewegung, beide Wechselrichtungen und Nahaufnahme bei gleichem Blickwinkel prüfen. Besonders auf Silhouette/abgelöste kleine Teile bei den zwei genannten Fernstufen achten, außerdem auf Durchscheinen und Handkontakt beim Wechseln. Partnerdarstellung im echten Koop einschließlich Wiedereinstieg bleibt ein separater Nachweis.
