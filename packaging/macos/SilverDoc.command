#!/bin/bash
# Double-cliquez sur ce fichier pour lancer SilverDoc.
# Les données sont dans ~/Library/Application Support/SilverDoc (pas dans ce dossier) :
# remplacer ce dossier par une nouvelle version ne les efface pas.
cd "$(dirname "$0")"
xattr -dr com.apple.quarantine . 2>/dev/null
echo "SilverDoc démarre… (fermez cette fenêtre pour l'arrêter)"
./silverdoc --open
