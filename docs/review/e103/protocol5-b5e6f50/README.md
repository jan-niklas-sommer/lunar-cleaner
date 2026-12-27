# E103 Protokoll 5 + E98 Wandparität – vollständige native Wiederholung bestanden

**Eingefrorener Spielbuild `b5e6f50f343580f9483ec7b385ae7a99c9b2e2cf`**, Bevy 0.20.1, SHA-256 `1AF655A03DB5E035FBD1862FE920BE56D6C76675F624972BEFBB96B0A596E766`. 1280×720. Nur die anhand des expliziten Hashs zulässige eingefrorene EXE lag ungetrackt im unveränderten Quell-/Assetstand. Der tatsächliche Testtreiber schrieb vollständiges JSON, Exit 0; **alle vier gestarteten nativen Spielprozesse Exit 0** (Host-Save, geladener Host, Erstgast, Ersatzgast). Kein fremdes Spiel erkannt. Die nachträgliche Auswertung aus [dem ersten nativen Lauf](../protocol5-19072b4/README.md) mit unvollständiger Zusammenfassung und dessen abgebrochener Wiederholung wird durch diesen vollständigen, sauber protokollierten dritten Lauf ergänzt.

## Tatsächlich geprüfter nativer Pfad

Separater Host speichert tatsächlichen V4-Stand, **17.591 B, SHA-256 `AA56B20A27172985C1DE93257395325C6154C741C6A25A62CE13A1FBE74B9437`**. Host lädt danach diesen Stand aus der Datei ohne erneuten Volumen-Opt-in; Hash der ursprünglichen Datei nach Load und Rejoin getrennt unverändert verifiziert. Gast ohne Volume-Flag mit bewusst abweichenden lokalen Werten: Radius 1.000 statt 2.000 m; Rasterziel 20.000 statt 10.000 m². Ein echter akzeptierter E97/E101-Abtrag präpariert natürlich generierten Graben; erstes Gastspiel und neues Ersatzgastspiel beurteilen die gleiche autoritative Tiefe. Host bleibt 2.400 tatsächliche Frames aktiv, beide Gastprozesse je 420; Host beobachtet `Waiting1 → Connected2 → Waiting1 → Connected2 → Waiting1`. Gaststeuerung erst nach überprüftem Staging/Catchup.

| Steuerfreigabe | Host Nutzbytes/Zeit | Gast Nutzbytes/Zeit | Tatsächliche Gast-Semantikprüfung |
|---|---:|---:|---:|
| Epoch 1, Delta 1 | 34.296 B / 0,635 s | 34.304 B / 0,601 s | 0,007 s |
| Epoch 2, Delta 7 | 34.450 B / 0,574 s | 34.458 B / 0,532 s | 0,080 s |

Nutzbytes einschließlich Spielframe, ohne TCP/WebSocket-Overhead. Beide Staging-ACKs (Epoch 1/2), gleiche Export-/Installationsrevision und nicht erneute Berechnung auf Gastseite; der Host überlebt beide tatsächlich getrennten Gastprozesse. Keine zusätzliche Gast-Buchung. Echter, verzögerter/gezielt reparierter Delta und Weiterabtrag während Rejoin sind im ergänzenden E103-TCP-CPU-Test unabhängig geprüft; nicht als normaler Feuerpfad dieser beschleunigten visuellen Grabenpräparation ausgegeben.

## E98: unabhängige echte Wandquery und Stützfläche

Seed `14023951137383122288`, tatsächliche Receipt-Sequenz 1. Host bestätigt zwei reale negative Standhöhen während exakt isolierter Präparation (−0,4095/−0,3227 m). Die ausgetauschte Datei enthält nur kanonische Eingabevektoren, Seed und Receipt-ID, **kein berechnetes Host-Trefferergebnis**; beide Gäste fragen die tatsächliche, empfangene Tiefenwelt selbst ab (Ray und endliches Segment, `Wall`). Alle drei tatsächlichen Abfragen ergeben Distanz **3,480728800704 m**, identischen Punkt/dieselbe Richtung, **Punkt-, Richtungs- und Distanzfehler jeweils exakt 0** beim ersten Gast und beim Ersatzgast. Guest tatsächlich bei −0,322721 m Fußhöhe, Stützabweichung 0,000000 m; Rejoin −0,359856 m, −0,037135 m (innerhalb E98-Toleranz ±0,05 m). Keine lokale Gastwärme-/Wallet-Simulation zur Erstellung der Vergleichsdaten.

## Tatsächlich visuell inspiziert

[Host](host.png) · [Gast zuerst](guest-first.png) · [Gast erneut](guest-rejoin.png). Alle drei zeigen lesbar dieselben Werte **Teamgeld 11.709,90**, direkt 11.709,90, Abtrag **286,73 m³**, Feld 25, **0/4.842** Felder; die zwei Gastperspektiven nahezu identischer tatsächlicher Graben. Gegenüber dem ersten Build sind auffällige helle Wandstreifen deutlich reduziert, einzelne feine Linien und eine sehr dunkel abgegrenzte rechte Wandfläche bleiben in dieser anderen generierten Szene. Keine Behauptung eines kontrollierten E99-A/B oder seiner abgeschlossenen visuellen Abnahme. Native Bildzeit Host p50/p95 13,294/15,016 ms, Gast zuerst 13,250/15,491 ms, Rejoin 13,253/14,711 ms; getrennte Prozesse und vorbereitete Szene, kein E105-Lastbaselinevergleich. Der beschleunigte Präparationsabtrag ist echtes E97/E101-Fixture, nicht normal erspielter Ertrag.

[Vollständiges tatsächlich geschriebenes maschinelles PASS/Exitcodes](result.json) · [bereinigte reale Logmarker](actual-native-markers.log). Keine persönliche Pfad-/Einladungsdaten, keine externe Freigabe. **E103 native technische Abnahme bestanden**; E98-Parität im neueren Build ebenfalls bestätigt. Physisch getrennte Rechner/Tunnel und Gesamtaudio gehören weiter zur offenen E112-Abnahme. Kein externer Tunnel oder physisch zweiter Rechner in diesem Test.
