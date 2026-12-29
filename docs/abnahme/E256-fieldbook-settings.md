# E256 – tatsächliche Grafik-/Master-Lautstärke im Feldbuch

Optionales ForestBookSettings zeigt ausschließlich zurückgelesenen,
tatsächlich vom nativen Grafik-/Audio-Owner angewendeten Wert. Abwesende
Ressource = optionale Regler nicht anzeigen; alte Studio-Vorschau behält ihren
Demo-Himmel, echter Forest-Pfad nicht.

- SetGraphics(ForestGraphicsLevel::{Low,Balanced,High}) wählt eine der
  vorhandenen einheitlichen nativen Profilstufen. Der Owner ändert dieselbe
  reale Kamera/Key/Cascades, Water- und andere bereits eingebundene
  Präsentationsprofile; keine zweite Kamera, kein falsches SSAO/SSR-Versprechen.
  Rückmeldung nur nach Anwendung. Niedrig darf nicht bessere Blizzard-
  Sicht als höheres Profil verschaffen.
- SetMasterVolume(u8) inkrementiert tatsächlich vorhandenen GlobalVolume-
  Regler (0/25/50/75/100), keine Musik & keine zweite Audio-Gain-Instanz.
  Nur reale Readback-Änderung aktualisiert UI, auch bei echter stumm.
- Renderer-/Sound-/Settings-Persistenz, lokalisierte Beschriftungen,
  Hardware-/Profil-/native QA bleiben offen. Keine Tests/Builds ausgeführt.

Statische QA: tatsächlicher Settings-/Access-Resource-Verlust entfernt alte Controls beim Redraw. Nach angewendetem Profil-/Lautstärkewechsel bleibt derselbe Control-Fokus erhalten (kein versehentliches Aktivieren von Ruhige Bewegung).
