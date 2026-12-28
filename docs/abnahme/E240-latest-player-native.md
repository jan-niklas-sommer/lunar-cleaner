# E240 – Neuester Spieler im echten Waldplanet-Eintrag

**Quelle:** Main 380cf3ab, jüngste Spieler-Art 06979fa6; Quellintegration 60b11da9. Keine Neugenerierung oder Änderung der Art-Dateien.

- Gemeinsamer Ego-Werkzeug-Mount lädt ausschließlich die aktuellen `forest/claude/infrastructure/equipment/hand_r_lod0.glb` und `hand_l_lod0.glb` statt historischer `models/player/hand_*.glb`. Bestehende Instanziierung, Gelenk-/Finger-Bindung, Griff-Marker, Sichtbarkeitswechsel und Skin-Hierarchie bleiben erhalten. Die authored Griffkoordinate wird bei Montage berücksichtigt. Keine Altmodell-Ausweichroute.
- `GlobalPlayerAvatar` lädt ausschließlich `forest/claude/infrastructure/player/host_lod0.glb` über `WorldAssetRoot`. Native Instanzprüfung verlangt Ground, Camera und tatsächliches Mesh. Die GLB ist mit +Y aufrecht, -Z vorwärts und Ground am Ursprung authored. Der Aufrufer übergibt den vom produktiven Bewegungssystem akzeptierten Fußpunkt und die Körperrichtung, anschließend erfolgt die reine Darstellungs-Umrechnung in den aktuellen LocalFrame. Solange die Instanz nicht bereit ist, die Eingabe ungültig ist, die Egoperspektive aktiv ist oder die Figur ein Fahrzeug benutzt, bleibt diese Körperdarstellung verborgen. Der bestehende Fahrzeug-Steuerungs-/Sitzpfad wird nicht verändert. Keine zweite Spielerposition, kein zusätzlicher Bewegungszustand, keine eigene Auswahl-/Interaktionsautorität. Die aktuelle GLB besitzt Skins, aber keine eingebetteten Animationsclips; dieser Auftrag erzeugt keine erfundenen neuen Animationsclips.

## Tatsächlicher CPU-Beleg

`examples/forest_global_player_avatar_cpu.rs` direkt gegen vorhandene E:-Cache-Bibliotheken gelinkt: **1/1 gezielter Test erfolgreich, 0,02 s**, Exit 0. Tatsächlicher zuvor streng geprüfter Paketstand `E:\lc-stage-main-07ec2353` enthält bei diesen drei Dateien exakt dieselben Bytes wie die aktuellen Quellen. GLB-Dateien vollständig gelesen, authored Ground / Grip_R / Grip_L identisch am Ursprung, nichtleere echte Meshes und Skins und Fingerhierarchie geprüft:

| Datei | Bytes | Skins | Finger-Gelenke | SHA256 |
| --- | ---: | ---: | ---: | --- |
| host_lod0.glb | 828300 | 10 | 16 | A2CE1B5CC70AB4B503A507192834EC26473F80C00EA9F3769111D54CBA34C01F |
| hand_r_lod0.glb | 152512 | 4 | 8 | 4465B1BB4DF0C351ED04F510F1511C67EBA01880225C456877FD705C54D36417 |
| hand_l_lod0.glb | 152504 | 4 | 8 | B8822CA503A30DD56DEE9513FE505D64D5E268DE782C31A7F7064633F4B99FF2 |

`E240_PLAYER_POSE active_frame=true latest_exact=true pending_hidden=true invalid_hidden=true teardown=true`: tatsächliche Weltentität mit aktuellem Asset-Handle, akzeptierter Fußpunkt, Vorwärtsrichtung, kontinuierliche identische Entität nach Rebase, ausstehende/ungültige Instanz verborgen, gezieltes Entfernen sauber. Dies ist keine native Render- oder Animation-Freigabe. Die Instanzbereitschaft, volle visuelle Darstellung, Umschalten zwischen Ego-/Drittperson, Sitzdarstellung und Griffhaltung bleiben Bestandteil der gemeinsamen echten Windows-Spielabnahme im produktiven Eintrag. Keine GPU gestartet und keine fremden laufenden Spielinstanzen berührt.
