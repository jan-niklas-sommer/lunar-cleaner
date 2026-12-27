# E63 – tatsächlicher Live-Klangquellen-gegen-PCM-Callback-Test

**Basis R27:** `0fbf2f2f`. Neue Dateien `tools/firing_order/live_vs_pcm.cpp`, `bench_live.ps1`. Alle bisherigen Original-WAVs, TOML-Profile, gepinnten MIT-Upstream-Dateien und Rust-Spielmixer bleiben byteunverändert. Kein Musikstück, keine externe Aufnahme, keine echte Fahrzeugentwicklung. Der Test untersucht nur das lokale Audio des fiktiven Spiels.

## Reproduzierbar ausgeführt

```powershell
powershell -NoProfile -File tools/firing_order/bench_live.ps1 -Compiler msvc -Capture
python tools/firing_order/validate.py
```

Der Runner unterstützt MinGW `g++` oder vorhandenes VS2022 C++17 via `vswhere`/`vcvars64`. Er baut nur den kleinen Prüftreiber mit exakt `FIRING_ORDER_NO_APP`, verwendet **dieselbe** original gepinnte `Engine`-/`Studio`-Quelle und `profile()` aus `lunex_render.cpp` und erzeugt keine Spiel-EXE. Der frühere reine Offline-Renderer bleibt unverändert. Ergebnispfad standardmäßig separater neuer `%TEMP%`-Ordner; `-OutDirectory <neuer Ordner außerhalb des Repo>` optional. `-Capture` erzeugt kurze echte selbst synthetisierte Live- bzw. abgespielte Original-PCM-SFX und zusätzlich pegelabgeglichene Hörkopien, **keine Wiedergabe über das Audio-Gerät**.

Upstream: MIT, Meenic, Commit `1ac83c18551f7cf099feefebb1ff24f5e97ce1d9`; SHA256 der unveränderten `firing-order.cpp` `cab082b93660486dd4369fee69344d07895a116872954907fe380e1b3a93b049`, Offline-Profilquelltext `01c7172f59ae170d340002839477ff55da1027187e7cb844b4e7333e6048d072`. Ausführung auf der tatsächlichen Windows-Maschine AMD Ryzen 7 9800X3D, MSVC 14.44.35229.0, x64 `/O2 /std:c++17 /EHsc /utf-8`, 27.12.2026 21:17:26 UTC. Testquelltext SHA256 `0f6092eba87640b11397a8a3902f54102fe18dfd6baa02d1ff3020e4b2db1569`.

- [Exakte maschinenlesbare Messquittung](E63-callback-r27b/e63-live-vs-pcm.json)
- [Build-/Quellquittung](E63-callback-r27b/e63-build-receipt.json)
- Lokal vorhandene optionale WAVs: `C:\dev\eisplanet-graphics-target\e63-live-bench-r27b` (nicht im Repo dupliziert).

## Aussage der Messung

Fünf Szenen je zwei Methoden: einzelner Geländewagen Außen/Kabine, einzelner Motorraum unter fester Last, zwei tatsächliche Straßenprofile, fünf tatsächliche Spielprofilfamilien. 282 Blöcke × 512 Frames, 48 kHz, je exakt 3,008 s Audiolänge. Live-Methode ruft die wirklich vorhandene upstream `Studio::render` pro Engine auf und übergibt die tatsächlichen vorgegebenen Klangparameter derselben Projektprofilfamilie; Start-/Last-/Schub-/Stopp-Marker sind die wiederholbare akustische Prüfszene, keine Fahrdynamikprüfung. PCM-Methode dekodiert die **ausgelieferten** Original-WAVs einmalig und liest die tatsächlichen Schleifen mit Pitch-Interpolation, beim Straßenprofil mit vier benachbarten E86-Last/Drehzahlbändern, bestehenden Mixer-Fade-Konstanten und zusätzlichen vorhandenen Spiel-SFX-Layern. Motorraum verwendet die echte vorhandene Bay-Referenz. PCM-Methode ist eine transparente, callback-förmige Referenzrechnung, nicht der volle native Rodio-/Bevy-Mixer, keine eigene Fahrphysik. Beide Methoden laufen auf demselben Thread, ohne Gerät und ohne künstliches Echtzeitwarten; 10,667 ms rechnerische Budgetgrenze pro Callback.

