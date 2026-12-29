# E249 – V17 kombinierte statische Topologie, Wire-Quellphase B1

Noch keine produktive Menü-/Peer-/Topologie-Freigabe. Der V15-Wire-Vertrag
bleibt bytegleich. Er fordert weiterhin die exakte bisherige statische
FRINDVW1-Form und verweigert bezahlte Robot-Zeilen. Die neue eigens
versionierte V17-Lane ist ausschließlich für das neue kombinierte HD-Profil
vorgesehen; sie ist noch nicht im laufenden Socket-Owner registriert.

## Exakter begrenzter Vertrag

- Dasselbe authentifizierte Forest-Headerformat mit eigenständiger
  Wire-Version **17**; `Offer` / `Grant` / `Revoke` vom Host, `Ack` / `Revoke`
  vom Gast. Rollen, Größen, Version, aktuelle `SessionBinding` und
  vollständige Payload-Länge werden vor Dekodierung/innerer Allokation
  geprüft. Legacy-Host-/Guest-Decoder lehnen neue Frames ausdrücklich ab.
  Die zuverlässige Lane, monotoner Offer-Serial, aktuelle Challenge-Lease
  und authentifizierte Freigabe müssen noch im vorhandenen Peer-Owner
  implementiert werden; keine zusätzliche Verbindung oder Clock.
- `HdCombinedTopologyChallenge`: genau serial/source/frame/industry_revision/
  static_stamp, kein bezahlter Flächen- oder Bewegungsauftrag. Der
  sichtbare Stage-/Struktur-Stamp ist kein Kauf-/Asset-/Physikbeweis.
- Offer-Body `FRHDCST1`, Schema 1, feste 56-Byte-Kopfstruktur: exakter
  eingefrorener Station-Terms-Vergleichsstempel und Fleet-Modellbank-Tag,
  expliziter Stage Base/Workshop/Hangar, letzte bestätigte Stage-Purchase-
  Source/Frame (Base exakt ohne Kauf; bezahlte Stage benötigt existierenden
  positiven Frame innerhalb des aktuellen Source-/Frame-Frontiers), exakte
  eingebettete FRINDVW1-Body-Länge und expliziter tatsächlicher Robot-Count.
  Alle reservierten Bytes müssen null sein. Keine zusätzliche versteckte
  Zeile, beliebige neue Tags oder fremde Session.
- Der unveränderte eingebettete FRINDVW1-Body benutzt dasselbe vorhandene
  Wire-Preflight für Weltbindung, genaue Anzahl, `source`, `frame` und
  Obergrenze; `industry_revision` wird ebenfalls exakt verglichen. Der
  explizite Robot-Count muss genau mit den tatsächlichen eingebetteten
  Zeilen übereinstimmen und ist maximal 64. `requires_dynamic_robot_proof`
  meldet nichtleere tatsächliche Robot-Zeilen ausdrücklich. Solche
  Zeilen sind weder statische Leerfläche noch eine Freigabe; erst ein
  getrenntes tatsächliches aktuelles Dynamic-Proof kann damit umgehen.
  Die echte getypte Industry-Validierung muss weiterhin Prüfsumme, frozen
  Terms, Zeilenpreise, IDs, Referenzen, Quellen und echte Originalgeometrie
  bestätigen. Der rohe Wire-Codec beweist keine Native-, Wallet- oder
  Physikautorität und ersetzt keinen bestehenden Owner.

## Folgephasen

B2: V17-Challenge im tatsächlichen `PreviewCoop`-Host/Gast über vorhandene
zuverlässige Queue, eigener aktueller Binding-/Offer-/Proof-Fontier, Stage
und Paid-Frontier nur aus dem kanonischen vorhandenen Host-Ledger. Auf dem
Gast nur unabhängig validierte unveränderliche Profil-/Stage-/Topologie-
Reads; keine Industrie-/Garage-/Wallet-Autorität. Exakte `same_topology`,
nicht nur Hash-/Stamp-Gleichheit. Tatsächlicher alter V15 bleibt strikt.

B3: Originale Station-Flügel und bezahlte statische Industrieobjekte
beidseitig in derselben echten HD-Szene und demselben korrekten Startplan
prüfen, neutrale veröffentlichte Originalroots, aktuelle Frost-/Terrain-
Support-Geometrie und echte lokale/ferne Hindernisunion. Keine V16-Fuß-
oder V15-Teilfreigabe als V17. Guest-ACK/Host-Grant nur nach tatsächlichem
Originalnachweis; separater gegenwärtiger dynamischer Proof für vorhandene
Robot-, Fleet- und Jetpack-Körper. Keine aktive V17-Registrierung bis zur
realen vollständigen zusammengesetzten Native-Integration.

## Prüfstatus

Statische Quelle und Diff-Check. Neue synthetische Wire-Regression
(geschrieben, **nicht ausgeführt**) für exakte Binding, bezahlte Stage und
abweichenden Robot-Count sowie fremde Richtungen/Legacy. Keine echte
Industry-Domain-/Native-/CPU-/GPU-Prüfung, kein lokaler Build. Gemeinsame
Prüfungen auf dem Kollegen-PC bleiben E250.
