# E245 – Gemeinsame Veröffentlichung von Erde und Schneehülle

Quellkorrektur für den tatsächlich beobachteten grünen Fernstreifen / weißen
Nachlade-Pop bei der UFO-Fahrt. Keine lokale CPU-, GPU- oder Laufabnahme.

## Befund am echten Pfad

- `GlobalStreamRender` baute/stagte vollständige Erd-/Wasser-LOD-Gruppen,
  veröffentlichte sie jedoch sofort nach der geometrischen Kantenprüfung.
- `sync_snow` sah erst anschließend aktive Eltern (`!part.staged`); der
  alte reine Erd-Swap entfernte sein Kind, die neue Erde blieb bis zu einem
  der höchstens sechs Schneebauten pro Frame sichtbar grün. Je nach Fern-
  Backlog waren das mehrere Frames, keine geänderte Eis-/Wirtschaftslogik.

## Neuer tatsächlicher Pfad

- Derselbe `GlobalStreamRender` hält bestehende sichtbare Erde und Schnee
  bei LOD-Wechseln gemeinsam fest. Zwischen Stage- und Publish-Phase liest
  der native Frost-Owner die exakte nächste versteckte Erdanforderung und
  baut die tatsächliche kanonische Schneehülle aus derselben Geometrie,
  aktuellem `FrostSurface`, unverändertem Refinement und echten Materialien.
- Eine getrennte *versteckte* `GlobeSnow.staged`-Zuordnung enthält genau
  Request, Eltern-Entity, optionales wirklich erfolgreich leeres Ergebnis
  oder tatsächliches Kind/Mesh, und Build-Tick. Keine Ersatzdecke und keine
  fiktive Schneeanzeige. Die Freigabe prüft alle echten ECS- und Asset-
  Referenzen für jeden Teil derselben kompatiblen Kanten-Gruppe. Mindestens
  ein vorheriger Stream-/Extraktionsrahmen war die neue Hülle versteckt.
  Erst danach wird die ganze Gruppe durch den einen vorhandenen Stream
  atomar sichtbar, nie alte und neue Erde parallel. `sync_snow` übernimmt
  danach den exakt veröffentlichten Parent in die bestehende `resident`-
  Liste und gibt nur alte eigene Mesh-Handles frei.
- Alle bestätigten lokalen/Host-/Gast-/Fleet-/Roboter-Schneeadressen werden
  über dieselben bestehenden Delta-Pfade auf die tatsächlich sichtbaren
  **und** versteckten Stream-IDs geroutet. Keine Vollplanetensuche. Ein
  neuer Dirty-Receipt widerruft auch die versteckte Schneefreigabe; alte
  sichtbare Dirty-Jobs haben Vorrang. Insgesamt bleiben höchstens sechs
  tatsächliche Schneebauten je Frame, die bestehenden Erd-Build-/Stage-
  und Kanten-Gruppenbudgets unverändert. Versteckte Dirty-Bits überleben
  einen budgetbedingt noch nicht ausgeführten Ersatz.
- Session-Wechsel, verlorener Frost-Owner, Rücksetzung, Bindungs-/Sequenz-
  Rücklauf, fehlendes tatsächliches Kind oder Frost-Historie dürfen keine
  bloße Erde zeigen: alte Paare werden widerrufen, kompatible Erd-/Wasser-
  Assets verborgen wiederverwendet, inkompatible freigegeben. Neue Shells
  stammen nur aus dem tatsächlichen aktuellen Owner. Der normale Kamera-
  /Observer-Readiness-Pfad bleibt erhalten. Detaillierte PBR-Texturen sind
  optionale Materialien über derselben Hülle, keine Voraussetzung für
  den echten opaken/kanonischen Schneebefund.
- Native Fieldbook-/Solo-/Host-/Gast- und Flotten-Spielpfade verwenden die
  Kopplung. Historische explizite GPU-/CPU-Proof-Routen und andere generische
  Stream-Benutzer bleiben im bisherigen Pfad. Keine Save-, Frost-, Terrain-,
  Balancing-, Fahrzeug- oder Hitreg-Mutation durch diese Darstellung.

## Gemeinsame Abnahme / offene Nachweise

1. Native UFO-Fahrt mit hoher Geschwindigkeit und wechselnder Höhe durch
   verschneites und zuvor tatsächlich freigeschmolzenes Gelände. Kein grünes
   Neuchunk-Flash, keine falsche neue Schneeüberdeckung; alte LODs bleiben
   sichtbar, bis ihr wahrer Ersatz existiert. Beobachter-Bereitschaft,
   `deferred_snow_groups_this_tick`, `active/staged_chunks`, actual Mesh-
   /Material-/Handle-Anzahl und Framezeit gemeinsam prüfen.
2. Tatsächlicher Frost-Receipt während einer wartenden Ersatz-LOD und an
   beiden Seiten einer Kante: kein stale neuer Parent. Staged-Dirty bleibt
   über Build-Budget-Grenze erhalten, Körper-/Geometrie-Kantenwechsel atomar.
3. Echter kompletter Frost-Owner-/Gast-Rebind oder Weltwechsel: kein altes
   sichtbares Paar, keine zurückgelassenen Asset-Handles. Empty/versunkene
   echte Shells dürfen nach erfolgreicher Prüfung ohne Kind veröffentlicht
   werden. Ungeladenes/fehlendes Kind darf niemals als Empty gelten.
4. Kein Dithering-/GPU-Ready-Pass behauptet: der frühere grüne Nachlade-Pop
   wird durch gekoppelte CPU-/ECS-Veröffentlichung korrigiert, tatsächliche
   GPU-Asset-Verfügbarkeit, verbleibende Form-LOD-Überblendung und
   schnelle Sichtfeldabdeckung müssen nativ geprüft werden. Beliebige
   Teleports außerhalb der vorhandenen begrenzten Stream-Abdeckung können
   korrektes Gelände erst nach der begrenzten Paar-Bereitstellung zeigen;
   es wird kein Fremdterrain und keine vorgetäuschte Fernschneedecke erzeugt.
