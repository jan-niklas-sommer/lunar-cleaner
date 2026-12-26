# E46 – Auftauroboter und Fahrzeughelfer

Kleiner Roboterdarsteller mit einer gelagerten fiktiven Frontdüse, großer mit drei getrennten Aufnahmen auf einem abgestützten Querträger. Heck/Unterseite mit Fahrgestell und Hubdetails, abnehmbare gewölbte Wartungsklappe. Namensknoten NozzlePivot sind für kleine Winkel vorgesehen; Statusleuchte wird aus echtem Arbeits-/Wartezustand belegt. Arbeitsbreite wird nach der vorhandenen Balancinggröße skaliert, vorhandene HeatBar bleibt eine unabhängige Anzeige. Helfer ist eine sitzende Winterfigur mit Beckenknoten im Ursprung, Beine vorwärts -Z. Der tatsächliche Seat_Helper-Anker wird aus der importierten Fahrzeuginstanz verwendet; pro zugewiesener Maschine maximal ein Helfer, Übergabe abhängig von Helpers.assigned und Driver::Helper.

Overview/Detail-PNG je GLB zeigen unabhängige CPU-Projektion. Für Sichtabnahme echte Bevy-Ansicht und alle drei Arbeitsmaschinenkabinen mit Knie-/Kopf-/Handfreiräumen und Bewegungsanschlägen gegenprüfen; insbesondere E62 bleibt menschlich offen.

Originale prozedurale Geometrie: Dot/Astra, 26.12.2026, tools/model_art.py. Keine Drittassets oder zusätzlichen Credits. Rechte/Weitergabe: ../registry/README.md.

## Tatsächlicher GPU-Befund (26.12.2026)

[Bevy-GPU-Kontaktbogen](bevy_contact.jpg): beide korrigierten Roboter und der gewichtete Helfer tatsächlich in Bevy 0.20/Vulkan importiert (klein 39, groß 61, Helfer 71 Mesh-Bounds). Sichtbare Kabel-/Baugruppen, Front und Rückseite geprüft. Statische Bilder belegen noch nicht die gesamten Düsenwege, den Anschluss von Leitungen unter Bewegung oder den Sitzkontakt in allen Kabinen.
