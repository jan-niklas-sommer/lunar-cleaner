# E194 - Volumenwirtschaft / E111-Kalibrierung

**Teilabnahme, kein Regel-/Balancing-Edit.** Ausgang `1bf04aa`. Der Python-Simulator liefert eine eigene volumetrische Rechenstrecke neben E192/E193, keine Umbenennung der Flaechenrate. Er laedt ausschliesslich die zentrale TOML und bestehende Rechenformeln; Spielspeicher, Gameplay und Balance-Datei wurden nicht beschrieben. Das Ticket bleibt wegen fehlender regulaerer nativer Duo-Runde fachlich offen.

## Reproduzieren

Vom Repo-Wurzelpfad (Python >=3.11):

~~~powershell
python -B tools/simulation/test_volume.py -v
python -B tools/simulation/volume.py --seconds 7200
python -B tools/simulation/volume.py --scenario-only --profile assets/balancing.toml --players 2 --seed 44 --strategy supply --tariff eis 1.25
~~~

Die Kalibrierung bindet sich an die SHA256 des E111-Profils, der nativen Receipt-Datei und der dokumentierten CPU-Messung, wahlweise mit ausschliesslich normalisierten Zeilenenden. Abweichende Inhalte brechen bewusst ab. Andere neue Profile bleiben mit `--scenario-only` benutzbar; das ist dann eine ungepruefte Schaetzung. `--no-supply` zeigt begrenzten Anfangstank ohne Gasanschluss. Ein expliziter Vergleichs-Tarif erzeugt nur eine neue In-memory-Kopie. CLI-Ausgabe ist stdout, keine automatischen Datei- oder Spielaenderungen.

## Methode: gemessen / Fit / held-out sauber getrennt

- Herkunft: [echtes E111-CPU-Protokoll](../../docs/volumen-balance.md) und [native Solo-Receipt a1fe00d](../../docs/review/e111/a1fe00d/results.json). Die Kontrollstrecke arbeitet auf frischem Schnee in 30-Hz-Festschritten, erster Impuls bei Tick 0 und Funkenfolge ceil(7,5*n). Beide Spieler nutzen getrennte Trefferpunkte; das Teamkonto bezahlt Atem und die zwei Freischaltungen tatsaechlich. Keine Feldboni, kein automatischer Rest und kein geschenktes Testgeld in dieser Fruehstrecke.
- E100: Nennflaechenangebot mal Referenztiefe mal Referenzwaermebedarf, quantisierte Mikro-SWE, je Material eigene Effizienz/Waerme pro m3. Bezahlt werden nur abgetragene m3 zum Materialtarif. Fit ausschliesslich aus dem dokumentierten Solo-Volumen/Erloes und erwarteten diskreten 31 Atem-/127 Funkenimpulsen: reale Fangquote Atem **0.9749992903**, Funke **0.9621166034**. Das ist eine kontrollierte Schnee-Approximation, nicht ein universeller Wirkungsgrad.
- Die E111-Doku meldet fuer Seeds 42/43/44 identische Werte auf Tabellenpraezision, keine separaten Rohzeitreihen. Seed 42 Solo ist Fit. 43/44 Solo und alle drei kontrollierten Duo-Protokolle werden separat als held-out verglichen, aber keine unabhängigen menschlichen Runden behauptet.

| E111-Abschnitt (zweiter Kauf: Zeit seit erstem Kauf) | gemessen s | nominal s | Fit-Fangquote s | Delta fit s |
| --- | ---: | ---: | ---: | ---: |
| CPU Solo Feuerstein | 30.033 | 29.0333 | 30.0333 | +0.0003 |
| CPU Solo Feuerzeug | 31.533 | 30.3000 | 31.5333 | +0.0003 |
| CPU Duo Feuerstein (held-out) | 15.033 | 14.0333 | 15.0333 | +0.0003 |
| CPU Duo Feuerzeug (held-out) | 15.800 | 15.0333 | 15.8000 | 0.0000 |
| Nativer Solo Feuerstein | 36.390 | - | 30.0333 ohne Route | -6.3567 |
| Nativer Solo Feuerzeug | 33.584 | - | 31.5333 ohne Route | -2.0507 |

