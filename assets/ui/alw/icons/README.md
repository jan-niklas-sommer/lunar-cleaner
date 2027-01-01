# E346 – Modellreferenz und Einzelicon-Produktion

Art Direction: Das am 31.12.2026 um 17:15 vom Auftraggeber freigegebene `masters/feuerzeug.png` ist der Stilanker (taktile handgemalte Materialtiefe, Lichtkanten, warm/kalt, ruhige Silhouette, transparente PNG). Jedes konkrete Spielobjekt erhält **eine eigene** Illustration auf Basis des aktuellen tatsächlichen Modells. Nie die alten prozeduralen Katalogbilder als verbindliche Modellreferenz verwenden; ihre Originale bleiben nur Fallback bis zur Einzelprüfung. Kein Sprite-Sheet, keine Massen-Generierung, keine Kopie eines Tool-Icons mit anderer Farbe.

## Reale Werkzeugreihenfolge und Referenzen

Die folgenden 14 tatsächlichen IDs stammen aus `src/forest_planet/preview_economy.rs` CATALOG. Die 13 physischen Geräte haben jeweils `art/werkzeuge/<id>/vorschau.jpg`, `art/werkzeuge/<id>/<id>.glb` und das tatsächlich registrierte `assets/models/e226/<id>_lod0.glb`. Modellvisualisierung vor Generierung prüfen. Nur die rein visuelle, fiktive Spielobjekt-Silhouette übernehmen.

| Produktionsreihenfolge | ID | Visuelle Modellmerkmale | Stand |
|---|---|---|---|
| 01 | feuerzeug | Rot-orange Rundkörper, cremefarbener Fuß, grauer Kopf, Kupferdüse, dunkler Griff | durch Jan persönlich freigegeben |
| 02 | sturmfeuerzeug | Türkiser Zylinder mit dunklen Ringen und Punktgriff, orange-randiger Käfig, bronzefarbener Knopf und Zugring | Einzelprüfung bestanden |
| 03 | feuerstock | Zwei eigenständige Gegenstände: unregelmäßig cremefarben gebänderter Stein mit Gürtel/Metallschnalle, dunkler geschwungener Stahl mit oranger Rolle | Einzelprüfung bestanden |
| 04 | atem | Kein gehaltenes Objekt, echte Winterfigur im Profil mit sichtbarer weiß-blauer Atemwolke | Einzelprüfung bestanden |
| 05 | bunsenbrenner | gedrungene Creme-/Goldform, bernsteinfarbene Flasche, brauner Griff und rote Schlaufe | Einzelprüfung bestanden |
| 06 | unkrautbrenner | langer schlanker Stab, flacher orange eingefasster Kopf, grüne Form und brauner Griff | Einzelprüfung bestanden |
| 07 | doppel_unkrautbrenner | zwei orange eingefasste Köpfe, Y-förmiger grauer Rahmen, doppelte türkise Zylinder auf gelbem Träger | Einzelprüfung bestanden |
| 08 | flammenwerfer | rot-orange gerundete Kapsel, großer Kupfertrichter, Goldakzente und cremefarbene Finnen | Einzelprüfung bestanden |
| 09 | grosser_flammenwerfer | großer türkiser Kessel, Messingringe, großer silberner Trichter mit orangefarbenem Rand | Einzelprüfung bestanden |
| 10 | lava_gun | magentafarbene kompakte, verjüngte Form, cremefarbener Konus und korallige Leuchtkante | Einzelprüfung bestanden |
| 11 | lavawerfer | eigene grüne breite Form, dunkler Vulkanstein-Konus mit orangenen Lava-Rissen | Einzelprüfung bestanden |
| 12 | plasmapistole | kleine blau-creme-messingfarbene Retro-Sci-Fi-Silhouette mit cyanfarbenem Leuchteffekt | Einzelprüfung bestanden |
| 13 | plasmagewehr | längliche bronze-goldene Retro-Silhouette, doppelte Cyan-Kreise, kupferne Zierformen | Einzelprüfung bestanden |
| 14 | plasmawerfer | gelbe breite Form mit türkisfarbenen Lichtfenstern, helle Kugel zwischen geschwungenen dunklen/goldenen Streben | Einzelprüfung bestanden |
| optional | jetpack | aktuelles E240-Modell gelber Pack, rote Schneeflocke, türkise Seitenpods, braune Gurte | offen: ImageGen-Limit erreicht; bestehendes Icon bleibt aktiv |

