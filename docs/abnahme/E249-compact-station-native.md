# E249 / E248 / E268: Native Originalstation mit Compact-Solo-Storage

## Quellstand - Phase A

Die vorbereitete Originalstations-Kette kann eine ausdruecklich gewaehlte
Compact-Extended-Solo-Storagevariante an denselben bestehenden echten
ExtendedSessionOwner und die echte GlobalSessionBridge uebergeben.
Keine zweite Welt, kein alternativer Gameplaymodus und keine Migration.
Die bisherige V5-Originalstation wird weiterhin durch dieselbe alte
prepare-Schnittstelle mit compact_station=false gestartet.

Die neue prepare_selected-Schnittstelle fixiert die Auswahl einmal vor
dem asynchronen Laden derselben Originale, verifizierten HD-Baumbank,
Fleet-Modellbank, Original-Homebase-/Stationsplan und eingefrorenen
Forschungs-/Zeit-/Fleet-Termen. Ein Restore verlangt exakt die gewaehlte
Endung: legacy .forest-globe-checkpoint oder explicit
.forest-globe-compact-extended-checkpoint. Der Dateiname selbst waehlte
das Profil nicht; falscher Slot scheitert, kein Retry auf den anderen
Loader.

Beim Abschluss wird ausschliesslich der ausgewaehlte echte prepared
Station-Solo-Konstruktor aufgerufen. Compact-Resume verwendet denselben
DetachedStationCheckpointWitness fuer den tatsaechlich gespeicherten
bezahlten Stationsstand. Keine aktuelle Renderpose/neuere Live-Wand
ersetzt diese alte persistierte Quelle. Die bestehende Finish-Station-
Quarantaene bindet dieselbe tatsaechliche Fleet, die Originale, den
gespeicherten Wallet-/Frost-/Story-/Weltzeitstand und den exakten
StationActivationGuard. Expliziter Owner-/Bridge-Readback muss die
Storageauswahl erneut bestaetigen; keine alternative Freischaltung,
kein Dummy-Tick, keine erfundenen Station-/HD-/Kollisionsbelege.

## Phase B: noch nicht freigeschaltete Auswahl

Die tatsaechliche Feldbuch-Auswahl muss erst die einzelne immutable
Storagewahl und den eigenen privaten Compact-Extended-Station-Slot
an prepare_selected uebergeben. Bestehende Standard-, V5-, Host-/Gast-
und standalone Compact-Tool-only-Auswahl bleiben getrennt. Das
bestehende Save/SaveNew im ExtendedSessionOwner routet dann nur die
explizit gewaehlte echte Compact-Autoritaet in den atomaren neuen Slot.
Native Start/Continue/F5/Leave, tatsaechliche Originalstation mit Fleet,
Save/Restore derselben Paid-Correction und restliche gemeinsame
E250-Abnahme sind noch nicht ausgefuehrt.

Kein Build, CPU/GPU-Test oder nativer Lauf in dieser Phase.
