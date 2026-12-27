# E227 R3 – echte verfeinerte Schmelzkante, getrennte V3-Schale

Build `fb7b3253c8da2cfccaf0c80445232992d06b7815`; Frozen EXE SHA256 `40D968B22B0AFE94303DD34FC2E234245E27A744C77E974A2197DA54F8C7D82D`. `cargo test --locked --offline --bin eisplanet -- --test-threads=4 --nocapture`: **682 bestanden, 0 Fehler, 13 gezielt ignoriert**. Optimierter Dev-Spielbuild grün. Normales Volume-V1-Profil bleibt Standard; V2/V3 sind explizite neue Weltprofile, nie automatische Migration.

## Tatsächliche Sichtprobe

Drei getrennte markierte Review-Prozesse auf RTX 5080/Vulkan bei 1280×720, Seed 42, unveränderte echte Birke `birch_a` und Fels `stone_cluster`, ein fester Kameraplan, identische Quittungen und Assets; kein Fake-Overlay/Render einer Standalone-Demo. R3-Mechanik: drei Exit 0, same plan/camera true, frozen hashes unchanged. Dünne Kappe 0,364827 m oberhalb echter 5,024173-m-Birke bzw. 0,415725 m über echtem 1,895275-m-Fels, beider 8/8 Sichtstrahlen mit Mindestabstand 0,065m. E97/E101-Abtrag und Geld in allen Stufen identisch zum R2-Basin, bestätigte echte GLBs erst vollständig freigelegt; die sichtbare davor liegende Silhouette ist bewusst ein opaker, blickabhängiger optischer Proxy, **keine echte alpha-Transparenz**.

| Aufnahme | PNG SHA256 |
|---|---|
| before | 8953991BB392D6A0C6FF517D393AB65F17A6815B6BD581B3068EF2BEE33B9D8A |
| thin | EF280F9A1ACE361EAD932AD308D567C24D38A958FC8EA39D6DC4072C56772B02 |
| released | 57EE750CA1FE1BA0F5CED5E05FFFB7A8CE915636DF431A3E6BE49F61ADB36D2F |

Reproduzierbar mit `tools/review_e227_mixed.ps1` auf identisch eingefrorenem Build im lokalen Target `e227-native-fb7b325-basin` (`results.json`, drei PNGs). Vorher/Nachher sind tatsächlich dasselbe R2/R3-Basin und dieselbe Kamera. Die R2 groben Kanten sind im R3-Bild wesentlich runder; vorhandene große natürliche V1-Makrostufen außerhalb/oberhalb der Ausgrabung sind noch sichtbar, kein endgültiger Art-Direction-Pass. Der Schmelzrand hat im echten CPU-Nachbau 287/288 Messstellen <=10cm-Blätter statt 52/288, unverändertes 64-Exact-Owner-Limit und 1696,883892m3 bestätigten Abtrag. Optik neu in feinerem tatsächlichen Publizierungspfad, nicht nur Shaderfarbe.

Tatsächliche Bewegungsprobe `volume:flight-motion`, 1100 Frames, 133 echte native Screenshots, Exit0, 58m Kameratraverse mit realen Mesh-Ownerwechseln; 64 sichtbare Exact-Owner in der Nähe, 61→34→19 in der Ferne bei gleichen Grenzen. Vier repräsentative echte Bilder (480/600/800/1024) visuell geprüft: deutlich runder Rand, keine offensichtlich offene Ausgrabungslücke aus diesen Ansichten; natürliches V1-Grobraster und vereinzelte Kanten bleiben. Kein allgemeiner FPS-/VRAM-Benchmark, kein Zwei-PC-Nachweis. Lokaler Pfad `e227-native-fb7b325-motion`, `sequence/` und `stderr.log`.

## V3 bleibt optional

Drei echte Seeds je 162 vorhandene Naturkandidaten (486 total), inklusive 91,113,98 hohe Bäume, alle konservativ im Modellhüllen-Test bedeckt. Kanonischer Seed42 E104 `CandidateId {face:4,x:668,y:1157}` `pine_b` in der bewusst breiten Start-Rampe: V2 Reserve -4,0214m, V3 +0,093318m tatsächlicher kleinster konservativer Abstand. Natürliche Stichproben schlimmste Reserve >=9,148m. Gleiche echten sechs tieferen Materialmengen wie V2 je Seed, alte Generatoren unverändert; mittlere Eismasse aber etwa sechsmal V1. Das ist keine normale Balance und noch kein vollständiger nativer V3-Planetenflug. Separate Startkonfiguration und Save-Profilpflicht beibehalten.

## Weitere integrierte Gates

Auf dem R10-Stand E114 reale CP02 Profil- und localhost-Rejoin-Tests, E126 echtes Daylight, E121 reale Spielproducer, E124 echte Pause-UI, E116/E128/E199 und E125/E127 Grundlagen insgesamt CPU-grün. Auf tatsächlichem R5-Build `72574f4` derselbe lokale tatsächliche E191 Cozy-Review Prepare + Restart grün, EN/DE, Arrow-Layout, Report zwei Exportdateien, dirty draft verworfen, Screenshot bei privatem Kontext blockiert, Dateien beim Restart bytegleich; 4+2 echte PNGs inklusive pixel gate, Cozy Home und Settings. Review-only DPI korrigiert, normale Betriebssystemskalierung unverändert. Restliche echte Integration/Nativ-Coop-/Hör-/Langzeitgates bleiben offen.

Lokale testbare 3D-Vorschau `E227-3D-Preview-fb7b325/Play-3D-Preview.cmd`, isolierter neuer normaler Volume-V1-Sandboxstart mit EXE+Shader+Nature+balancing Hashprüfung, keine echten Saves. Preview ist kein finaler Release, keine vollständige Ticketabnahme.
