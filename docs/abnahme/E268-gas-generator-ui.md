# E268 – Gasgenerator: alter nativer Feldbuchpfad

Quellstand, **nicht ausgeführt**. Die neue tatsächliche Kernvariante
`BuildKind::GasGenerator { from, speicher }` bleibt im bisherigen
Einzel-Anschluss-Pfad ausdrücklich gesperrt. Dieser Pfad kennt weiterhin
nur `BuildCandidate.link: Option<DVec3>`; er darf niemals einen der beiden
`BuildLinks::Generator { gas_from, storage }`-Anker unterschlagen.

- Platzierung weist diese Bauart vor der eigentlichen Bodenabfrage ab.
  Auch die Verbindungsauflösung und der Bestätigungsweg lehnen sie ab.
- Ein gegebenenfalls vom Kern bereitgestelltes Ziel bleibt reine Ansicht,
  ohne Preisangebot oder dispatchbaren Befehl. Ein etwaiges nicht zum
  nativen Zweifachnachweis gehörendes Angebot wird nicht angezeigt und
  kann über den alten Bestätigungsweg nicht bezahlt werden.
- Die Beschreibung einer tatsächlich bestätigten Anlage nennt die beiden
  echten Verbindungs-IDs; insbesondere im Host-bestätigten Gast-Lesemodell.
  Eine Anlagenzeile ist kein Nachweis von Gasverbrauch oder Einspeisung.
  Der alte lokale Status nennt bei vorhandener Generator-Topologie daher
  ausdrücklich keinen bestätigten aktuellen Fluss statt „kein Verbraucher“.
- Speicher, Solarzelle, Gasanschluss und Pipeline behalten ihre bisherige
  Auswahl, physische Platzierungsprüfung und verbindliche Bestätigung.

Noch offen: tatsächlich nachgewiesene originale Gas- und Stromanschlüsse
samt nativer Dual-Link-Scene, explizit ausgewählter berechtigter Owner,
konkretes neues Feldbuch-Angebot/Bestätigung und gebundene aktuelle positive
Verbrauchs-/Einspeisebelege. Der verpflichtende zukünftige E250-Gruppentest
muss den alten gesperrten Weg sowie den dann echten neuen Kauf, beide
Anschlüsse, Wiederaufnahme und Verbrauch/Erzeugung prüfen. Kein neuer
Baupfad, kein Kaufbeleg, keine native oder visuelle Abnahme in diesem Slice.