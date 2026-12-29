# E249 / E265 – exklusiver erster Spielstand

write_global_checkpoint_new nutzt exakt den bisherigen validierten
Checkpoint-Serializer und die bestehende atomare create-temp/sync/hard-link
Veröffentlichung. Ein schon existierender Slot wird auch dann abgelehnt,
wenn er als kompatibler Nachfolger gültig wäre. Ein fremder Slot, der nach
der Metadatenprüfung erscheint, kann durch hard_link nicht überschrieben
werden. Nur die bereits existierende normale explizite Successor-API darf
den bestätigten eigenen Slot ersetzen.

Der Controller/Bridge-Owner enthält die gleichlautende save_new_checkpoint
Weitergabe mit bestehender Autoritätsprüfung. Das Feldbuch verwendet diese
API für den ersten neuen Slot; keine separate Save-Datei/Schemaversion.
Regression in vorhandenem Checkpoint-Fixture ergänzt; nicht ausgeführt.
Keine echte Spielstanddatei angelegt und keine Tests/Builds gestartet.