Sonderreferenzen: Atem aus `art/claude-cozy/figur/review/kopf.jpg` und echter Atemwolke `docs/abnahme/global-materials/breath-000.png`. Keine Tauchermaske, kein erfundenes Handgerät. Jetpack aus `art/claude-cozy/infrastructure/equipment/jetpack_lod0.glb` und `art/claude-cozy/infrastructure/review/equipment/jetpack_vergleich.jpg` (E240), nicht altes graues Icon.

## Abnahmekette

1. Aktuelle Modellreferenz und bestätigten Stilanker visuell kontrollieren. Nur **ein** Motiv generieren, keine anderen Bilder parallel generieren.
2. Transparenten Master und originalen Quellstand sichern. Bei Bedarf ausschließlich proportional zuschneiden/normalisieren für vergleichbare optische Größe; keine Verzerrung oder nachträglich erfundene Teile.
3. Einzelprüfung Modelltreue, Silhouette, Material, Hell-/Dunkel-Kontrast und reale 32/64/96/192-Pixel-Größe. Details dürfen klein vereinfachen, Silhouette muss erkennbar bleiben. Falls schwach: dieses Motiv iterieren, nicht das nächste anfangen.
4. Einzeln freigegebenen Master als `masters/<id>.png`, echte RGBA-Resizes 64/96/192 als `raster/<id>-<size>.png`. Exakte Alias-ID in `approved-aliases.txt` und Runtime-Manifest aktualisieren (Master und alle drei Raster müssen vorhanden sein). Nie eine ungesehene oder pauschale ID aktivieren. Vor Freigabe bleibt das vorhandene Originalicon aktiv.
5. Native UI-Gesamtprüfung E352 gebündelt auf Lasses Rechner; keine separate GPU-/Cargo-Abnahme pro Icon. Einzelillustration und technische/native Abnahme sind getrennt.


**Einzelprüfung 02 – Sturmfeuerzeug:** Originalmodell `art/werkzeuge/sturmfeuerzeug/vorschau.jpg`, optisch einzeln gegen den durch Jan bestätigten Feuerzeug-Stil bei 32/64/96/192 Pixeln auf hellem und dunklem Grund geprüft. Master 1254² RGBA, normierte optische Höhe 1123 px (identisch zum Stilanker), SHA-256 `3e96c65aada286e9855d91acc25f0ed5dc2de385ab43e0691f6b821903eaf62e`. Originalbild vor rein proportionaler Normalisierung separat gesichert, SHA-256 `16b5dacdaa40c5b9ca7026801c29f01a912f4df3e09ae443c8cd67ad913fe060`. Alle drei Laufzeitraster proportional aus dem freigegebenen Master. Freigabe durch Doti-Einzelprüfung, keine pauschale Bankfreigabe.

**Einzelprüfung 03 - Feuerstock:** Originalmodell `art/werkzeuge/feuerstock/vorschau.jpg`, beide eigenständigen Gegenstände einzeln visuell gegen den durch Jan bestätigten Feuerzeug-Stil bei 32/64/96/192 Pixeln geprüft. Normierter Master 1254² RGBA, SHA-256 `a6c3bf2e2ba06783fb11992ebb2a17a7c7835fea998d0611ec418e8c0225f57c`; originaler unnormalisierter Bildstand separat gesichert, SHA-256 `d60cb2519a6873fe9e2fe5bd0c1267e63703788e26c7563166d25dc2b4979347`. Alle drei Laufzeitraster proportional aus dem freigegebenen Master. Genau zwei 8-zusammenhängende Alphakomponenten (Schwellwert 128) im Master und in allen Laufzeitrastergrößen nachgewiesen. Freigabe durch Doti-Einzelprüfung, keine pauschale Bankfreigabe.

**Einzelprüfung 04 - Atem/Hauch:** Reale Figurenreferenz `art/claude-cozy/figur/review/kopf.jpg`; stilisierte Atemwolke als dekoratives Motiv (keine echte Screenshot-Referenz fuer die Wolke); einzelne Illustration durch Doti gegen Jans bestätigten Stil visuell geprüft. Normierter Master 1254² RGBA, SHA-256 `9c08e64984cd0e32d67b585d51b4639a82869b5bb2f2be6521d754ee25f7bc49`; unnormalisierter Originalbildstand separat gesichert, SHA-256 `4f68bb805d8e801f3785d185bb2b35d3f132f7e1c1f09fe284c6b6bab60e8e80`. Alle drei Laufzeitraster proportional aus dem freigegebenen Master; keine pauschale Bankfreigabe.

