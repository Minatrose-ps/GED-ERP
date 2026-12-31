# SilverDoc — documentation de l'ERP SilverCS

Outil de documentation exhaustive de l'ERP **SilverCS**, écrit en **Rust**. Un seul exécutable : serveur web + base SQLite + interface intégrée. Rien d'autre à installer.

## Démarrer

Téléchargez la dernière version dans l'onglet **Releases** du dépôt (Release « latest ») :

- **Windows** : `SilverDoc-setup.exe`. L'installeur ne demande pas de droits administrateur, ajoute SilverDoc au menu Démarrer (et au bureau si vous le souhaitez) et se désinstalle depuis *Paramètres › Applications*. Premier lancement : SmartScreen peut afficher « Informations complémentaires › Exécuter quand même ».

SilverDoc s'ouvre dans **sa propre fenêtre**, sans console. Il s’arrête tout seul une vingtaine de secondes après la fermeture de sa dernière fenêtre (ou avec le bouton **⏻** de la barre du haut). Le journal est dans `silverdoc.log`, dans le dossier de données.

Le fichier `SilverDoc-windows.zip` sert à la mise à jour intégrée.

En ligne de commande :

```
silverdoc --open
```

Puis ouvrir http://127.0.0.1:8080. Options :

| Option | Défaut | Rôle |
|---|---|---|
| `--port 8080` | 8080 | Port HTTP |
| `--host 127.0.0.1` | 127.0.0.1 | `0.0.0.0` pour donner l'accès aux collègues sur le réseau |
| `--db FICHIER` | dossier de données (voir ci-dessous) | Fichier de données (pages, images, schémas) |
| `--onglet` | | Ouvre SilverDoc dans un onglet du navigateur plutôt que dans sa propre fenêtre |
| `--retirer-comptes` | | Supprime tous les comptes (mot de passe administrateur perdu) |
| `--sans-fenetre` | | N'ouvre rien (serveur seul, par exemple sur un poste partagé) |

Au lancement, SilverDoc s'ouvre dans **sa propre fenêtre** (mode application d'Edge ou de Chrome, sans onglets ni barre d'adresse), sinon dans le navigateur par défaut. Relancer SilverDoc alors qu'il tourne déjà rouvre simplement la fenêtre.

### Où sont les données, et comment mettre à jour

Les données ne sont **pas** à côté du programme, mais dans un dossier stable :

- Windows : `%APPDATA%\SilverDoc\silverdoc.db`
- (ou le dossier donné par la variable `SILVERDOC_DATA`)

Mettre à jour : **⚙ Réglages › Mises à jour › Installer et redémarrer**. SilverDoc télécharge la dernière version de la Release « latest », sauvegarde la base (`backups/…_avant-mise-a-jour.db`), remplace le programme et redémarre. Le dépôt étant privé, il faut une fois coller un jeton GitHub *fine-grained* limité au dépôt avec la seule permission **Contents : Read-only**. Un point rouge sur ⚙ signale une nouvelle version (vérification au plus toutes les 6 h).

À la main, c'est toujours possible : fermer SilverDoc, remplacer le programme par la nouvelle version, relancer.

Garde-fous :
- **Sauvegarde au démarrage**, dès que quelque chose a changé, dans `backups/` (les 20 dernières sont gardées).
- La base porte un **numéro de version de schéma**. Si une nouvelle version de SilverDoc doit la faire évoluer, une **copie complète est faite avant** (`backups/…_avant-migration-vX-vers-vY.db`), puis la migration s'applique dans une transaction. Si la sauvegarde échoue, SilverDoc s'arrête sans rien toucher.
- Une version **plus ancienne** de SilverDoc refuse d'ouvrir une base créée par une version plus récente (pas de corruption possible en revenant en arrière par erreur).
- Une ancienne base `silverdoc.db` posée à côté du programme (versions ≤ 0.1) est recopiée automatiquement au premier lancement.

Pour les développeurs : toute évolution du schéma s'ajoute **à la fin** de `MIGRATIONS` dans `src/db.rs` ; on ne modifie jamais une migration déjà publiée.

Variable d'environnement `SILVERDOC_BROWSER` : chemin d'Edge ou de Chrome pour l'export PDF (détecté automatiquement sinon).

## Fonctionnalités

