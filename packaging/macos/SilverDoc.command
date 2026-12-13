#!/bin/bash
# Double-cliquez sur ce fichier pour lancer SilverDoc.
# Les données sont enregistrées dans silverdoc.db, à côté de ce fichier.
cd "$(dirname "$0")"
xattr -dr com.apple.quarantine . 2>/dev/null
echo "SilverDoc démarre… (fermez cette fenêtre pour l'arrêter)"
./silverdoc --open