**Einzelprüfung 05 - Bunsenbrenner:** Originalmodell `art/werkzeuge/bunsenbrenner/vorschau.jpg`; einzelne Illustration durch Doti gegen Jans bestätigten Stil visuell geprüft. Normierter Master 1254² RGBA, SHA-256 `fef0db0f72fe073ecc917078ccb1894547e05d95254ca339f1d29265b0285a1e`; unnormalisierter Originalbildstand separat gesichert, SHA-256 `7c9a49f543a093cdc56669bc50c1e43db210796e0f0817ac7fc1e2423e65a7c8`. Alle drei Laufzeitraster proportional aus dem freigegebenen Master; keine pauschale Bankfreigabe.

**Einzelprüfung 06 - Unkrautbrenner:** Originalmodell `art/werkzeuge/unkrautbrenner/vorschau.jpg`; einzelne Illustration durch Doti gegen Jans bestätigten Stil visuell geprüft. Normierter Master 1254² RGBA, SHA-256 `4bf40560a7c521e41e7f7facffab6277e1194a87b8f899f3af6e6427bbd1f396`; unnormalisierter Originalbildstand separat gesichert, SHA-256 `1ffe57854e761e45169f8b0d10cd055e88dd8cd507858ed6de9e28228eda1b41`. Alle drei Laufzeitraster proportional aus dem freigegebenen Master; keine pauschale Bankfreigabe.

**Einzelprüfung 07 - Doppel-Unkrautbrenner:** Originalmodell `art/werkzeuge/doppel_unkrautbrenner/vorschau.jpg`; einzelne Illustration durch Doti gegen Jans bestätigten Stil visuell geprüft. Normierter Master 1254² RGBA, SHA-256 `90ad599677853030eb781e5353fc6a96f543f5074f14d06d2313623671c6a997`; unnormalisierter Originalbildstand separat gesichert, SHA-256 `c3a28f60c41f8acc8b34dae79e119ff816e4a2862419440c89cf5a21649c0544`. Alle drei Laufzeitraster proportional aus dem freigegebenen Master; keine pauschale Bankfreigabe.

**Einzelprüfung 08 - Flammenwerfer:** Visuelle Spielmodellreferenz `art/werkzeuge/flammenwerfer/vorschau.jpg`; einzelne rein dekorative Illustration durch Doti gegen Jans bestätigten Stil visuell geprüft. Normierter Master 1254² RGBA, SHA-256 `32d76e50d5a757b06b86bb12d1c29d1c2df29402860bced49187a27d0cf0e953`; unnormalisierter Originalbildstand separat gesichert, SHA-256 `8a80b5f8056df2e78a60a878cbbd0183790656916212bd1a998347b5c96658d9`. Alle drei Laufzeitraster proportional aus dem freigegebenen Master; keine pauschale Bankfreigabe.

**Einzelprüfung 09 - Großer Flammenwerfer:** Visuelle Spielmodellreferenz `art/werkzeuge/grosser_flammenwerfer/vorschau.jpg`; einzelne rein dekorative Illustration durch Doti gegen Jans bestätigten Stil visuell geprüft. Normierter Master 1254² RGBA, SHA-256 `e332a89fa9ac41663859783730ca21dd2bef1d57d3c442c3a5dad9d40fbf8b5b`; unnormalisierter Originalbildstand separat gesichert, SHA-256 `ef4dcd5dc46a315ab74db3e19ae8840980de0aef585b33629190952a13bfd152`. Alle drei Laufzeitraster proportional aus dem freigegebenen Master; keine pauschale Bankfreigabe.

**Einzelprüfung 10 - Lava Gun:** Visuelle Spielmodellreferenz `art/werkzeuge/lava_gun/vorschau.jpg`; einzelne rein dekorative Illustration durch Doti gegen Jans bestätigten Stil visuell geprüft. Normierter Master 1254² RGBA, SHA-256 `7052c5b1f3cc67a18193c99fdee8a3542932522616c8a49b21495ac02ce706df`; unnormalisierter Originalbildstand separat gesichert, SHA-256 `ee45463a5af7ef8842b23babcb2d53adeb0e9662b3f3fe19fe6640d97f319d5f`. Alle drei Laufzeitraster proportional aus dem freigegebenen Master; keine pauschale Bankfreigabe.

