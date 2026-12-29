# E249 / E248: V12 Compact-Frost-Netzwerk

## Phase A - isolierter Quellcodec

V12 bleibt ausserhalb des bisherigen V1--11-Postcard-Parsers und ist
noch von keinem echten PreviewCoopHost/Gast ausgewaehlt. Der feste
FSTNET01-Header behaelt die echten WorldIdentity/Peer/Session-Felder,
die getrennte Version 12, Richtungs-/Reserved-/Laengenpruefungen und
eine Checksumme. Authentifizierung bleibt Aufgabe der tatsaechlichen
bestehenden Verbindung; der Codec erteilt keine Berechtigung.
Hello/Welcome und Resync verwenden die vorhandene bounded FRCREP01-
Darstellung des einen echten Compact FrostHost mit exakt gemessener
Frostflaeche, Peer-Frontier und beiden kompensierten Paid-Bits. Die
aktuelle Bindung muss im echten gespeicherten Peer-Frontier enthalten
sein; neue Session muss die vorherige uebersteigen. Die Byteobergrenze
bleibt 64 MiB inklusive existierendem Verbindungsheader. Eine volle
feine Kugel aus sechs ClearRuns wird nicht in Einzeltiles expandiert.

V12 Recovery fordert aus dem tatsaechlichen aktuellen FrostGuest genau
seine bestaetigte Source-Sequence und Paid-Bits. Der Host akzeptiert
keine zukuenftige Frontier und bei gleicher Source keine anderen
Paid-Bits; er liefert den einen aktuellen bounded Compact-Snapshot.
Keine Wiederholung alter bezahlter Aktionen und kein Replay ohne echte
historische Korrektur. FrostGuest::resync_compact prueft Monotonie,
einschliesslich gleicher physischer Maske und exakt gleicher Paid-Bits.

Neue V12-Deltas enthalten die bestehenden echten Leaf-Zustandszeilen,
den autoritativen akzeptierten Command und exakte vorher/nachher
Paid-Value-/Correction-Bits. Der echte FrostHost haelt nur einen
schwachen Pointer auf den unmittelbar zuletzt akzeptierten
Arc<ReplicaDelta> sowie genau dessen korrekte vor/nach-Werte. Kein
zweiter Frostzustand, keine zusaetzlich gehaltene grosse Delta-
Allokation, keine durch Replay/Restore/ACK erfundene Quittung. Nur der
aktuelle echte Arc kann als V12-Delta kodiert werden; gleichwertige
Kopien und superseded Deltas sind keine aktuelle Quittungsquelle.

Dynamische Row-Laengen/Tags/Sortierung/Koordinaten/Skalare werden
geborgt vor jeder Allokation validiert, maximal 400000 Leaf-Zeilen
und 4 Mio wirklich gescannte partielle Zellen. Vollstaendig bisher
unberuehrte Clear-Tiles verwenden dieselbe analytische Flachenregel,
kein pro-Clear-Leaf Zellumlauf. Aktueller Guest prueft exakt das
vorherige kompensierte Paid-Paar, naechste Source, physische
Vorher/Nachher-Skalare, echte Zahl geaenderter Zellen und deren
kanonische Flache (E248-Quadrilateral-Rundungstoleranz) vor dem einen
vorhandenen FrostGuest::apply. Duplikate allokieren kein Delta,
aendern weder Frost noch Paid-Frontier. Snapshot/ACK zahlt nichts.

Quellregressionen enthalten echte akzeptierte Compact-Quittung,
Nullquittung, manipulierte korrigierte Paid-Bits mit neuer Checksumme,
Duplikat und Source-Gap, echte Compact-Resync sowie physisch volle
feine sechs-Run-Checkpoint-Bootstrap-Fixture. Keine Ausfuehrung,
kein Build/CPU-/GPU-/Netzlauf in diesem Schritt.

## Noch offen (Phase B und danach)

Explizite separate Compact-Network-Profilauswahl (nicht die lokale
Compact-Extended-Station-Auswahl), tatsaechlicher PreviewCoopHost/
Guest-Handshake/Recovery mit diesem Codec, echte einzige Host-Wallet-
Gutschrift aus AreaReceipt plus kompensierten vorher/nachher-Bits,
kein Legacy-Snapshot im Compact-Netz-Owner. Authentifizierter optionaler
FRSTORC1-StoryView erst am wirklich akzeptierten Compact-FrostGuest-
Frontier. Historische V1--11-Varianten und die bestehenden lokalen
V5/Compact-Station-Profile bleiben unveraendert. Keine Netzaktivierung
oder Freigabe mit diesem Commit; E249/E250 bleiben offen.
