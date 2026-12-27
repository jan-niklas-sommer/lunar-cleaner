# E110 – Originale Materialkontakte und Waldgeräusche (CC0)

44 selbst für Eisplanet erzeugte **nichtmusikalische** Mono-PCM16-WAVs,
48 kHz. Keine Fremdaufnahmen, Samples, Musik, Stimmen oder Motorquellen.
CC0-1.0 wie die bestehenden Projektsounds, soweit eigene Rechte an der
generierten Ausgabe bestehen. Quelle: `generate_ice_layers.py`,
reproduzierbare deterministische Fourier-geformte Rauschbänder,
kurze inharmonische Materialresonanzen und natürliche Abklinghüllen
(Python-Standardbibliothek, kein externer Download). `manifest.json`
belegt die SHA256 des Generators (kanonisches UTF-8 mit LF, unabhängig von
Git autocrlf) und jeder einzelnen WAV (unveränderte Binärbytes), Dauer, RMS
und Peak. Bestehende `audio/tools`-, `audio/world`- und Motor-WAVs
bleiben unverändert.

- Je Material `contact_*.wav`: periodische Reibung/Schmelztextur.
- Je Material drei `break_*_0..2.wav`: kurze nichtmusikalische,
  unregelmäßige Bruchimpulse.
- Je Material `step_*.wav`: leiser bestätigter Materialkontakt am Fuß
  (nicht zusätzliche Schrittquelle).
- `forest_wind.wav` und drei `forest_call_*.wav`: Wind in tatsächlich
  freigegebenen Baumgruppen und einzelne synthetische Naturlaute,
  keine imitierte geschützte Aufnahme oder melodische Musik.

**Klangsteuerung:** Nur bestätigte direkte positive Materialmengen aus
`TickVolume`/VolumeReceipt; pro Material/Cause ein echter entfernter
repräsentativer Zellpunkt aus E97, exakte direkte Menge. Keine Impulse
durch Restwärme ohne Abtrag, automatische 98%-Restmenge, vorher
gespeicherten Bon, reine Werkzeugabsicht oder Kameranähe. Host gibt
maximal 24 Kontaktproben als bestehende transient replizierte Ressource
weiter, Gast akzeptiert nur den passenden neuen bestätigten Bon,
SnapshotEpoch verwirft alte Ereignisse. Zwischenstände dürfen koaleszieren
ohne nachträglich Töne wiederzugeben. Fünf kurze zeitlich auslaufende
Kontaktschleifen, Material-/Cause-Knacken mindestens 0,26/0,58 s
mit Mengen-Schwelle und zusätzlichem globalem Burst-Limit.
Legacy-Flächenmodus spielt unverändert seine bisherigen Sounds.
Waldwind basiert auf real freigegebenen Bäumen, Naturlaute nur
sporadisch im offenen lokalen Bewegungszustand. Lokale Audio-/Mischregler
und bestehende Mischung/Sprachgrenzen bleiben maßgeblich.

**Offline-Abnahme:** `python -B assets/audio/ice_layers/audit_ice_layers.py`
prüft Herkunfts-/Ausgabehashes, PCM, Pegel/Clipping, tatsächliche
Seam-Nachbarsamples der periodischen Schleifen, Null-Endpunkte der
Impulse und Material-Spektren. Option `--blind <neue WAV>` erstellt drei
anonym geordnete RMS-abgeglichene Hörabschnitte; gesonderter Reihenfolgeschlüssel.
Objektive Unterschiede ersetzen keine subjektive Hörerfahrung und
keine tatsächliche Ingame-Mischprüfung.
