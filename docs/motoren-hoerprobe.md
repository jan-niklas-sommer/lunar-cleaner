# Lunex · Motoren und Mischung: technische Hörprobe

Stand: 26.12.2026. **Die Dateien sind nachhörbare Original-Effekte; ein
menschlicher Hörtest auf Kopfhörern und Lautsprechern ist noch offen.** Keine
Fremdaufnahme oder Musik. Herkunft und MIT-Nachweis:
[Motor-Credits](../assets/audio/engines/CREDITS.md), [Audio-Credits](../assets/audio/CREDITS.md).

## Laufzeitmischung (E48, E67)

- Pro replizierter Fahrzeug-ID eine lokale Instanz, geglättete Last aus
  Gas, Geschwindigkeit und Beschleunigung. Die Straßenfahrzeuge nutzen fünf
  virtuelle Gänge mit Hysterese und kurzer Schaltsperre. Leerlauf, Zug und
  Schub werden laufend überblendet.
- Beim Einsteigen überfährt die Mischung stetig zwischen Außenquellen
  (räumlich, Ansaugung vorne/Abgas hinten) und innerem, vom Firing-Order-
  Prüfstand separat gerendertem Kabinensound. Positionsänderungen und
  Doppler stammen aus den absoluten Weltpunkten, nicht aus Float-Origin-
  Sprüngen; Bevy-SpatialSink liefert Stereoortung. Nur der eigene Motor erhält
  die Kabinenebene. Fahrerwechsel behält die Fahrzeug-ID.
- Cessna: separater Original-Luft-/Blattimpuls bei 75 Hz, 2 Blätter @ 2250/min,
  RPM und Blattzahl skalieren die Wiedergabe. Die Motorquelle wird dabei
  etwas leiser gegen doppelte Propelleranteile. Hovercraft: unabhängige
  träge Hubgebläseschleife. Plasma: Kreuzblende zwischen Schwebe- und
  Flugprofil, Arbeitsstrahl ausschließlich aus bestätigtem working.
- Nahe Maschinen erhalten mehrere Ebenen, entfernte nur eine günstige
  Firing-Order-Schleife. Maximal fünf gleichzeitig ausgewählte Fahrzeuge;
  unhörbare Quellen ab 180 m ausblenden. Bus-Stimmenlimits UI 6, Werkzeuge
  12, Maschinen 16, Umgebung 6; unabhängige Spitzenbudgets 0,29/0,28/0,25/0,12
  (Summe 0,94). Eigener nicht räumlicher Klang wird priorisiert.
- Ohne Fahrer und Bewegung oder bei leerer Energiequelle läuft die Instanz
  aus. Ausgestiegene oder verschwundene Maschinen, laufende alte
  Snapshot-Zustände und Sitzungswechsel lassen keine verwaisten Quellen.
  Die Pegelregler wirken nur lokal; editierbare Referenz-RPM, Gewinne und
  Entfernungskurven in `assets/audio/engines/mix.toml`, Neustart genügt.
- PCM-WAVs werden validiert und vor dem Callback in Mono-Floats dekodiert;
  Assetcache und Bevy-Audiosink, keine C++-Live-Synthese im Audiothread.
  Der gepinnte C++17-Prüfstand rendert Originalprofile offline. Der
  Audiothread muss lediglich Samples aus vorliegenden Daten lesen.

## Vergleichshörproben (E68)

In `assets/audio/engines/probes/` liegen sechs nachhörbare Stereo-WAVs
(PCM16, 48 kHz, je 7 Sekunden). Sie stammen aus **Offline-Mischungen der
tatsächlichen Firing-Order-Projektloops**, nicht aus einem Mitschnitt des
laufenden Spiels. Den reproduzierbaren Ablauf aus synthetischem Tempo,
Gaswechsel, Vorbeifahrt, Kabinenübergang und Ausrollen erzeugt
`python assets/audio/engines/probes/render_probe.py`; die volle Szene
mischt fünf Motorprofile plus eigenen Brenner- und Menü-/Ablehnungsklang.
Alle sechs sind rechnerisch RMS-angepasst (0,07760 linear, ca. -22,2 dBFS RMS;
kein kalibriertes LUFS- oder Gehör-Urteil).

