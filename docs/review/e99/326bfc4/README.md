# E109: tatsächliche native strenge Aufstandsabnahme 326bfc4

Frozen `326bfc4faaa30b0b0c72defae9e278d84d8490ec`; EXE SHA256 `F5DF7B232F026C4FBC556ACCDC4595E70B5F9C861AE1774DC8591E07B11F2074`; eingefrorener Balancing-/EXE-Hash vor und nach dem Lauf unverändert. Genau ein ausdrücklich freigegebener nativer `volume:machines` Solo-Fall, Seed42, 1280×720, E234 markierte neue Testwelt/frisches stummes Profil, kein normaler Save, kein anderer Spielprozess. Exit0, keine Fehler, beide unterschiedlichen tatsächlichen PNGs. [Strenger automatisierter Gate-Bericht](strict-gate.json) und [tatsächliche Aufstands-/Publikationslogs](machine-contact.log).

[Hostaufnahme](machine-host.jpg), [Helferaufnahme](machine-helper.jpg). Tatsächlich gerenderte Bilder, nur kompakte JPEG-Kopien. Original Host-PNG SHA256 `A866FDB4D97DFE5C871F8DB77A70A7772EA27B145F99BCE8C42E81EF596D900E`, Helfer `770DDC59BC58A16D13BB0EF9D4ACF0D59764E23D740CA04C470011F89DCB2BED`. Beide Bilder geprüft: arbeitende Fahrzeuge, reale abgetragene braune Bahnen und keine vorher nachgewiesene alte Schneehöhe unter den Host-Hinterreifen. Die eigentliche Modell-/Materialgestaltung bleibt teamgetrennt; keine künstliche Anhebung des Fahrzeugs.

## Tatsächlich bestanden – harte Kontaktgrenze 2 mm

| 11 Strahlen je Reifen | Host Mesh minus reale Oberfläche (m) | Helfer (m) |
|---|---:|---:|
| 0 | 0,0000000273556 | 0,0000000236908 |
| 1 | 0,0000018439131 | 0,0000000297942 |
| 2 | 0,0000012547001 | 0,0000000269481 |
| 3 | 0,0000055779028 | 0,0000000192568 |

**Beide 44/44 tatsächlich gefunden; 4+4 autoritative und tatsächlich dargestellte physische Reifenauflagen positiv. Host max 0,005578 mm; Helfer max 0,0000298 mm**, klar unter2 mm und früheren ~60 mm. Host kleinste autoritative Auflage0,897677 mm, dargestellte Auflage0,897507 mm; Helfer kleinste autoritative Auflage0,009999996 mm, dargestellte Auflage0,010014185 mm. `root_smooth=0` für beide. Der echte schlimmste jeweilige Eigentümer entspricht dem gleichen Grenzwert. Vorherige Hinterreifen h0 (34,12)/(33,11) jetzt tatsächliche aktive `Volumenfeld 0`-Mesh-UV Material Bed/0 mm und tatsächliche verbleibende Höhe0 mm, obwohl noch eine verdeckte Feld12-Neuzuordnung läuft. Die aktuelle echte Kontaktfläche wurde also in der laufenden normalen Eigentümerpublikation verbessert; keine Änderung an physischer Reifenhöhe, keine verlängerte Wartezeit des Prüfskripts. Der alte strenge Runner hat dfd7769/769cc64 wegen ihrer ~60 mm zu Recht abgelehnt.

Host 6,430 m/s, 12,206 m Volllaststrecke, nächster Partnergraben 0,019 m, 100 bestätigte bewegte Arbeitstakte, frische Auszahlung (`paid_age_ticks=0`), 1,850 L Kraftstoff verbleibend, 1,930 m³ Partnerabtrag. Helfer −3,299 m/s, 42,186 m Fahrt, aktueller bestätigter bewegter Arbeitstakt und frischer Erlös0,033 m³. Keine bloße Erfolgsmeldung/Exit0 als Abnahme: strenger Runner prüft echte acht Reifen mit jeweils elf Strahlen, positive physische Auflage, Maximalfehler inkl. tatsächlicher Mesh-Eigentümer, frische bestätigte Arbeit und beide Bilder.

CPU-Gesamtsuite des eingefrorenen Builds vom Hauptagenten: 514 bestanden, 0 fehlgeschlagen, 11 ignoriert, einschließlich ereignisgesteuerter Kontakt-/bewegter Hinterreifenregression. Dieser eine native Lauf schließt die zuvor noch fehlschlagende E109-Aufstandsprüfung; die separaten Versorgungs-, Bergungs-, Fahrzeug- und Ökonomie-Nachweise sind nicht Gegenstand dieses erneuten Laufs und bleiben in ihren bisherigen Protokollen. Gesamt-Ticketintegration durch Hauptagenten anhand aller Gates; keine neue umfassende GPU-Performance- oder subjektive Artstyle-Abnahme.
