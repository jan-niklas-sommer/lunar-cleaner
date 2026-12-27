# E99 Native-Nachprobe 50b13d4

Frozen `50b13d4` EXE SHA256 `F9AF78C2F5B63E63E3881FFB5EEFE8C8052FC34029133D381A85E4BA4A36C9F4`. Seed42, isoliertes echtes Solo-Volumen, RTX 2070 SUPER. Scanner und Graben, 720p Rich/Cheap vier echte native Aufnahmen mit je 900 Frames. Alle Exit0, keine Shader-/Gerätefehler, 668.605411m³ realer Abtrag und 23470.316863 direkter Ertrag unverändert. p50 13.226–13.295ms; p95 15.128–15.456ms. Keine isolierte GPU-Pass-Messung.

## Tatsächlich verbessert

- Graben bleibt weitgehend ruhig, echte Schichten und Adern sichtbar, keine großen grauen Keile/Offenstellen im Rückwall. Rich/Cheap gleiche Material- und Mesh-Basis.
- Scanner alter dunkler Strich (310/382) weg. Reale native Ray-Probes belegen bei 310/382 und 305/381 echte Snow-Oberfläche 5412mm; Radiusfehler nur +0.0000206 / +0.0000301m. Alte weiße Fleck-Probes 815/573 und 817/573 echte Snow-Oberfläche mit +0.000704/+0.000646m. Nicht mehr der technische UV-Tiefenmarker 1e6. Messung bei denselben Original-Pixeln wie b01475f, nicht idealisierter Renderer. 927 sichtbare eindeutige Feld- und 64 exakte Kachelbesitzer, keine doppelten, ein versteckter, dirty=0, max. Ankerfehler 0.0000817m.
- Luminanz pixel 310/382 111.4→200.8, 815/573 222.6→195.3. Kein Photoshop/zusätzlicher Deckel, die genaue echte Hintergrundkante trifft die physische Kolonne.

## Verbleibender Nachweis, kein Abschluss

Die Zipper-Zacken sind weiterhin physische dünne Schnee-Auftritte der 428mm natürlichen Makroschicht, keine Lücke. Neue Steigungsnormalen allein erhöhen einzelne helle Pixel sogar um 2–7 (gleicher Nebenschnee). Ein Restfleck nahe 869/593 trifft nun echten Schichtwall des groben 0.4m Blocks ohne 1e6 Marker, aber -0.168m Radiusversatz zur echten Kolonne. Das ist eine sichtbare grobe Lokalisierung einer realen Stufe am nahen Exact/Coarse-Rand. Nächster Fix `cc72649` (+ `8b00aa2`): innerhalb des unveränderten 64-Kachel-Limits höchstens acht reale nichtuniforme Near-Guard-Kacheln für korrekte Nahsicht, natürliche dünne unveränderte Schneehaut optisch weich mit tatsächlicher Schichtdicke statt überheller Riser; restliche Schichten/physische Geometrie unverändert. Erneute native Probes und tatsächliche bewegte Flugsequenz (`4240967`) erforderlich. Separater Produktionsfix `8301365` priorisiert realen lokalen Detailed-Field-Boden bei niedriger Kamera nach Verlagerung, nicht als Screenshots-Fallback.