Die native Solo-Szene ist die reguläre automatisiert gesteuerte Strecke ueber Menue, Rampe, Zielbewegung und Shop, kein menschlicher Durchlauf. Ihre Mehrzeiten +6.357 / +2.051 s koennen als route-spezifischer Solo-Fit verrechnet werden; das passt definitionsgemaess exakt, ist **keine Validierung** eines unabhängigen nativen Playtests. Der Report enthaelt alle 28 Vergleichszeilen samt Abweichung und Prozentwert. Eine echte regulaere Zweispielerrunde unter demselben Profil fehlt; die Host-/Gast-Kachel-/Ledger-Paritaet der E111-Kontrolle oder ein beschleunigter V4-Flottenpfad sind kein Ersatz.

## Explorative Volumen- und Versorgungsstrecke

- 1-s Arbeitsschnitte ueber endliche geordnete Schichtpakete. M3 = Feldteilflaeche mal echter Schichtdicke; positive Ausgangsdicke einmal wie Rust auf mm gerundet, oberes Material muss zuerst wirklich entfernt werden. Materialblockade sperrt darunterliegende Schichten. Automatik startet je Feld erst am 98%-Punkt; maximal 2% Restvolumen zum niedrigeren Material-/Rest-Basistarif, Bonus genau einmal und mit tatsaechlich vorher abgeschlossenen Feldern. Fruehe E111-Fangquote nur fuer Schnee/Atem und Schnee/Funke, nicht ungezielt auf harte Schichten extrapoliert. Jeder Toolwechsel, Kauf, Weg, Aktivitaetsverlust und Team-Ueberlappung beeinflusst den Takt.
- Felder sind **synthetische E90-Mittelflaechen** mit endlichen geordneten Parcels, lokaler Starteranteil und seed-deterministisch variierte Dicken aus den konfigurierten Min-/Max-Grenzen. Sie sind keine ausgelesenen E96-Feldkoerper und die Konfigurations-Verteilungsgewichte werden nicht als Volumenanteile ausgegeben. Keine echte 3D-Weg/Kollisions-/Impulssimulation, kein Problem der alten Flaechenwaehrung. Gerade die hohen idealisierten spaeten Einkommen der Szenarien sind kein Nachweis fuer das reale Kampagnentempo.
- Die 98%-Kontrolle nutzt die echte E111-Testsaeule (3m Gletscher ueber 40mm Alien) und mittlere Flaeche des symmetrischen 12-Felder-R=1-Testplaneten. Erwarteter fremdartiger Auto-Rest 0.041887902047864m3 vs gemessene 0.041887902m3, Delta 4.79e-11; Restfraktion 2%, Bonus100, zweiter Abschlussversuch 0. Die 6.500s und die gesamte Direkt-/Restzahlung der echten E111-Disc werden absichtlich nicht auf das isolierte mittlere Zielfeld gefittet, da der reale Disc Nachbarfelder beruehrt.
- Unimog/Hovercraft-Waerme aus E100-Maschinenprofil und nominaler Breite/Tempo, eine Gasmaschine mit einem echten bezahlten Kauf (voller Anfangstank wie Fleet); Netzbaupreis plus Pipe-Laenge, tatsaechliche Verbrauchs-/Lieferrate. Erreichbarer Gasfund/Station (explizite Szenarioannahme), Hin-/Rueckfahrt und Betankung sind Stillstand der Modellcrew. Tank wird erst nach abgeschlossener Servicephase wieder gutgeschrieben, Jahres-/Sonnen-/Lade-/Mehrfahrzeug-Konflikte und Robotik nicht modelliert. Ohne Station nach Entleerung nur Handarbeit. Preisvergleich `eis` 25 -> 31.25 ist eine reine Kopie; die zwei fruehen Schneekaufzeiten bleiben dadurch unveraendert. Feld-/spaetere Kaufzeiten und Einkommen im JSON getrennt je Strategie und Profil.