**Einzelprüfung 11 - Lavawerfer:** Visuelle Spielmodellreferenz `art/werkzeuge/lavawerfer/vorschau.jpg`; einzelne rein dekorative Illustration durch Doti gegen Jans bestätigten Stil visuell geprüft. Normierter Master 1254² RGBA, SHA-256 `24ac08f0f21f985ec914e3b82c42ed77fc4d3ba488eea9c6156f95f28d461de5`; unnormalisierter Originalbildstand separat gesichert, SHA-256 `18651a19fd65029b7ecce7a831a545073247a96a8c10a7d12d17813c6c449593`. Alle drei Laufzeitraster proportional aus dem freigegebenen Master; keine pauschale Bankfreigabe.

**Einzelprüfung 12 - Plasmapistole:** Visuelle Spielmodellreferenz `art/werkzeuge/plasmapistole/vorschau.jpg`; einzelne rein dekorative Illustration durch Doti gegen Jans bestätigten Stil visuell geprüft. Normierter Master 1254² RGBA, SHA-256 `0819020c330cc9ac9b8acb536f2fc482cf7a06cc8a2fa5b19fb2d9f030e52f86`; unnormalisierter Originalbildstand separat gesichert, SHA-256 `67537e26b472b3a2cbf55acddd1fcecdb3d370b472bcfc07c53226865fb3a5f2`. Alle drei Laufzeitraster proportional aus dem freigegebenen Master; keine pauschale Bankfreigabe.

**Einzelprüfung 13 - Plasmagewehr:** Visuelle Spielmodellreferenz `art/werkzeuge/plasmagewehr/vorschau.jpg`; einzelne rein dekorative Illustration durch Doti gegen Jans bestätigten Stil visuell geprüft. Normierter Master 1254² RGBA, SHA-256 `d9481707c6210d80750c90203f1cc18e4ab78c46df61433be7c99acc194a9d04`; unnormalisierter Originalbildstand separat gesichert, SHA-256 `0ec9d3bb1ea3b49393d27a715bc407f4735ae0a81b01b2fb7126bc27a91e1237`. Alle drei Laufzeitraster proportional aus dem freigegebenen Master; keine pauschale Bankfreigabe.

**Einzelprüfung 14 - Plasmawerfer:** Visuelle Spielmodellreferenz `art/werkzeuge/plasmawerfer/vorschau.jpg`; einzelne rein dekorative Illustration durch Doti gegen Jans bestätigten Stil visuell geprüft. Normierter Master 1254² RGBA, SHA-256 `363b2c63071c8520af1ab5fa47fd0e75fe2b20b2bd327a99db51c0dc1399360e`; unnormalisierter Originalbildstand separat gesichert, SHA-256 `18a871e46ec7c703237572459b2948e3bdbca98a1284040a640feba8a8838d20`. Alle drei Laufzeitraster proportional aus dem freigegebenen Master; keine pauschale Bankfreigabe.

**Stand 31.12.2026:** Alle 14 regulaeren Werkzeuge sind einzeln visuell geprueft und mit 42 exakt geprueften Laufzeitrastern eingebunden. Das optionale Jetpack bleibt bewusst beim bestehenden Originalicon; der Bildgenerator meldete ein Nutzungslimit, kein neues Jetpack-Asset wurde erzeugt oder aktiviert. Nach dem Reset erneut einzeln am E240-Modell pruefen. Die native E352-Abnahme bleibt separat beim Kernteam.

**Ergänzung 01.01.2027 – gerenderte Motive und größere Raster:** Auftrag des Projektinhabers: sichtbar verpixelte UI-Bilder ersetzen, Gestaltung darf sich ändern. Alle 35 Motive liegen jetzt als 64/96/128/192/512 vor. Die 14 Werkzeugmaster und ihre bisherigen Raster 64/96/192 sind unverändert, 128 und 512 kommen aus denselben Mastern.

Neue Master (1024² RGBA), eigenständig mit `tools/ui_art` gerendert, ohne externe Bilder:
- aus den vorhandenen Spielmodellen (`modelle.html`): g_klasse, unimog, hovercraft, cessna, ufo, jetpack, kleiner_roboter, grosser_roboter, speicher, solarzelle, gasanschluss, pipeline, gasgenerator
- als eigene 3D-Motive (`symbole.html`): thermodynamik, geologie, maschinenbau, robotik, plasmatechnologie, nav-map, nav-homebase, ice-snow

Renderer ist three.js 0.170.0 (MIT), nur als Werkzeug und nicht im Spiel. Die neuen Alias-IDs sind im Branch eingeschaltet. Die Durchsicht durch den Auftraggeber über die lokale Durchsichtsseite (`tools/ui_art/durchsicht.py`) steht noch aus und muss vor der Integration vorliegen. Native Abnahme E352 offen.
