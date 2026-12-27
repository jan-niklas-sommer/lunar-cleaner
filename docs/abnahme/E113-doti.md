# E113 - Kampagnenprofil-Vertrag und Rechenhilfe

## Umsetzung

Die bisherige `Balancing`-Struktur bleibt unverändert (Postcard/Rundennachricht/V4). Der vorhandene produktive TOML-Ladepfad prüft nun zusätzlich den optionalen Abschnitt `[kampagne]`; bestehende Dateien ohne diesen Abschnitt bleiben gültig. Kein zusätzlicher positional field, kein neues Legacy-Default, keine stille Ersetzung alter Einstellungen. Die neue `Balancing::load_campaign_bundle(path)` / `parse_campaign_bundle` liefert `CampaignBundle { values, strata, campaign }`; `require_campaign()` ist der explizite Gate für neue Kampagnen, `with_campaign_profile(path)` wählt vor dem Weltstart ein alternatives geprüftes Kampagnenfragment.

Die Standard-Ergänzung ist [standard.toml](../../assets/campaign-profiles/standard.toml); sie ist genau einmal an die zentrale `assets/balancing.toml` anzuhängen, sobald die E227-Shell-Änderung integriert ist. Die zweite [playtest_kompakt.toml](../../assets/campaign-profiles/playtest_kompakt.toml) ist ausschließlich eine auswählbare Testvariante. Beide haben bewusst unterschiedliche neue Kosten, Tageslängen und künftige Weltgrößen. Alle alten Preise, Keys, Physik und Grid-Grenzen gelten unverändert. **Die vorgeschlagenen neuen Zahlen sind nicht wirtschaftlich abgenommen.**

| Bereich | Vertragsdaten und Folgeticket |
| --- | --- |
| Forschung | fünf typisierte Kauf-/Wirkungskurven, E128 steuert echte Effekte und Voraussetzungen |
| Station | Werkstatt, Hangar, Industrie und Raumhafen; E129–E131 buchen die passenden Stufen |
| Fahrzeuge | zusätzliche Motor-, Turbo-, Tank- und Anbaupfade; E132/E133 bestimmen jeweilige Kompatibilität, keine Ersetzung der produktiven Breite-/Tempo-Wege |
| Orbit | Laser-/Mini-Sonnen-Preise und Ladedauer/Laufzeit; E140/E141 integrieren autoritative Aktionen |
| Folgeplaneten | stabile IDs, Radius, Zielfeldfläche, Gravitation, Temperatur, Eisdicke; E142/E143 definieren Prestige-/Weltwechsel |
| Tag/Nacht | Tageslänge, Achsenneigung, Startphase; E126 konsumiert die bestätigte Weltzeit, keine neue Uhr oder Präsentation in E113 |

`PurchaseCurve::upgrade_price(current_level)` rechnet `basis_preis * preisfaktoren[aktuelle_stufe]` ohne Rundung, identisch in Python. `effect(level)` ist der Faktor für die jeweilige bereits gekaufte Stufe, 0 bedeutet Start (genau 1). Keine Kosten nach letzter Stufe. Die vorherige `catalog::upgrade_price` bleibt Quelle der produktiven Width-/Tempo-Kosten; Python verwendet dafür denselben Schritt-/Nullnutzenvergleich. `CampaignSettings::price_table` erzeugt 57 stabile Preiszeilen (33 neue, 24 bestehende). Neue Preis-/Wirkungskurven müssen streng wachsen, positive endliche Werte und ein korrektes Basisniveau aufweisen; selbst ein Überlauf des Produktpreises wird mit exaktem Schlüssel abgelehnt. Folgeplaneten benutzen die geprüfte E232-Gridgrenze, einschließlich f32-Radius und tatsächlich gerundeter Feldzahl.

## Prüfbefehle

```powershell
python -B tools/balancing.py --kampagne-preise --kampagne-profil assets/campaign-profiles/standard.toml
python -B tools/balancing.py --kampagne-preise --kampagne-profil assets/campaign-profiles/playtest_kompakt.toml
python -B tools/test_volume_balance.py
cargo test --locked --offline --bin eisplanet e113_ -- --nocapture
```

Python: beide Dateien erfolgreich geladen, jeweils 57 Preise, 24 bestehende Preiszeilen exakt gleich, 33 neue im Verhältnis 2:1, absichtlich ungültige Forschungskurve mit Schlüssel `kampagne.forschung.thermodynamik.preisfaktoren[1]` und übergroße Folgeplaneten-Gridgrenze abgelehnt. Vorhandene sechs Volumen-Rechenhilfetests bestanden; regulärer Volumenreport läuft weiterhin. Rust-Gate im integrierten Build ergänzt: vergleicht dieselben 57 Schlüssel und exakten IEEE-754 Preisbits, testet tatsächlich serialisiertes/deserialisiertes Legacy- und separates Campaign-Payload, mehrere ungültige Kurven/Überlauf, E232-Rundungsgrenze und dieselbe ungültige TOML-Variante im Python-Validator. Noch kein redundanter paralleler Gesamtbuild gestartet.

## Offene produktive Gates und Schnittstelle

E114/E128 müssen die getrennte, validierte Kampagnenkonfiguration beim Host einfrieren, mit der neuen Campaign-ID persistieren und in der tatsächlichen Kampagnen-Replikation an Gäste geben. Niemals lokale Gast-TOMLs nachladen, wenn ein Host diese Werte bestimmt. Die neue typisierte Ressource `CampaignSettings` ist dafür serialisierbar, aber E113 führt ausdrücklich **keine** eigenständige V4-/Netzwerk-Migration ein. Bis dahin ist die CPU-Roundtrip-Parität eine technische Quote-Prüfung, keine echte installierte Zwei-Rechner-Kampagne. E113s finale fachliche Abnahme bleibt dem koordinierenden Hauptagenten vorbehalten.