| 2h, Seed42, nur Gasstrategie | Netz | aus Station L | Motorverbrauch L | Servicezeit s | Einkommen |
| --- | --- | ---: | ---: | ---: | ---: |
| Solo | nein | 0 | 120.000 | 0 | 72697.80 |
| Solo | ja | 2160 | 2243.483 | 1246.154 | 310967.85 |
| Duo | nein | 0 | 120.000 | 0 | 78899.98 |
| Duo | ja | 2280 | 2324.843 | 1315.385 | 322606.25 |

Dies sind echte ausgefuehrte **Python-Szenarioergebnisse**, keine Spielmessungen. Die Rechnung bewahrt Anfangstank + Lieferung - bezahlte Arbeitszeit * Verbrauch = Rest, bezahlte Bauten und positive Kasse. 18 vergleichende Baseline-/Kopie-Paare (3 Seeds, beide Spielerzahlen, drei Strategien), plus 4 separate Gas-Stresslaeufe = 40 Szenarioausfuehrungen. Groesste berechnete Auto-Restquote ueber die 36 Paarlaeufe 0.020000000000005333 (Gleitkommafehler < 1e-14). Das erste Feld im nominalen Solo instant Szenario mit +25% Eisvergütung endet 16 s frueher, Duo 9 s; keine Preisempfehlung oder Produktivwert-Aenderung daraus abgeleitet.

## Nachweis / Rest-Gate

- `test_volume.py -v`: **6/6 bestanden**, einschliesslich physischer Materialblockade, Familienresistenz, Tiefenvolumen, einmaliger Rest-/Bonuszahlung, nativer Quellenbindung, gehaltenem CPU-Duo, Supply/Stillstand und deterministischem Profilvergleich. Kein GPU-/Cargo-Lauf.
- [Referenzprofil](volume_profiles/baseline-e111.json) und [vollständiger Vergleich](volume_profiles/verified-comparison.json) sind aus den realen vorhandenen Belegen reproduzierbar. Zwei volle CLI-Laeufe wurden tatsaechlich ausgefuehrt und waren byteidentisch (138361 Bytes, SHA256 `c87edf6b07692a0aaf3dda1ac014db515af0798e8c4acf5de1dd41c0ae7d20b0`, zusammen 7.196s). Zentrale TOML vorher/nachher unveraendert `016C21ED0E94F6816C476869F8DA782630886903F9E3B52A1C6AA721AC51D1E0`.
- Offen: echte regulaere native Solo/Duo-Runden mit gleichen Profilen und dokumentierter Route/Aktivitaet/Versorgung, neue unabhängige Meilensteinabweichungen, Langzeitspiel mit Feldwechseln/Supply und reale Koop-Rejoin-/Netzbedingungen. E194 erst dann als vollstaendig abgenommen markieren.

## Integrierte Profilbindung

Die neue additive Kampagnenkonfiguration E113 veraendert die SHA der zentralen TOML, auch wenn alte Volumenwerte unveraendert sind. Darum verwendet die Kalibrierung ohne explizites --profile die exakte LF-Kopie von assets/balancing.toml aus Commit 1bf04aa ("e111-frozen-balancing.toml"); ihr SHA-256 bb196a7d677dd8e07835e0e8cb8595819e751406518ca36d2dc2a406130c4d32 entspricht dem dokumentierten historischen E111-Profil. Der Scenario-only-Modus verwendet weiterhin die aktuelle zentrale TOML; ein explizit anderes Profil wird von der Kalibrierung unveraendert abgewiesen. Keine Neu-Fit- oder Live-Preisaenderung.
