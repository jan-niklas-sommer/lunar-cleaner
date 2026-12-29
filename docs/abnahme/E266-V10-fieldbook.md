# E266 / E249: V10-Studio-Feldbuch (Quellstand)

Expliziter nativer Host/Gast-Kandidat, noch keine technische oder grafische Abnahme.
Auf beiden Rechnern dieselbe verifizierte Fieldbook-/Extended-Assetbasis und das gleiche
World-Profil setzen; im aktuellen separaten Netzwerk-Kandidaten:

```powershell
$env:FOREST_FIELDBOOK = "1"
$env:FOREST_FIELDBOOK_EXTENDED = "1"
$env:FOREST_FIELDBOOK_CONFIGURED_HEAT = "1"
$env:FOREST_FIELDBOOK_GUEST_CONFIGURED_V10 = "1"
$env:FOREST_FIELDBOOK_GUEST_EQUIPMENT_V9 = "0"
$env:FOREST_FIELDBOOK_GUEST_ACTION_V8 = "0"
```

Die uebrigen bereits vorhandenen privaten Slot-/Einladungs-/Netzwerk- und Profilwerte
weiter explizit setzen. Das V10-Flag ist standardmaessig aus. Es ist weder mit V8/V9
noch mit den gegenwaertig rein lokalen Normal-Homebase-/Storage-Profilen kombinierbar.
Nur ein realer erweiterter, konfigurierte Waerme unterstuetzender Host/Gast-Bridge
wird vor Controls, erstem Poll und privater Einladung fuer V10 aktiviert. Kein
V10-zu-V9-Fallback, keine neue Welt-/Save-Identitaet nur durch die Wire-Auswahl; die
echte konfigurierte Waerme bleibt bereits Bestandteil des ausgewaehlten Weltprofils.

Die bisherige gemeinsame Host-Katalog-Lesestrecke (historischer Funktionsname V9)
transportiert in V10 bis zu 14 echte Angebote samt Host-Guthaben, Besitz und aktueller
Ausruestgeneration. Die vier konfigurierten Werkzeuge zeigen m^2/Impuls und
Impulszeit, die zehn direkten unveraendert m^2/s und Reichweite. Ein fehlendes Angebot
bleibt nicht freigegeben. Einkaufen und Ausruesten nutzen dieselbe bereits vorhandene
typisierte Anfrage und exakte Host-Antwort; keine Gast-Zahlung. Controller-Bumper
waehlen nur tatsaechlich besessene freigegebene Angebote, in bestaetigtem V10 bis 14,
in V9 unveraendert zehn. Beim V10-Beitritt bleibt das Feldbuch bis zur real bestaetigten
Ausruestung, Pose, Objekt-/Schneesicht offen; Inkompatibilitaet bricht sichtbar ab.
Die bestehende Host-Dekorfreigabe beruecksichtigt innerhalb der echten 10-m-
Nahregion auch das aktuelle authentifizierte V10-Werkzeug: direkte Angebote via
`server_pulse_profile`, konfigurierte ausschliesslich mit derselben bestaetigten
V10-Ausruestgeneration via `server_configured_profile`. Fehlende reale Terme
sperren die Nahszene statt einen unbestaetigten Freiluft-/Bodenkontakt zu behaupten.

Gemeinsame technische/visuelle Abnahme (Kollegen-Rechner, nicht hier ausgefuehrt):
- V8/V9/Legacy separat wie bisher; V10-Flag-/Konfigurationskonflikte abweisen.
- V10 zu V10: echte Katalogangebote, Besitz, Auswahl und Preis, Host/Gast-Kauf und
  Ausruestung mit jeweils passender Generation; Wiederholung/Abbruch ohne Doppelkauf.
- V10 zu V9/no-V10: kein stiller Rueckfall, keine freigegebenen Gast-Aktionen.
- Alle 14 aus echter Szene, die vier konfigurierten auch beim Gast mit real
  bestaetigter Aktivierung, Laufzeit, Kontakt/Abbruch, Audio und VFX; keine Scheinimpacts.
- Controller, Tastatur, Pause/Rueckkehr, Verbindungsverlust/Rejoin, aktuelle
  Katalog-Bindung und private Save-Slots pruefen. Kein zusaetzlicher nativer Proof hier.