| Probe | Peak (linear, 0…1) |
| --- | ---: |
| G-Klasse | 0,56140 |
| Unimog | 0,87994 |
| Cessna | 0,79745 |
| Hovercraft | 0,79581 |
| Raumschiff | 0,44775 |
| Volle Szene | 0,58328 |

Kein Sample erreicht Vollaussteuerung. Die tatsächlichen Offline-Renderzeiten
und RMS/Peak-Messwerte stehen zusätzlich in
`assets/audio/engines/probes/MESSWERTE.txt`. Die volle Szene brauchte
19,15 s Python-Renderzeit für sieben Sekunden; daraus **keine**
Echtzeit-CPU-Last des Spiels ableiten. Die Bevy-Laufzeit benutzt fertige
Puffer, nicht den Python-Hörprobenmischer.

Die 39 eigenen Menü-/Werkzeug-/Umgebungs-/Gewinn-SFX sind Mono PCM16 bei
48 kHz, zusammen 2.957.172 Byte. Gemessene maximale Spitze 0,77997 FS;
erster zu letzter Samplewert jeder Datei identisch
(maximaler direkter Sprung 0). Das ist eine objektive Rand-/Peakprüfung,
kein Beweis für subjektiv nahtlose Loops oder gewünschte Klangfarbe.

## Hörabnahme auf dem echten Gerät (noch offen)

1. Normale Solo-Runde, Lautstärke auf Standard setzen, jede Maschine kaufen
   bzw. im vorgesehenen Teststand bereitstellen. Erst Leerlauf, dann
   Anfahren/konstantes Tempo, Gaswechsel/Schub, Ausrollen/Abstellen.
2. Außen vorbeifahren lassen, ein-/aussteigen, Straßen-Schaltpunkte und
   Transportmodus wechseln. Beim Raumschiff Flug/Schweben schnell wechseln;
   Schmelzstrahl darf erst bei tatsächlicher Arbeit klingen.
3. Volle Szene mit Helfern, Roboterarbeit, Menüfocus und bestätigtem Kauf.
   Master/UI/Welt/Werkzeug/Maschine/Umgebung einzeln stummschalten; den
   Regler einer anderen Gruppe nicht versehentlich verändern. Zurück ins
   Menü, neuer Beitritt: keine Altquellen oder alten Belohnungen.
4. Die sechs RMS-angepassten Offlineproben bei gleichem Wiedergabepegel
   erst **Kopfhörer, dann Lautsprecher** blind vergleichen. Motortyp,
   hörbare Nähte, Knackser, Aussetzer, Maskierung, Lautheit notieren;
   die Peaks allein beantworten das nicht. Geräte/OS-Pegel und Urteile
   gesondert halten. Tatsächlicher Spielmitschnitt derselben Szenen,
   Audiogeräte-Latenz und ein physischer Zwei-Rechner-Tonvergleich bleiben
   eigene offene Abnahmen.

## Vorliegende Profil-Prüfung

Der separate gepinnte C++17-Prüfstand hat auf Windows tatsächlich alle 56
Fahrzeugclips und eine Motorraum-Referenz gerendert. Seine
[technische Prüfung](../tools/firing_order/README.md) ergibt maximalen
Absolutpeak 0,9300, maximalen Fugen-Samplesprung 0,0471
(im lokalen Signalgradienten), keine übersteuerten PCM-Samples und
vergleichbaren RMS 0,16 der fünf Außen-Lastprofile.
Rendertime einer 2,7-s-Schleife: etwa 0,30–0,73 s inklusive Kalibrierung.
Diese Prüfstandswerte sind von unserer Offline-Mischhörprobe und der
Bevy-Laufzeitmessung getrennt zu interpretieren.
