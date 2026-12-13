# SilverDoc — documentation de l'ERP SilverCS

Outil de documentation exhaustive de l'ERP **SilverCS**, écrit en **Rust**. Un seul exécutable : serveur web + base SQLite + interface intégrée. Rien d'autre à installer.

## Démarrer

Téléchargez la dernière version dans l'onglet **Releases** du dépôt :

- **Windows** : `SilverDoc-windows.zip`, puis lancez `silverdoc.exe --open` (ou double-clic).
- **macOS** (Apple Silicon et Intel) : `SilverDoc-macos.zip`, dézippez, puis **clic droit > Ouvrir** sur `SilverDoc.command` la première fois (voir `LISEZMOI.txt`).

En ligne de commande :

```
silverdoc --open
```

Puis ouvrir http://127.0.0.1:8080. Options :

| Option | Défaut | Rôle |
|---|---|---|
| `--port 8080` | 8080 | Port HTTP |
| `--host 127.0.0.1` | 127.0.0.1 | `0.0.0.0` pour donner l'accès aux collègues sur le réseau |
| `--db silverdoc.db` | `silverdoc.db` | Fichier de données (pages, images, schémas). **C'est ce fichier qu'il faut sauvegarder.** |
| `--open` | | Ouvre le navigateur au démarrage |

Variable d'environnement `SILVERDOC_BROWSER` : chemin d'Edge ou de Chrome pour l'export PDF (détecté automatiquement sinon).

## Fonctionnalités

- **Pages** façon BookStack / Confluence, rangées en espaces et arborescence (glisser-déposer), recherche globale (Ctrl+K), historique des versions avec restauration.
- **Éditeur par blocs** : titres, texte (gras, italique, listes, code), encadrés (info, attention, danger, astuce), tableaux, code/SQL, images, **captures annotées**, **champs**. « Coller du Markdown » convertit un texte Markdown en blocs.
- **Types de pages** : menu, programme, variable d'environnement (VE), table de paramétrage, écran, procédure, page libre ; chaque page peut avoir un **code** (ex. `VTE010`).
- **Templates** : une page type par sorte d'objet (6 fournis, modifiables, et autant que vous voulez en plus).
- **Captures d'écran annotées** : collez une capture (Ctrl+V), tracez les zones à la souris ; chaque zone est numérotée et liée à un bloc « Champ ». En lecture, la capture reste à droite et la zone du champ en cours de lecture est surlignée ; survol d'un champ = zone surlignée, survol d'une zone = infobulle (nom, colonne, type, obligatoire, description), clic sur une zone = la doc défile jusqu'au champ.
- **Références cliquables** : `[[ve:CODE]]`, `[[param:CODE]]`, `[[menu:CODE]]`, `[[prog:CODE]]`, `[[table:TABLE]]`, `[[table:TABLE.COLONNE]]`… Un panneau **Dépendances** en haut de chaque page liste VE, tables de paramétrage et tables utilisées ; une référence non encore documentée propose de créer la page. Chaque page affiche aussi les pages qui la citent.
- **Liaison programme ↔ table** : dépendances « table + usage » (lecture, écriture…) et colonnes des champs ; la fiche d'une table indique les programmes et menus qui l'utilisent.
- **Bases de données** : import JSON, schéma visuel (cartes colorées par module, PK/FK, liens courbes, relations logiques en pointillés), déplacement et zoom, descriptions éditables, **chemin de jointure entre deux tables** (Maj+clic ou bouton « Chemin ») avec le SQL et la marche à suivre dans Crystal Reports.
- **Import Copilot** : pages générées automatiquement depuis un fichier JSON ; un ré-import met à jour les pages sans perdre captures ni zones.
- **Exports** : Word (.docx), PDF (même rendu que l'écran, via Edge/Chrome), Excel (contenu, champs, dépendances ; schéma : tables, colonnes, relations avec la jointure SQL). Par page ou pour un espace entier.

## Notices pour Copilot

- [docs/notice-copilot-schema.md](docs/notice-copilot-schema.md) : générer le fichier de schéma (requête SQL Server prête à l'emploi + consignes d'enrichissement).
- [docs/notice-copilot-pages.md](docs/notice-copilot-pages.md) : générer des pages de documentation.
- Exemples : [docs/exemple-schema.json](docs/exemple-schema.json), [docs/exemple-pages.json](docs/exemple-pages.json).

Elles sont aussi téléchargeables depuis l'application (menus « Bases de données » et « Import Copilot »).

## Développement

```
cargo test          # tests
cargo run -- --open # lancer en local
cargo build --release
```

Structure : `src/` (serveur : `api.rs` pages et références, `schema.rs` bases de données, `import_pages.rs` import Copilot, `export.rs` Word/Excel/PDF, `annotate.rs` dessin des zones), `static/` (interface : `viewer.js` lecture et panneau de capture, `editor.js` éditeur, `schema.js` schéma de base). La CI GitHub produit les binaires Windows et macOS (universel) à chaque push sur `main`, et les publie dans la Release « latest » (et dans une Release dédiée pour chaque tag `v*`).
