# E189 · Native Audio-Gegenprobe, R2 EN/UW

**Echte Prozessaufnahme**, keine offline rekonstruierte Mischung oder
globale Desktopaufnahme. Dieselbe finale kombinierte R2-Binärausgabe wie
die native EN/UW-27/27-Abnahme (2520 × 1080), inklusive Eis → Wald →
Hangar → Eis, Lastumschaltung, bestätigter K-Warnung, fehlendem
Audio-/Kamerafeed und Rückkehr. Das archivierte FLAC ist die vollständige
31,420-s-Aufnahme mit unveränderten Pegeln und **bitidentischem
dekodiertem PCM**. Keine Normalisierung, Bearbeitung, Musik oder nachträglich
erzeugten Sounds; ausschließlich tatsächliches Spielprozess-Audio.

## Herkunft und Reproduzierbarkeit

- R2 EXE SHA256: `c393c0333c80d9b0c0ec6a6f3acb5a5fbd0c46676583b556725be6f64e193329`
- WASAPI-Helfer: bestehender E148 `tools/review_process_audio.cpp`,
  isolierte Instanz; Helper-EXE SHA256
  `8b433cac6572fd13b756fb9525685d8d5f3cd7dbada2f3b2aa27dee3601553a9`.
- Exakt der gestartete Native-PID 43972, Start-Marker
  `start_unix_ms=1798371631193`. Helper-Log wörtlich:
  `process-only WASAPI capture pid=43972 packets=3142 discontinuities=0 bytes=5542488 elapsed_ms=31476`.
  Beide Prozesse regulär beendet; kein Mikrofon, kein globaler Mix,
  keine Änderung an Systemlautstärke/Mute.
- Ursprüngliche `process.wav` SHA256:
  `95713a1a1a566f1838c287984daa19bd21e3058b5b060929d308d7ab42222f5e`
  (lokaler Rohbeleg in prep-e189/r2-process-audio, nicht als zweite Kopie im Git).
- Archiv: [process-r2-en.flac](process-r2-en.flac),
  SHA256 `d184d25961d3c8d9332b8d942ebd03cc67b8d3d4a9b9c39fa88a3004bff668e1`.
  1.436.938 Bytes. Dekodiert exakt 1.385.622 Stereo-Sampleframes bei 44.100 Hz,
  PCM16 little endian, 5.542.488 Bytes, SHA256
  `e4af62dac2ca84488a7d10926d5dacd95156b078a1c03238772ab2d2b1f668aa`.
  Der gesamte durch FFmpeg aus FLAC dekodierte PCM-Bytestrom wurde mit
  den ursprünglichen WAV-Daten **byteweise identisch** verglichen.

## Messung am aufgenommenen Signal

Gesamt 31,420 s; RMS −34,292 dBFS, Sample-Peak −13,636 dBFS,
Crest 20,657 dB, **0 geclippte Samples**. 3.142 Pakete, **0 WASAPI-
Discontinuities**. Quelle: unverändertes PCM, NumPy-Messung mit
`x=int16/32768`, `RMS=20*log10(sqrt(mean(x*x)))` über Stereo,
`Peak=20*log10(max(abs(x)))`. Kein behaupteter True-Peak-Wert.

| Native Phase | Analysezeit ab Capture (ca. s) | RMS dBFS | Sample-Peak dBFS |
| --- | ---: | ---: | ---: |
| Eis / Motorlast | 2,320–2,730 | −31,682 | −20,395 |
| Sturm / Motorlast | 3,298–3,548 | −31,044 | −19,082 |
| Eis / Motor aus (H) | 6,125–6,968 | −40,637 | −29,608 |
| Freigegebener Wald / Motorlast | 7,953–8,227 | −32,013 | −20,007 |
| Hangar, anhaltend / Motorlast | 9,357–24,654 | −35,624 | −25,394 |
| Nur Wetterfeed fehlt (Audio läuft) | 25,436–25,706 | −31,970 | −21,491 |
| Audiofeed fehlt (F10) | 27,190–27,595 | −96,709 | −90,309 |
| Kamerafeed fehlt (C) | 30,048–30,448 | −96,699 | −90,309 |
| Audio/Kamera wiederhergestellt | 30,900–31,130 | −32,451 | −21,526 |

Fenster aus realen UTC-Zeitstempeln von `E189 NATIVE_KEY` und
`E189 STEP`, abzüglich Aufnahmezeitstempel, mit kurzem Übergangsabstand.
Sie beschreiben den tatsächlichen Gesamtmix, nicht isolierte Einzelspuren.
Die Motor-Aus-Probe sinkt im Mix um 8,955 dB RMS.
Fehlender Audio-/Kamerafeed reduziert den tatsächlichen aufgezeichneten
Mix auf die 1-LSB-Quantisierungsgrenze (Peak −90,309 dBFS; 77 %
Nullsamples, **keine behauptete absolute Digitalstille**).
Fehlender Wetterfeed lässt die übrige Audioquelle dagegen weiterlaufen.
Der visuelle Audit derselben Sitzung meldet einen echten World-Listener,
sechs native Loop-Sinks, zehn geladene PCM-Clips, keine fehlenden Assets.

### Tatsächliche K-Reservewarnung gegen Originalquelle

Der UTC-Log meldet K bei Capture-Zeit 8,247180 s
(`2026-12-27T11:40:39.440180Z ... NATIVE_KEY audio-warning KeyK`);
`E189_AUDIO_WARNING sequence=1 at=7.479` bestätigt das tatsächliche
einmalige Abspielen auf der nativen Audiouhr. Unabhängiger akustischer
Abgleich: ursprüngliche PCM-Datei
`assets/audio/world/motion_reserve.wav`, SHA256
`fea6c800b7bb3bc0ac2e05204e89d37a138a1d2fbf973b810aba0e03d103dbf5`.
Auf 44,1 kHz resampelt (`scipy.signal.resample_poly`), Quellvorlage und
monoisierter Capture mit Nullphasen-Butterworth-Bandpass vierter Ordnung
1–6,5 kHz; normalisierte Kreuzkorrelation in einem Suchfenster
−50…+400 ms um den K-Log. Ergebnis:
- Erkannter Originalsignal-Einsatz: **8,304127 s**, 56,947 ms nach Log.
- Normalisierte Korrelation **0,9188**.
- Gefitteter Quellgain 0,26571 (vorgegebener UI-Busgain 0,2697).
- Fit/Rest-RMS im Prüfband **+7,338 dB** trotz gleichzeitigem Außenmotor.

Das sind messbare Nachweise des tatsächlichen Signals und seiner
Priorität, nicht ein subjektives Hörurteil. Die native Aufnahme lässt
auch die bereits in E180 dokumentierte Rodio-Stereo-Einschränkung
unberührt. Keine Core-Änderung oder zusätzliche produktive Engine.
Agentenlaufzeit unterstützt keine echte Audioeingabe; das
Hörerlebnis bleibt ausdrücklich **nicht subjektiv abgenommen**.

Zur PCM-Verifikation z.B.
`ffmpeg -v error -i process-r2-en.flac -c:a pcm_s16le -f s16le decoded.raw`
und SHA256 mit obiger PCM-Prüfsumme vergleichen.
