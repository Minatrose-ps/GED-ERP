# Démo de SilverDoc dans le navigateur

Le vrai programme (dossiers `src/` et `static/`) compilé en WebAssembly et exécuté dans une page web, avec des
données fictives. Aucun serveur, aucune donnée envoyée : ce que l'on saisit reste dans le navigateur (IndexedDB).

    pip install ziglang && rustup target add wasm32-wasip1
    ./construire.sh            # résultat : target/page/ (à servir par un serveur web ou à mettre dans un artifact)

- `src/pont.rs` : passe les demandes de la page au routeur de SilverDoc. `tokio/` et `reqwest/` : remplaçants sans réseau ni fils.
- `web/wasi.js` : disque en mémoire ; `web/moteur.js` : fil séparé et enregistrement ; `web/demo.js` : demandes, images, téléchargements, aperçu avant impression.
- `web/donnees.js` : données d'exemple. `tpl/` : images neutres du modèle d'export.
- `construire.sh` copie le code et l'adapte sans modifier `src/` ni `static/` ; il s'arrête si un passage à adapter a changé.

Ne marche pas ici : ouverture dans Word, OneDrive et Teams réels, PDF fabriqué par Edge, mises à jour.
