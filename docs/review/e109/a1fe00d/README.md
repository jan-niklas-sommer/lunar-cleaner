# Native E109 Kontakt-/Sichtdiagnose: a1fe00d

- 27.12.2026 13:16 MEZ; tatsächlicher 1280×720-Frischstart, Seed 42, eigenes isoliertes Testprofil; Build `a1fe00d` SHA256 `05DE33AAF2A2D8E6FE86B17CA36CFCF687FD76362FF07094F46BA86F2FA24C5A`, Balancing `016C21ED0E94F6816C476869F8DA782630886903F9E3B52A1C6AA721AC51D1E0`. Nur Maschinenfall, Exit 0, 14,74s, keine Fehler/Timeouts. Die beiden Bilder sind die tatsächlichen Kameraaufnahmen, keine nachbearbeitete Ersatzdarstellung.
- Bewegung und aktueller Abtrag erneut bestätigt: Host 6,430m/s, 12,206m, 100 bewegte Arbeitsticks, aktueller neuer Direktabtrag, 1,85000L verbraucht. Helfer -3,299m/s, 42,186m, ein bewegter Arbeitstick, 0,0330m³ neuer Direktabtrag. Kein realer zweiter Client; Partnerursache bezeichnet nur den Solo-Setup-Graben.
- `ff8d781` prüft 11 untere Reifenpunkte je Rad (=44), die autoritative Position und tatsächliche dargestellte GLB-Wurzel jeweils gegen dieselbe aktuelle E97-Oberfläche, sowie E99s tatsächlich veröffentlichte sichtbare CPU-Dreiecke mittels radialer Front-Raycasts. Alle 44/44 Treffer je Szene. Tatsächlicher Renderroot stimmt mit SmoothFleet exakt überein (Abstand 0,000000m, Rotationsdifferenz 0,000000rad, Maßstab 1).

| Tatsächlicher kleinster Reifenabstand | Host R1 | Host R2 | Host R3 | Host R4 |
|---|---:|---:|---:|---:|
| Autoritative E97-Pose | +0,00089768m | +0,00089768m | +0,00089768m | +0,00089768m |
| Tatsächliche dargestellte Pose zu E97 | +0,00089780m | +0,00089776m | +0,00089759m | +0,00089755m |
| Tatsächliche sichtbare E99-Dreiecke | +0,00089783m | +0,00089781m | **−0,05910237m** | **−0,05910239m** |
| Kleinste Differenz Mesh minus E97-Abstand | +0,00000003m | +0,00000004m | **−0,059999997m** | **−0,059999947m** |

Die aus dem echten Modell abgeleiteten Anker stehen in `results.json` in Reihenfolge `[-1.29,-1.55]`, `[+1.29,-1.55]`, `[-1.29,+1.55]`, `[+1.29,+1.55]` (x/z mit positiver Vorwärtsrichtung). Zwei Räder treffen auf eine **genau 6cm zu hohe publizierte Geländefläche**, während die tatsächliche Physik und dargestellte Wurzel nicht im Eis liegen. Helfer in dieser Stichprobe: alle autoritativen und dargestellten Probeabstände positiv (Minimum 0,00000995m), alle veröffentlichten E99-Dreiecke am Probeort positiv (Minimum 0,000009998m), Mesh-zu-E97-Differenz unter 0,0000001m. Keine Aussage über die nicht abgetastete gesamte kontinuierliche Reifengeometrie. Bilder allein reichten nicht zur Unterscheidung; die Mesh-Abweichung ist damit konkret nachgewiesen. Geometrie-/Publikationsursache wird in E99 weiter untersucht. Kein kosmetisches Anheben oder Abschwächen der Kontaktprüfung.

**Keine visuelle Gesamt-Abnahme:** der reale E99-Mesh-Fehler muss behoben und an einer neuen tatsächlichen Fahrt nachgeprüft werden. E105-Abhängigkeit, Koop-/Wiedereinstieg und restliche Nachweise bleiben verbindlich.
