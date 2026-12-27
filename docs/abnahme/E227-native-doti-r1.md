# E227 Native Sichtprüfung R1 – technisch grün, optisch nicht abgenommen

Quellstand `ee2ece5b0a46557a76fcae26c05989616fc8770d`; eingefrorene EXE SHA256 `5209A10B347055752656F4AAE8C7257B704DB214FC51366B7586810CB2E7814B`. Kombinierte CPU-Suite: 607 bestanden, 0 Fehler, 13 die bestehenden gezielten Ignored-Probes. Tatsächlicher Vulkan-Adapter RTX 5080, drei getrennte markierte Review-Profile, Seed 42, 420 Frames, gleiche unveränderte Kamera/Assets/EXE. Logische 1280×720, physische 1920×1080 (150 % DPI). Erster Lauf mechanisch abgebrochen wegen tatsächlicher DPI und genau erfasstem fehlenden Epic-Vulkan-Overlay; der korrigierte Runner dokumentiert beide und lässt andere Fehler unberührt. Drei R2-Mechanikgates bestanden, Prozess jeweils Exit 0.

| Stufe | Rest Birke/Fels | Echtobjekte | bestätigter Abtrag | Gutschrift | PNG SHA256 |
|---|---|---|---:|---:|---|
| before | 8,413 / 8,799 m | keine | 0 m³ | 0 | C6EC6FADB42F137FC48CE90F4A720280B7EDFB9A5F5541C183824D4238A2625D |
| thin | 0,362 / 0,365 m | identische Kandidaten, 2 optische Marker, 0 sichtbare GLB | 204,947346 m³ | 6098,120581 | B9E331BF4CEF7F1B22A6BF15FA740A6E4D90BC50B3ED9AD23D898E99E42A0060 |
| released | 0 / 0 m | dieselben echte sichtbare `birch_a`/`stone_cluster` | 1446,628330 m³ | 43906,288400 | 628D405F902F333560A80F6F081EA2860CCA3006732509B70DDDA710CB0853B6 |

Die PNGs/Logs liegen unverändert beim lokalen eingefrorenen Review (Ordner `e227-native-ee2ece5-r2` im E227-Target-Ordner, `results.json` plus drei `view.png`). Reproduzierbar mit `tools/review_e227_mixed.ps1` und exakt passendem Frozen Build. Die Zahlen sind absichtlich erzeugte Review-Thermalimpulse aus der tatsächlichen Spielsimulation, keine normale Spielerprogression.

**Sichturteil:** NICHT PASS. An der Oberfläche stören große kantige Kachelstufen, die dünnen Eisdecken liegen tief in hart ausgeschnittenen Löchern; der freigelegte Schacht zeigt stark gezackte Ränder, unnatürlich senkrechte Glanzrippen und einen fast flachen grauen Boden. Die durchlaufende türkise Feldmarkierung ist das bestehende Zielfeld-Overlay, nicht automatisch ein Terrainspalt. Die sichtbare Birke und der Fels nach Freigabe und konsistente Identitäten sind echt. Die unter Eis berechnete optische Annäherung ist dagegen in diesem Bild noch nicht überzeugend sichtbar; die Szene belegt weder echte Transparenz noch die vollständige globale Eis-Kugel. Zweite Geometrie-/Materialiteration erforderlich. Keine allgemeine Framerate-, VRAM-, Audio-, Koop- oder visuelle Endabnahme.