| Szene | Live p95 / max (ms) | PCM p95 / max (ms) | Live / PCM gesamte Wallzeit (ms) | Langsame Blöcke Live / PCM |
|---|---:|---:|---:|---:|
| 1 Außen | 0,782 / 1,185 | 0,014 / 0,021 | 205,96 / 2,78 | 0 / 0 |
| 1 Kabine | 0,750 / 1,049 | 0,014 / 0,014 | 201,41 / 2,66 | 0 / 0 |
| 1 Motorraum, Last | 0,784 / 1,181 | 0,002 / 0,003 | 201,18 / 0,98 | 0 / 0 |
| 2 Straße | 1,891 / 2,579 | 0,028 / 0,030 | 411,47 / 5,32 | 0 / 0 |
| 5 gemischt | 4,046 / 4,339 | 0,053 / 0,069 | 868,63 / 11,61 | 0 / 0 |

Fünf Live-Engines passen auf dieser Maschine allein in den theoretischen Callback-Takt, benötigen jedoch ~4,05 ms p95 (38 % des 512-Frame-Budgets), ~74,8× die gemessene PCM-Referenz-Wallzeit. Threadzyklusmessung fünf Live 4.066.103.010 vs PCM 54.475.350 (~74,6×). Initialisierung/Kalibrierung fünf Live 204,73 ms, fünf PCM 15,30 ms; der Live-Konstruktor gehört hier keinesfalls auf den echten Callback-Thread. `GetThreadTimes` ist auf diesem System grob quantisiert (einzelne PCM-Messungen melden 0,0 ms), daher **nicht** als Nullaufwand interpretieren; hochauflösende Wallzeit und Threadzyklen sind zusätzlich vorhanden. Keine Aussage über andere Lasten, Geräte/Driver oder absolut garantiertes Echtzeitverhalten.

**Reaktion:** Bei echtem Live-`hold()` meldet der erste 512-Frame-Block des G-Profils exakt die angeforderte Drehzahl für Idle 720, Load 2600 und Coast 1900. Der tatsächliche geglättete Lastwert beträgt direkt nach dem Wechsel auf 0,56 zunächst 0,472; beim Wechsel auf 0,02 zunächst 0,278. Für drei aufeinanderfolgende Blöcke in 1 % RPM-Toleranz (mindestens 5 RPM) und 0,02 Lasttoleranz sind im echten Live-Callback 32,0 ms Idle, 42,67 ms Last, 74,67 ms Schub beobachtet. Unabhängig vom gemessenen CPU-Zeitaufwand: diese Werte sind **Simulations-Klangparameter/Audioframes, nicht gemessene physische akustische Geräte-Latenz**. Start und Ausrollen sind keine festgehaltenen Ziele; dort wird kein künstlicher Settling-Wert behauptet. PCM meldet nur den vorgegebenen Steuerwunsch und erste berechnete Blockenergie, ausdrücklich keine ersatzweise „gemessene“ Telemetrie. JSON trennt Requested/Measured.

Vier kontrollierte Negativfälle tatsächlich bestanden: fehlendes PCM-RIFF/Chunks, fehlende echte Asset-Datei, unbekanntes Klangprofil, falsch gesetzte Rate einer tatsächlichen Originaldatei (nur im RAM). Kein Ersatzpiepton. Alle 108 vorhandenen Original-WAVs durch den bestehenden echten `validate.py` erneut validiert: 48 exakte E86-Reference-Bandpunkte, vier kurze mechanische One-Shots, maximale Peak 0,9300 FS, maximale Loop-Seam-Sampledifferenz 0,0640 FS, bestehender objektiver Audio-Datencheck. Keine Änderung der Assets/Loop-Punkte.

## Tatsächliche Hördateien (noch kein Mensch-/Ingame-Hörurteil)

