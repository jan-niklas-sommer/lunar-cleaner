# E265 · Erster Spielablauf / Tutorial (Playtest 30.12.2026)

Owner-Fund 17:42 CET: Einkauf von Ausrüstung, Fahrzeugen und
Fahrzeug-Upgrades sowie echte Gebäudeplatzierung brauchen eine kurze
integrierte Orientierung. Kein zweiter Shop, kein künstlicher Kontostand,
keine synthetische Tutorial-Belohnung, keine Änderungen an Assets/Studio.

## Native Anschlussweise

- Neue bestätigte Solo-/Host-Karriere: nichtmodale, zeitlich wechselnde
  Hinweise im bestehenden Lunex-Notice-Feld (dessen tatsächliches Limit
  31 Zeichen ist). Keine neue Szene, Kamera, Eingabesperre, Auszahlung oder
  save-/wire-relevante Daten. F1 schaltet aus und öffnet erneut, sofern
  die Taste nicht in den bestehenden Controls anderweitig gebunden ist.
  Resume, Guest, lokale Split-Sessions und HD-Sandbox werden nicht mit
  einem neuen Karriere-Tutorial versehen. Lokale Solo-/Host-Resume kann
  freiwillig F1 aufrufen. Controller-Hinweise benutzen die aktuelle
  Tastenbelegung; die Führung blockiert nicht und endet nach echten
  Menübesuchen ohne Pflichtkauf. Eine explizite Controller-Toggle-Zeile
  im Studio-Pausemenü ist noch keine Änderung dieses Core-Pakets.
- Fortschritt durch bestätigte Fläche relativ zum ersten tatsächlichen
  Karrierewert, echte sichtbare Werkbank, tatsächliche autorisierte
  Fahrzeuggarage und aktuelle weltgebundene Industrieangebote. Ein
  Besuch zählt als gesehene Bedienung, niemals als getätigte Transaktion.
  Die Garage zeigt ihre eigenen echten Fahrzeugstufen, Preise,
  Auswahl-/Kauf-/Einsteigebeschriftungen; Upgrade-Weg ist nächste
  freigeschaltete Fahrzeugstufe, nicht ein fingierter Upgrade-Knopf.
- Bauplatz: freien trockenen Boden in Basisnähe vor dem Feldbuch
  anvisieren; Pause > Feldnotizen > Versorgung & Forschung >
  Angebot prüfen > bestätigten Kauf auswählen. Tatsächlicher Bauplatz,
  Geld, ID und Anschlüsse bleiben bei der bestehenden bestätigten
  Industrieautorität. Forschung nutzt deren tatsächlichen Rangdialog.
- Nur tatsächlich vorhandene Fahrzeug-/Industrieautorität wird
  angeleitet; Compact-Fallback ohne Garage/Industrie meldet am Ende
  explizit fehlende Bereiche anstatt sie zu erfinden.
- HUD-Ladestatus, Wetterwarnung, Fehler und echte Kaufresultate behalten
  Vorrang. Nur der alte positive Status „Werkzeug ausgerüstet“ kann nach
  einem tatsächlich bestätigten ShopOutcome und mindestens fünf Sekunden
  zugunsten der Guide-Notice in der Darstellung zurücktreten; Status
  selbst bleibt unverändert. In Feldnotizen/Versorgung wird nur eine
  bislang leere Untertitel-Notice ergänzt.

## Abnahme

Quellkandidat, keine neue native Freigabe. Drei fokussierte Unit-Tests:
bestätigte Fläche/Catalog-/Garage-/Industrie-Besuche, fehlende Fähigkeiten
und optionaler Guide-Neustart, DE/EN-Notice-Limit bei Standardtasten sowie
Schutz positiver/negativer Statusmeldungen. Rust-Syntax und Git-Diff werden
statisch geprüft; Cargo-/Spiel-/GPU-Läufe bewusst nicht gestartet, solange
User-Playtest und fremde Compiler laufen.

E250: Im exakt gepinnten vollständigen Build neue Solo- und Host-Karriere
(am tatsächlichen aufgetauten Homebase-Start) beginnen. Alle Guide-Hinweise
mit tatsächlich gemappter Tastatur/Controller, selbst gewählte Reihenfolge
und unzureichendes Geld prüfen; Shop öffnen, Kauf ablehnen/bestätigen,
Garage bei der Basis öffnen, höheres Fahrzeug wählen, auf trockenen
Bauplatz zielen, Feldbuch-Angebot prüfen und echten Bau bestätigen.
F1 aus/an und Resume, falsche Rolle, Fehler/Wetter, 720p und Ultrawide
sowie DE/EN nachweisen; keine künstlichen Käufe, kein verlorener Fokus und
keine Abweichung von bestehendem Save-/Koop-Ledger. Die Normal-Start-
Homebase-Regression E247/E289 bleibt unabhängig offen; diese Guide-
Änderung ist kein Beweis für deren Laufzeit.