- **Pages** façon BookStack / Confluence, rangées en espaces et arborescence (glisser-déposer), recherche globale (Ctrl+K) **sans tenir compte des accents ni des majuscules** (comme le lien « / » et le filtre du menu) ; une page ouverte depuis la recherche **encadre le mot cherché** en couleur, avec une barre ▲▼ pour passer d'une occurrence à l'autre, historique des versions avec restauration.
- **Dossiers de rangement** dans le menu (bouton 📁＋) : simples libellés, pas des pages. Couleur et icône se choisissent dès la création ; chaque dossier a un bouton **📁+** (au survol) pour créer un sous-dossier en un clic ; pendant un glisser-déposer, le menu défile tout seul près de ses bords haut et bas. Clic = ouvrir/fermer, double-clic = renommer, menu ⋯ ou clic droit (page ou sous-dossier dedans, renommer, **couleur et icône** parmi 12 teintes + couleur libre et les 75 icônes ERP, supprimer). On y range les pages par glisser-déposer ; supprimer un dossier ne supprime jamais ses pages (elles remontent d'un niveau). Un dossier s'exporte avec tout son contenu (Word, PDF, Excel) et devient un intercalaire de chapitre dans l'export d'un espace. Import : `"type": "dossier"`, ou un `parent` inconnu crée le dossier.
- **Éditeur par blocs** : titres, texte (gras, italique, listes, code), encadrés (info, attention, danger, astuce), tableaux, code/SQL, images, **captures annotées**, **champs**. « Coller du Markdown » convertit un texte Markdown en blocs.
- **Types de pages** : menu, programme, variable d'environnement (VE), table de paramétrage, écran, procédure, page libre ; chaque page peut avoir un **code** (ex. `VTE010`).
- **Templates** : une page type par sorte d'objet (6 fournis, modifiables, et autant que vous voulez en plus).
- **Captures d'écran annotées** : collez une capture (Ctrl+V), tracez les zones à la souris ; chaque zone est numérotée et liée à un bloc « Champ ». En lecture, la capture reste à droite et la zone du champ en cours de lecture est surlignée ; survol d'un champ = zone surlignée, survol d'une zone = infobulle (nom, colonne, type, obligatoire, description), clic sur une zone = la doc défile jusqu'au champ.
- **Références cliquables** : `[[ve:CODE]]`, `[[param:CODE]]`, `[[menu:CODE]]`, `[[prog:CODE]]`, `[[table:TABLE]]`, `[[table:TABLE.COLONNE]]`… Un panneau **Dépendances** en haut de chaque page liste VE, tables de paramétrage et tables utilisées ; une référence non encore documentée propose de créer la page. Chaque page affiche aussi les pages qui la citent.
- **Liaison programme ↔ table** : dépendances « table + usage » (lecture, écriture…) et colonnes des champs ; la fiche d'une table indique les programmes et menus qui l'utilisent.
- **Bases de données** : import JSON, schéma visuel (cartes colorées par module, PK/FK, liens courbes, relations logiques en pointillés), déplacement et zoom, descriptions éditables, **chemin de jointure entre deux tables** (Maj+clic ou bouton « Chemin ») avec le SQL et la marche à suivre dans Crystal Reports. Les grandes bases (plus de 120 tables) s'ouvrent sur une **vue d'ensemble par domaine d'utilisation** (modules, dans l'ordre du fichier d'import) : chaque domaine n'affiche que ses tables, le badge ＋N d'une carte ajoute ses tables liées d'autres domaines (en pointillé, mémorisées par domaine), et la recherche trouve tables et champs dans toute la base. **Schémas personnalisés** (« Mes schémas ») : on choisit ses tables, les liaisons s'affichent aussitôt, et si deux tables n'ont pas de lien direct les tables de liaison du chemin le plus court sont ajoutées automatiquement.
- **Modes opératoires illustrés** : plusieurs captures dans le fil du texte ; en lecture, le panneau de droite affiche la capture du paragraphe en cours et surligne les zones qu'il cite (`[[zone:N]]`, ou `/zone N` dans l'éditeur). Survol d'une pastille = zone surlignée, clic sur une zone = retour au paragraphe. Import : `pages[].screenshots` + lignes `[[capture:ID]]` ; Copilot cite les images par leur **nom de fichier** (`"image": "02-saisie.png"`) et on joint les fichiers PNG/JPG à l'import (étape 1b, contrôle trouvées / manquantes) ; une image manquante donne une capture vide à coller ensuite (voir la notice, § 6).
- **Lien rapide « / »** : dans un texte, taper `/` (ou `[[`) ouvre un menu à l'endroit du curseur pour lier une page, un programme, un menu, un écran, une VE, une table de paramétrage, une procédure, une table ou un champ BDD, un **schéma BDD** (base, domaine d'utilisation ou « mon schéma » : `[[db:BASE/Domaine]]`) ou un lien web. La saisie filtre en direct ; `/ve CODE`, `/table SDTCLI.CLICOD`, `/bdd ventes`… ciblent un type ; un code pas encore documenté peut être lié quand même ; les liens récents sont proposés en premier.
- **Schémas dans les pages** (façon Draw.io) : formes, flèches et **75 icônes orientées ERP** (programme, écran, fenêtre, menu, batch, tâche planifiée, VE, paramètre, table, étiquette, code-barres, imprimante, état, EDI, web service, article, stock, livraison, facture, utilisateur, droits…), avec recherche et trois présentations (carte, tuile, icône seule). **Thèmes** : 10 thèmes fournis, style par défaut du schéma (fond, contour, texte, icône, épaisseur, ombre, liens), **style par type** (ex. toutes les fenêtres en vert), **pinceau** pour reproduire un style (Ctrl+Maj+C / Ctrl+Maj+V), « Mes thèmes » enregistrés et thème par défaut des nouveaux schémas.
- **Import Copilot** : pages générées automatiquement depuis un fichier JSON ; un ré-import met à jour les pages sans perdre captures ni zones.
- **Projets selon le processus** : un espace est soit la *documentation Silver*, soit un *projet* d'un site (ex. « Migration ERP CYCLING »). « Nouvel espace › Projet » crée l'arborescence du processus Hutchinson : Lancement, Suivi (Planification, Comité de pilotage › KickOff / Copil / Go-NoGo), Exécution (Analyse › Existant / Cible, Intégration › Maquettage / Interfaces & Dev, Préparation démarrage › Infrastructure / Documentation & formation), Surveillance (Management des risques / des modifications), aux couleurs du processus. Chaque dossier peut être rattaché à un processus (fenêtre « Couleur et icône »). Le site, la nature et la destination se règlent par espace (bouton ⋯ des espaces).
- **Fiche document** (bandeau sous le titre de chaque page) : type de document (cahier des charges, compte-rendu, mode opératoire…), destination, valideur, classification C1 à C4, nature / sous-nature, version. Processus et sous-processus sont déduits du dossier où la page est rangée. **Nouvelle version** (V1.1, V2.0 ou autre) : ajoute une ligne à l'historique des modifications (date, auteur, description, pages modifiées). Import Copilot : `pages[].fiche` (notice § 7).
- **Exports** au template unique « Cahier des charges » (charte Hutchinson) : couverture (image en biais, type, titre sans version, Last author / Validated by / dates SilverDoc / version, classification, logo), historique des modifications, table des matières avec numéros de page, puis le contenu aux titres numérotés ; sur les pages suivantes le **cartouche processus** (logo IT PSS, site, destination, 4 cases du processus dont l'active en couleur, sous-processus, titre, nature, type, rédacteur, version, dates) et le pied (nom du document, classification, page n / N, logo « We make it possible », mention de propriété, liseré). PDF via Edge/Chrome (les longs tableaux sont coupés avec l'en-tête répété), Word au plus proche (sommaire Word mis à jour à l'ouverture). Excel : contenu, champs, dépendances ; schéma : tables, colonnes, relations avec la jointure SQL. Par page, par dossier ou pour un espace entier.
- **Éditeur du template** (Réglages › Template Word et PDF › « Ouvrir l'éditeur du template ») : aperçu A4 de la couverture et d'une page de contenu, chaque élément se **déplace à la souris** (ou aux flèches) et se règle au millimètre (position, largeur, taille du texte), marges du texte, hauteur du cartouche, couleurs (titres, processus…), images et logos (couverture, Hutchinson, IT PSS, We make it possible, liseré : par défaut ceux de la charte), et tous les textes. « Aperçu PDF » montre un document d'exemple de plusieurs pages.

- **Filets de sécurité** : la suppression passe par une **corbeille** (30 jours, restauration à sa place) ; la saisie en cours est gardée en **brouillon** ; si quelqu'un d'autre a enregistré la page entre-temps, SilverDoc prévient avant d'écraser ; un réimport garde les blocs ajoutés à la main ; un export demande avant de remplacer un document existant ; un fichier renommé ou déplacé dans Teams reste rattaché à sa fiche.
- **Nettoyage de la base** (⚙ Réglages) : efface les très anciennes versions et les images inutilisées, après aperçu et sauvegarde complète.
- **Liaison Microsoft 365** (facultative) : un espace projet synchronisé avec son dossier Teams sans OneDrive, voir [docs/microsoft-365.md](docs/microsoft-365.md).

## Notices pour Copilot

- [docs/notice-copilot-schema.md](docs/notice-copilot-schema.md) : générer le fichier de schéma (requête SQL Server prête à l'emploi + consignes d'enrichissement).
- [docs/notice-copilot-pages.md](docs/notice-copilot-pages.md) : générer des pages de documentation.
- Exemples : [docs/exemple-schema.json](docs/exemple-schema.json), [docs/exemple-pages.json](docs/exemple-pages.json).

Jeu de démonstration complet : `docs/exemple-erp-33-tables.json` (schéma, menu Bases de données) puis `docs/exemple-doc-complete.json` (48 pages avec captures et zones, menu Import Copilot). Il est généré par `tools/gen_exemple_doc.py`.

Elles sont aussi téléchargeables depuis l'application (menus « Bases de données » et « Import Copilot »).

## Utilisateurs et historique

- Au premier lancement, chaque poste indique le nom de son utilisateur (modifiable en cliquant sur le nom en haut à droite). Il est enregistré avec chaque création, modification et version de l'historique ; c'est le « Last author » et le « Rédacteur » des exports.
- **Comptes et mots de passe** (facultatifs, ⚙ Réglages › Comptes) : trois rôles, lecteur, éditeur et administrateur. Sans compte, SilverDoc ne répond qu'au poste où il est installé. Pour donner l'accès aux collègues : créer d'abord son compte administrateur, puis lancer avec `--host 0.0.0.0`. Les échanges ne sont pas chiffrés : à garder sur le réseau interne, ou derrière un relais HTTPS.
- Mot de passe administrateur perdu : `silverdoc --retirer-comptes` sur le poste (la documentation n'est pas touchée).
- Le bouton ⚙ Réglages ouvre l'éditeur du template d'export, le logo de la barre du haut, le menu et les mises à jour.

## Sauvegarde sur OneDrive

⚙ Réglages › **Sauvegarde OneDrive** : choisissez un dossier (un bouton propose votre OneDrive). SilverDoc y dépose une copie complète et vérifiée de la base et de la configuration, au démarrage, après vos modifications (toutes les 15 minutes au plus, réglable) et à la fermeture :

```
<dossier choisi>/SilverDoc/<nom du PC>/
  SilverDoc-base.db     dernière sauvegarde (pages, images, schémas, réglages)
  configuration.json    réglages et préférences d'affichage, lisibles
  informations.json     date, poste, empreinte
  historique/           une copie par jour d'utilisation (30 par défaut)
```

La base de travail reste dans `%APPDATA%\SilverDoc` : une base SQLite ouverte dans un dossier synchronisé peut être abîmée ou dédoublée. Rien n'est réécrit si rien n'a changé. Les comptes et les jetons de connexion (GitHub, Microsoft 365) ne sont jamais copiés ; une restauration garde ceux du poste. **Restaurer** (même fenêtre, y compris depuis un autre PC) copie d'abord la base actuelle dans `backups/`. Le dossier choisi est propre au poste (`sauvegarde.json`, à côté de la base).

## Développement

```
cargo test          # tests
cargo run -- --open # lancer en local
cargo build --release
```

Structure : `src/` (serveur : `api.rs` pages et références, `schema.rs` bases de données, `import_pages.rs` import Copilot, `export.rs` Word/Excel/PDF, `annotate.rs` dessin des zones, `fichiers.rs` dossiers des projets, `corbeille.rs`, `nettoyage.rs`, `comptes.rs`, `graph.rs` liaison Microsoft 365), `static/` (interface, un module par écran ; `app.js` démarre l'ensemble ; tout nouveau fichier doit avoir sa route dans `main.rs` ; `viewer.js` lecture et panneau de capture, `editor.js` éditeur, `schema.js` schéma de base). La CI GitHub produit la version Windows (installeur) à chaque push sur `main`, et les publie dans la Release « latest » (et dans une Release dédiée pour chaque tag `v*`).