Sechs **optionale** pegelabgeglichene 144.384-Frame / 48-kHz Mono-PCM16-WAVs wirklich lokal erzeugt und erneut per Python `wave` dekodiert. Paarweise ausschließlich die lautere gemessene Variante auf den leiseren RMS attenuiert, ohne Änderung der Klanggeschichte/Dynamik oder Pitch. Rohkopien daneben bleiben unverändert. SHA256-Präfixe:

| Szene | Live matched | PCM matched | RMS beider |
|---|---|---|---:|
| Außen | 0a5d775d1b0e | c563120c3efa | 0,022147 |
| Kabine | 4720bc63dc2c | 705ad5247fb6 | 0,030238 |
| Motorraum | 34848639c72f | 1285a6035326 | 0,030261 |

Die pegelabgeglichenen Clipdateien dienen der späteren ehrlichen Hörprüfung. Kein Systemgerät geöffnet, keine subjektive Hörprüfung behauptet. Außensicht, Motorraum und Kabine sind echte unterschiedliche upstream Mikrofonmodi bzw. reale entsprechende bestehende PCM-Referenzen.

## Empfehlung & produktive Rest-Gates

**Offline-PCM bleibt der empfohlene produktive Standard.** Bereits dekodierte Assets benötigen im realen Spiel keinen C++-Aufbau und die tatsächliche Vehicle-ID, RoadGearboxes/RoadTelemetry, lokale Kabinen-/Entfernungslogik, E118/E119-Virtualisierung und gemeinsame Mixer-Busse sind bereits vorhanden. Der direkte Live-Renderer könnte später optional für den eigenen einzigen nahen Klang interessant sein; fünf Live-Instanzen sind gegenüber PCM im gemessenen Callback deutlich teurer. Kein Default- oder Main-Plugin-Wechsel aus diesem Befund ableiten.

Aktuell fehlt im Spiel ein echter C++17-Live-Bindings-/Buildpfad, preallocated thread-safe PCM-Adapter in **denselben** Mixer und der echte native Vorher/Nachher-Nachweis. Keine separate WinMM-Wiedergabe neben Bevy verwenden. Für spätere Integration: bestätigte vorhandene Fahrzeug-ID/RoadTelemetry und Session-/Loss-Lifecycle wie E51/E68, Konstruktion/Kalibrierung außerhalb Callback, begrenzte feste laufende Quellen/garantiert finite Inputs, bestehende Maschinen-/Gain-/Distance-/Voice-Caps und Fallback auf exakt dieselbe installierte PCM-Bank, wenn live nicht verfügbar. Kein zweiter Motorzustand oder Spiel-Getriebesolver. Kein Live-Backend wird hier vorgetäuscht oder eingeschaltet.

E63 echte Quell-/Release-/Callback-CPU-Vergleichsphase jetzt mit Belegen, **nicht erledigt/abnahmebereit allein deshalb**: tatsächliche Native-Bevy-Geräte-/Ingame-Vergleichsroute und pegelabgeglichenes Hören fehlen weiterhin. Für E64–E67 / E238 genügt eine gezielte kurze echte Spielroute mit Start, Last, Ausrollen, Außen/Kabine/Partner und Abbruch, keine wiederholte Vollbenchmarkkampagne. Die bisherigen E118/E119/E68 Mixer-/Spatial-/Pool-Gates bleiben unverändert.

## Nutzer-Hörvergleich der isolierten pegelabgeglichenen Dateien (27.12.2026)

Jan hat Datei 1 (Live-Callback) und Datei 2 (bestehende Offline-PCM-Referenz) vergleichend gehört. Sein Urteil: Live klang für ihn eher etwas kaputt, PCM war „echt fine“. Das ist bewusst ein subjektives Urteil über dieses isolierte kurze A/B-Paar, kein repräsentativer Test der vollständigen Bevy-/Geräte-/Ingame-Audiokette. Es bestätigt für dieses Projekt die bereits technisch begründete Empfehlung: bewährte aktuelle PCM-Bank als kanonischen Produktionsweg behalten, keinen nicht benötigten Live-Hybrid einführen. Gezielte reale Übergangs-/Schalt-/Start-/Auslauf-/Cockpit-/Partner-Hörprüfung des bestehenden Mixers bleibt Teil der späteren Qualitätsabnahme.
