# E110 – Eigener Materialklang und bestätigte Bruchwirkung

## Reproduzierbare Quelle / objektive Offline-Prüfung

`python -B assets/audio/ice_layers/generate_ice_layers.py`
erzeugt 44 original nichtmusikalische WAVs, 48 kHz mono PCM16,
deterministische Fourier-Rauschbänder und inharmonische kurze Resonanzen;
CC0-1.0, keine fremden Sounds, Samples, Musik oder Stimmen.
`python -B assets/audio/ice_layers/audit_ice_layers.py` am 26.12.2026
bestanden: alle 44 Dateien & Generator gehasht, Format/Dauer,
Peak/RMS, Null-Endpunkte der Einzelimpulse, periodische Schleifen geprüft.
RMS -28,00 bis -21,00 dBFS, größter Peak -1,94 dBFS.
Loop-Grenzschritt/RMS typischer benachbarter Samples 0,283 bis 2,174
(kein abnormer einmaliger Peak an der Schleifengrenze).

| Frakturvariante 0 | Spektraler Schwerpunkt Hz | Leistung <500Hz | Leistung >2500Hz |
|---|---:|---:|---:|
| Schnee | 404 | 81,6 % | 0,1 % |
| Gletschereis | 1228 | 64,2 % | 23,6 % |
| Kristalleis | 3249 | 0,3 % | 56,7 % |

Die ursprüngliche Gletscherfraktur war spektral zu ähnlich zu Schnee
(437 Hz Schwerpunkt, 2,4 % oberhalb 2500 Hz). Nacharbeit: mehr scharfer
Splitteranteil bei erhaltenem tiefem Bruchkörper; der finale Vergleich
ist jetzt objektiv unterscheidbar, nicht lediglich unterschiedlich laut.

[Anonym geordnete RMS-abgeglichene Hörprobe](blind-materials.wav).
Je Abschnitt ca. 0,82 s Materialkontakt plus kurzer Bruchimpuls
(−22 dBFS RMS), 0,22 s Abstand; Reihenfolge in
[gesondertem Schlüssel](blind-materials.order.txt), nicht im Ton eingebettet.
Die Probe ist aus den tatsächlich vorliegenden PCM-Assets, **kein**
Ingame-Mitschnitt. Agenten-Audiotransfer wurde versucht; Tool meldete
ausdrücklich, dass Audioinput nicht unterstützt wird. Daher kein
erfundenes subjektives Hörurteil und keine behauptete Hörerkennung.

## Laufzeitvertrag

Der autoritative E97-EditSummary vermerkt einen wirklich entfernten
repräsentativen Zellenpunkt pro Material. E97 sammelt begrenzt maximal
24 stärkste direkte Kontaktproben je Ursache/Material, ohne Spielwerte
oder Schichtdaten anzutasten. Der Report wird nur nach E101-Buchungscommit
in TickVolume publiziert. E110 transient repliziert passende
Kontaktmetadaten über bestehende Volume-Pakete, keine Audio- oder
Speicherdaten. Mit Receipt.seq, tatsächlicher Materialmenge und
bestätigter aktueller Oberfläche geprüft. Duplicate, Auto-Rest,
Wärmerest ohne Entfernung, Entwicklungsoption, Snapshot/alte Historie
lösen keine neuen E110-Sounds aus. Keine zusätzlichen physischen
Fragmente, keine Kollision oder Gutschrift durch Partikel.

Der bestehende Schrittimpuls wählt im Volumenmodus tatsächliche
geerdete Schicht und berechtigte Stationsplattform, der alte
Flächenmodus bleibt unverändert. Reibungsschleifen gehen mit
bestätigter Abtragsaktivität, kurze Fraktur je Ursache/Material
mit Mindestabstand und zusätzlicher globaler Begrenzung.
Waldwind/Naturlaute verwenden tatsächliche freigegebene Baumgruppen
und räumliche Position; keine lautmalerische Behauptung über
vollständig vereiste Biome.

Die tatsächliche Spielabnahme (Motor/Scanner/Partner zusammen, Mixer,
Loopstop, Gast+Rejoin und unbeschrifteter Hörvergleich im echten Mix)
ist bis zum integrierten Build und seiner Aufzeichnung ausdrücklich
offen. Pegel-/Spektral- und Unit-Test-Nachweise sind nicht gleich
subjektiver Hörabnahme.

### Isolierter Fixed-Seed-Wiederholungsversuch 769cc64

Der einzelne ausdrücklich freigegebene native Snow-Host/Gast/Rejoin-Versuch mit markiertem EISTEST1-Testspielstand hat die technische Abnahme **nicht** erreicht. Tatsächlicher Seed42-V4-Save über den normalen Save-Auftrag erfolgreich (Exit 0, 17.198 B, SHA256 `6F0647CD6C090CE064B15922E05F2297EED38607ED883F1EA145A72DFE306523`); unveränderte eingefrorene EXE, Balancing und Audio-Manifest, aber Host vor Spielhandlung mit `ICE_MIX_FAILED ... fixed E110 seed must be actual unmodified seed42 V4 round`, Runner Exit 1, keine akzeptierten Runs/Pairs, eigene Prozesse vollständig beendet. [Bereinigtes tatsächliches Ergebnis](fixed-seed-rejected-769cc64.json). Die kurzen fehlgeschlagenen Prozessaufnahmen belegen keinen Mix und werden nicht als Klangnachweis verwendet.

Ursache der fehlerhaften QA-Prüfung: `economy/ledger.rs::setup_ledger` zieht bei jedem echten Rundenstart den bereits gekauften Atem ab: `max(0, startgeld − werkzeuge.atem.preis)`. Im eingefrorenen Balancing sind beide 0,01, also ist der vollkommen unveränderte Startkontostand 0,00 statt der bisher fälschlich geforderten 0,01. Der korrigierte Review-Guard berechnet denselben echten Startbetrag, fordert zusätzlich markierten Review-Kontext, Runde/Profil Seed42, exakt unveränderte Menge und Einnahmen, leeren Beleg-/Bonus-/Fuhrparkzustand und ausschließlich den bezahlten Start-Atem. Kein Kontostand wird repariert oder künstlich gesetzt. Gezielter CPU-Regressionspfad `actual_marked_seed42_v4_guard_accepts_paid_start_and_rejects_modified_wallet_progress` erst nach tatsächlichem Testlauf abhaken: normale Session/Shop/Ledger-Runde, tatsächlicher markierter V4-Save und validierter Host-Load, veränderte Geld-/Fortschritts-/Seed-/Inventarwerte werden abgelehnt. Keine weitere native GPU-Wiederholung in dieser Runde; endgültiger visueller/akustischer Nachweis bleibt offen, entsprechend Nutzervorgabe bei der finalen Abnahme bündeln.
