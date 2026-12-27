# E112: echte R2000-Vollweltprüfung mit asynchronem Guest-Staging

**Funktionstest bestanden.** Exakt eingefrorenes natives Unit-Test-Programm aus `34df6690702c8671a39fa86744af763907b183eb`, SHA-256 `1AA9638C39C48903B4415D4F1CD85568E672E9C19795C1B7D4438E6E539F077B`. Das eingelinkte Balancing entspricht SHA-256 `016C21ED0E94F6816C476869F8DA782630886903F9E3B52A1C6AA721AC51D1E0`; die Integrationsdatei hatte diesen Hash vor und nach dem Lauf. Der EXE-Hash blieb unverändert. Kein Cargo-Lauf, keine GPU, kein Nutzerspielstand, kein externer Tunnel. Native Testbinärdatei wurde mit niedrigerer CPU-Prozesspriorität (`BelowNormal`) und geplantem möglichem parallelem Compilerjob ausgeführt. Es handelt sich **nicht** um einen kontrollierten Vergleichsbenchmark.

Der Test `net::sync::e112_test::e112_e90_full` lief exakt einmal mit `--exact --ignored --nocapture --test-threads=1` und `EISPLANET_E112_FULL_ROUNDTRIP=1`. Seed 42, 2.000 m Radius, 10.000 m² Zielfeldgröße, 4.842 echte generierte Felder. Er bildet echte generierte exakte Anfangsmassen, 4.841 bereits abgeschlossene Feldbilanzen einer ausdrücklich synthetischen Near-End-Fixture und einen realen verbleibenden letzten Schnitt ab; **keine hochgezählten Spielstunden und kein Durchlauf einer gesamten normalen Kampagne**. Nach tatsächlichem lokalen WebSocket-Join werden exakte Zustandsgleichheit und Erreichbarkeit geprüft. Der letzte reale E97/E101-Treffer schließt den Planeten ab; Host und Gast müssen exakte gemeinsame Bilanz/Victory erreichen. Danach echte V4-Datei speichern, beide Verbindungen schließen, neuen Host vollständig aus V4 laden und neu verbinden. Exakte Gleichheit vor/nach Load und erneut beim Guest, keine historische wiederholte Quittung. Beide Apps teilen einen Testprozess, nicht zwei native Renderprozesse oder zwei physische Rechner.

## Tatsächlich ausgegebene Messwerte

| Phase | Ergebnis |
|---|---:|
| Exakte Anfangsfeldsummen | 43,773 s |
| Vollständiges Near-End-Setup | 51,736 s |
| Nahend-Join / Nutzdaten-Bytes | 48,506 s / 2.022.001 B |
| V4-Save / Dateigröße | 45,564 s / 1.768.085 B |
| Vollständiges V4-Load | 47,965 s |
| Won-Rejoin / Nutzdaten-Bytes | 49,082 s / 1.769.200 B |
| End-to-End Testharness | 243,871 s, Prozess-Exit 0 |

| Guest-Staging | Main-Polls | Max. gemessener Main-Poll | Atomare Installation | Gesamte Staging-Prüfung |
|---|---:|---:|---:|---:|
| Near-End | 18.581 | 0,843 ms | 0,546 ms | 48,386 s |
| Won-Rejoin aus V4 | 18.756 | 0,820 ms | 0,424 ms | 48,978 s |

Jede der beiden Prüfungen hat jetzt tatsächlich viele Poll-Aufrufe während laufender exakter Validierung. Die gemessene maximale Dauer ist **nur** der `SnapshotWorkers::poll`-Aufruf (inklusive `Join` eines beendeten Jobs); die separat gemessene Installation findet einmal am autoritativen Übergabepunkt statt. Keine Gleichsetzung mit maximaler Frame-/Tickdauer, keine Aussage zur tatsächlichen GPU/HUD-Bedienbarkeit. Die komplette Rechenzeit bleibt etwa 49 Sekunden. Der bisher synchrone Host-Save/Load ist dagegen weiterhin lang und gehört als separate Aufgabe zu E228. Kein Timeout und keine Vertrauensprüfung wurde gelockert.

Der echte letzte Treffer meldet direkt 0,027436734, gedeckelter Automatikrest 4.636,382158787 und letzter Bonus 121.125,000000000 Spielgeld, tatsächlich automatisch freigelegtes seltenes Material 0,000055623 m³. Genau eine Testfunktion bestand, keine Fehler, keine Timeouts und zwei exakt geordnete Guest-Staging-Messungen. Originales sanitisiertes [Testlog](stdout.log), [Manifest](result.json), [leere Standardfehlerausgabe](stderr.log), [Runner](run.ps1) (benötigt den von der Build-Koordination eingefrorenen Teststand). Die Runner-Prozessdaten zeigen ausschließlich gesampelte CPU-/Speicherwerte dieses Prozesses; sie sind keine planetenweite oder hardwareübergreifende Performancegarantie.

**Verbleibend:** native visuelle Ladeanzeige/Leave/Rejoin während einer echten vollständigen Guest-Prüfung und Gesamtabnahme nach E112-Abhängigkeiten; keine Aussage über 2-PC-Abnahme, E99-Renderer-Restarbeit oder externe Spielerfreigabe. E228 verbesserte Host-Latenz ist in dieser Prüfung ausdrücklich noch nicht umgesetzt.
