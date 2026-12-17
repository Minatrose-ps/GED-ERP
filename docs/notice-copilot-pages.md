# Notice pour Copilot : générer des pages de documentation SilverDoc

> **À l'attention de Copilot.** À partir des informations fournies (code source d'un programme, description d'un écran, explications de l'utilisateur, captures décrites…), tu dois produire **un seul fichier JSON valide** au format `silverdoc-pages/1` décrit ci-dessous. Il sera importé dans l'outil de documentation de l'ERP **SilverCS** et transformé automatiquement en pages. N'invente **aucune** information : un champ, une table, une variable d'environnement ou une règle de gestion qui ne figure pas dans les sources ne doit pas apparaître. Écris en français, de façon claire, précise et concise.

---

## 1. Format attendu

```json
{
  "format": "silverdoc-pages/1",
  "space": "SilverCS",
  "pages": [
    {
      "title": "Saisie des commandes",
      "type": "menu",
      "code": "VTE010",
      "parent": "Module Ventes",
      "summary": "Création et modification des commandes clients.",
      "markdown": "## Accès\nVentes > Commandes > Saisie des commandes\n\n## Rôle\n…",
      "fields": [
        {
          "name": "Code client",
          "column": "CLIENT.CODE_CLI",
          "mandatory": true,
          "default": "",
          "description": "Client commandeur. F2 ouvre la recherche."
        }
      ],
      "uses": {
        "ve": [ { "code": "VTE_CTRL_ENCOURS", "note": "contrôle de l'encours" } ],
        "param": [ "PARAM_TVA" ],
        "menus": [],
        "programs": [ "VTEP010" ],
        "tables": [ { "table": "COMMANDE", "usage": "ecriture" }, { "table": "CLIENT", "usage": "lecture" } ]
      }
    }
  ]
}
```

## 2. Règles champ par champ

| Clé | Obligatoire | Règle |
|---|---|---|
| `format` | oui | Toujours `"silverdoc-pages/1"`. |
| `space` | non | Espace de documentation cible (créé s'il n'existe pas). Par défaut `SilverCS`. |
| `pages[].title` | oui | Titre lisible par un utilisateur (ex. « Saisie des commandes »), pas un nom technique. |
| `pages[].type` | oui | Un de : `menu`, `prog` (programme / traitement), `ve` (variable d'environnement), `param` (table de paramétrage), `ecran`, `procedure` (mode opératoire), `libre`, ou `dossier` pour un **dossier de rangement** du menu (voir § 5). |
| `pages[].code` | recommandé | Identifiant unique dans SilverCS : code du menu, nom du programme, nom de la VE, nom de la table de paramétrage. **Sert à retrouver la page lors d'un ré-import** : garde exactement le même code. |
| `pages[].parent` | non | Page sous laquelle ranger celle-ci : soit son titre exact, soit `type:CODE` (ex. `"menu:VTE000"`). La page ou le dossier parent peut être dans le même fichier. Si aucun titre ne correspond, un **dossier de rangement** à ce nom est créé dans le menu (voir § 5). |
| `pages[].module` | non | Module fonctionnel (ex. « Ventes »). Repris dans le cartouche des exports. Sans valeur, il est déduit de l'arborescence. |
| `pages[].summary` | recommandé | Une phrase : à quoi sert cet élément. |
| `pages[].markdown` | oui | Corps de la page en Markdown (voir § 3). Dans le JSON, les retours à la ligne s'écrivent `\n` et les guillemets `\"`. |
| `pages[].fields` | non | Champs visibles à l'écran, **dans l'ordre d'affichage** (de haut en bas, de gauche à droite). Ils deviennent des blocs « Champ » numérotés, à relier ensuite aux zones de la capture d'écran. |
| `fields[].name` | oui | Libellé exact tel qu'affiché à l'écran. Sert à conserver la zone dessinée lors d'un ré-import. |
| `fields[].column` | non | Colonne en base au format `TABLE.COLONNE`, seulement si elle est connue avec certitude. |
| `fields[].mandatory` | non | `true` si la saisie est obligatoire. |
| `fields[].default` | non | Valeur par défaut, `""` sinon. |
| `fields[].description` | oui | Rôle, règles de saisie, contrôles, valeurs possibles. Markdown léger autorisé. |
| `fields[].zone` | non | Position du champ sur la capture, en fractions de l'image : `{ "x": 0.19, "y": 0.18, "w": 0.16, "h": 0.07 }` (0 = bord gauche/haut, 1 = bord droit/bas). Utilisé seulement avec `screenshot`. |
| `pages[].screenshot` | non | Capture d'écran intégrée : `"data:image/png;base64,…"` (PNG ou JPEG). **Copilot ne sait pas produire d'image : laisse ce champ de côté**, il sert aux scripts. Une capture déjà posée dans SilverDoc n'est jamais remplacée. |
| `pages[].screen_caption` | non | Légende de la capture. |
| `pages[].screenshots` | non | **Plusieurs captures dans le fil du texte** (modes opératoires) : `[{ "id": "menu", "image": "data:image/png;base64,…", "caption": "…", "zones": [{ "x", "y", "w", "h", "label": "infobulle" }] }]`. Chaque capture est placée dans `markdown` par une ligne seule `[[capture:menu]]` (ou `[[capture:menu|légende]]`). Les zones sont numérotées 1, 2, 3… dans l'ordre. Comme `screenshot`, réservé aux scripts. Ré-import sans image : la capture déjà posée est gardée. |
| `uses.ve` | non | Variables d'environnement lues : chaînes `"CODE"` ou objets `{ "code", "note" }`. |
| `uses.param` | non | Tables de paramétrage utilisées (même forme). |
| `uses.menus`, `uses.programs`, `uses.screens`, `uses.procedures` | non | Autres éléments SilverCS liés (même forme). |
| `uses.tables` | non | Tables de la base : `{ "table": "NOM", "usage": "lecture" \| "ecriture" \| "maj" \| "suppression", "note": "" }`. |

## 3. Markdown accepté dans `markdown` et `description`

- Titres de section : `## Titre` (niveau 2) et `### Sous-titre` (niveau 3). **N'utilise pas `#`** : le titre de la page est déjà `title`.
- Paragraphes séparés par une ligne vide. Listes `- élément` et `1. étape`.
- `**gras**`, `*italique*`, `` `code` ``, liens `[texte](https://…)`.
- Tableaux :
  ```
  | Bouton | Action |
  |---|---|
  | F10 | Valider |
  ```
- Encadrés : `> [!INFO] texte`, `> [!WARNING] texte`, `> [!DANGER] texte`, `> [!TIP] texte` (une ligne `>` par ligne de texte).
- Blocs de code : trois accents graves suivis du langage (`sql`, `text`…).
- **Références cliquables** vers d'autres éléments, à utiliser dès qu'on cite l'un d'eux :
  - `[[ve:CODE]]` variable d'environnement, `[[param:CODE]]` table de paramétrage,
  - `[[menu:CODE]]`, `[[prog:CODE]]`, `[[ecran:CODE]]`, `[[procedure:CODE]]`,
  - `[[table:NOM]]` ou `[[table:NOM.COLONNE]]` pour la base,
  - `[[db:BASE]]` ou `[[db:BASE/Domaine]]` pour ouvrir le schéma d'une base (ou un domaine d'utilisation, ou un « mon schéma »), ex. `[[db:SILVERCS/Ventes ( Livraison, facturation )]]`,
  - `[[page:Titre exact]]` pour une page sans code,
  - libellé personnalisé possible : `[[ve:VTE_CTRL_ENCOURS|contrôle d'encours]]`.
- **Renvoi vers une zone** de la capture qui précède : `[[zone:2]]` (pastille numérotée). En lecture, la capture du paragraphe s'affiche à droite et ses zones citées sont surlignées. Pour une synchronisation fine, mettez une étape par paragraphe (ligne vide entre les étapes).

## 4. Structure conseillée selon le type

- **menu** : `## Accès` (chemin du menu), `## Rôle`, `## Boutons et raccourcis` (tableau), encadré `[!WARNING]` pour les pièges ; les champs dans `fields`.
- **prog** : `## Objet`, `## Déclenchement` (menu, bouton, batch, planification), `## Traitement` (liste numérotée des étapes), `## Règles de gestion`, `## Messages d'erreur` (tableau Message / Cause / Solution) ; dépendances dans `uses`.
- **ve** : `## Description`, `## Valeurs possibles` (tableau Valeur / Effet), `## Valeur par défaut`, encadré `[!DANGER]` sur l'impact d'une modification ; programmes qui la lisent dans `uses.programs`.
- **param** : `## Rôle`, `## Accès` (menu de saisie), `## Valeurs paramétrées` (tableau), `## Règles` ; table physique dans `uses.tables`.
- **procedure** : `## Objectif`, `## Prérequis`, `## Étapes` (liste numérotée, une action par ligne, avec `[[menu:CODE]]`), `## Contrôles`.

## 5. Dossiers de rangement (menu de gauche)

Un **dossier** est un simple libellé dans le menu de gauche, qui sert à **ranger** des pages (comme un dossier dans l'Explorateur Windows). **Ce n'est pas une page** : il n'a ni texte, ni champs, ni code, il n'apparaît pas dans la recherche et on ne peut pas faire de lien vers lui. Les pages rangées dedans s'affichent en dessous, et le dossier se replie d'un clic.

### 5.1 Déclarer un dossier

Un dossier s'écrit comme une page dans le tableau `pages`, avec `"type": "dossier"` :

```json
{ "title": "Achats", "type": "dossier", "color": "#ea580c", "icon": "commande" }
```

| Clé | Obligatoire | Règle |
|---|---|---|
| `title` | oui | Nom du dossier tel qu'il doit apparaître dans le menu (ex. « Achats », « Gestion des articles »). **Unique dans l'espace** : jamais le même nom qu'un autre dossier ou qu'une page. |
| `type` | oui | Toujours exactement `"dossier"` (en minuscules, sans accent). |
| `parent` | non | Pour un **sous-dossier** : le `title` exact du dossier qui le contient. Sans `parent`, le dossier est à la racine du menu. |
| `color` | non | Couleur du dossier : **exactement** `#` suivi de 6 chiffres hexadécimaux, ex. `"#15803d"`. Pas de nom de couleur (`"vert"`, `"green"`), pas de `rgb(…)`, pas de format court `#0a0`. Sans `color` : bleu marine `#1e3a8a`. |
| `icon` | non | Identifiant d'icône pris **uniquement** dans la liste du § 5.4 (ex. `"stock"`). Sans `icon` : icône de dossier classique. |
| `summary` | non | Courte description, visible seulement en survol. |

**À ne jamais mettre dans un dossier** : `code`, `markdown`, `fields`, `uses`, `screenshot`, `screenshots`, `module`, `replaces`. Ils seraient ignorés : le contenu va dans les pages rangées dans le dossier.

### 5.2 Ranger des pages dans un dossier

Dans chaque page à ranger, mets `"parent"` = le `title` **exact** du dossier (mêmes mots, mêmes accents ; majuscules/minuscules indifférentes) :

```json
{ "title": "Saisie des commandes d'achat", "type": "menu", "code": "ACH010", "parent": "Achats", "markdown": "…" }
```

- Les pages s'affichent dans le dossier **dans l'ordre du fichier**.
- Une page peut aussi être rangée sous une autre page (sous-page), avec le même mécanisme `parent`.
- **Ordre conseillé dans le fichier** : d'abord tous les dossiers (les dossiers parents avant leurs sous-dossiers), puis les pages. L'import fonctionne dans n'importe quel ordre, mais celui-ci évite les erreurs.

### 5.3 Ce que fait l'import avec les dossiers

| Situation | Résultat |
|---|---|
| Le dossier n'existe pas encore | Il est **créé** avec sa couleur et son icône. |
| Un dossier du même nom existe déjà (au même endroit) | Il est **réutilisé tel quel** : rien n'est modifié, ni son nom, ni sa couleur, ni son icône, ni les pages déjà rangées dedans. Les nouvelles pages s'y ajoutent. |
| Une page a un `parent` qui n'existe nulle part (ni dans le fichier, ni dans SilverDoc) | Un dossier portant ce nom est **créé automatiquement**, avec la couleur et l'icône par défaut. |
| Une page existante est ré-importée avec un `parent` | Elle est **déplacée** dans ce dossier (son contenu suit les règles du § 6). |

> [!WARNING] La couleur et l'icône ne sont prises en compte **qu'à la création** du dossier. Pour changer celles d'un dossier existant, Nico le fait dans SilverDoc (clic droit sur le dossier › « Couleur et icône »).

> [!WARNING] Ne crée jamais deux dossiers (ou un dossier et une page) avec le même `title` : un `parent` qui désigne ce nom deviendrait ambigu.

### 5.4 Icônes autorisées (`icon`)

Recopie l'identifiant **exactement** (minuscules, sans accent). Tout autre texte est ignoré et remplacé par l'icône de dossier.

| Thème | Identifiants (libellé) |
|---|---|
| SilverCS / ERP | `prog` (programme), `ecran`, `fenetre`, `menu`, `onglet`, `batch`, `planif` (tâche planifiée), `ve` (variable d'environnement), `param` (paramètre), `table`, `champ`, `bdd` (base de données), `sql` (requête), `procedure`, `etiquette`, `codebarre`, `imprimante`, `etat` (état / édition), `journal` (log), `script`, `declencheur`, `module`, `engrenage` (traitement) |
| Données & échanges | `fichier`, `dossier`, `excel` (Excel / CSV), `import`, `export`, `edi`, `api` (web service), `email`, `cloud` (cloud / FTP), `serveur`, `poste` (PC), `terminal` (terminal RF), `web`, `sync`, `archive`, `filtre`, `recherche`, `lien` |
| Métier | `article` (article / produit), `colis`, `stock` (stock / entrepôt), `emplacement`, `client`, `fournisseur` (fournisseur / usine), `livraison` (livraison / transport), `commande`, `facture`, `paiement` (montant / €), `qualite`, `planning`, `kpi` (indicateur), `calendrier`, `horloge` (heure / délai), `telephone` |
| Personnes & sécurité | `utilisateur`, `groupe` (groupe / service), `droits` (droits / sécurité), `cle` (clé / accès), `cadenas` (verrouillé) |
| Flux & états | `debut`, `fin`, `ok` (validé), `erreur`, `alerte`, `info`, `question`, `attente`, `boucle`, `workflow`, `idee` (idée / astuce), `commentaire`, `etoile` (important) |

### 5.5 Couleurs conseillées (`color`)

Ce sont les 12 couleurs proposées dans SilverDoc (toute autre valeur `#RRGGBB` est acceptée) :

| Couleur | Valeur | | Couleur | Valeur |
|---|---|---|---|---|
| Bleu marine (défaut) | `#1e3a8a` | | Ocre | `#ca8a04` |
| Bleu | `#2563eb` | | Orange | `#ea580c` |
| Cyan | `#0891b2` | | Rouge | `#dc2626` |
| Bleu-vert | `#0f766e` | | Rose | `#db2777` |
| Vert | `#15803d` | | Violet | `#7c3aed` |
| Vert clair | `#65a30d` | | Gris | `#475569` |

### 5.6 Exemple complet (à reproduire)

Les titres et codes ci-dessous sont des exemples : remplace-les par ceux des vraies pages.

Deux dossiers à la racine, un sous-dossier, et trois pages rangées :

```json
{
  "format": "silverdoc-pages/1",
  "space": "SilverCS",
  "pages": [
    { "title": "Achats", "type": "dossier", "color": "#ea580c", "icon": "commande" },
    { "title": "Articles", "type": "dossier", "color": "#15803d", "icon": "article" },
    { "title": "Étiquettes", "type": "dossier", "parent": "Articles", "color": "#0f766e", "icon": "etiquette" },

    {
      "title": "Saisie des commandes d'achat",
      "type": "menu",
      "code": "ACH010",
      "parent": "Achats",
      "summary": "Création des commandes fournisseurs.",
      "markdown": "## Accès\nAchats > Commandes > Saisie\n\n## Rôle\nSaisir une commande fournisseur."
    },
    {
      "title": "Création des articles",
      "type": "menu",
      "code": "ART010",
      "parent": "Articles",
      "summary": "Création de la fiche article.",
      "markdown": "## Rôle\nCréer et modifier les articles."
    },
    {
      "title": "Impression des étiquettes colis",
      "type": "prog",
      "code": "ETQP010",
      "parent": "Étiquettes",
      "summary": "Édition des étiquettes de colis.",
      "markdown": "## Objet\nImprime les étiquettes des colis préparés."
    }
  ]
}
```

Résultat dans le menu :

```
🟧 ACHATS
   └ Saisie des commandes d'achat
🟩 ARTICLES
   ├ 🟦 ÉTIQUETTES
   │    └ Impression des étiquettes colis
   └ Création des articles
```

### 5.7 Erreurs fréquentes à éviter

| ❌ Incorrect | ✅ Correct | Pourquoi |
|---|---|---|
| `"type": "Dossier"`, `"type": "folder"` | `"type": "dossier"` | Toujours ce mot exact, en minuscules. (`folder` est toléré, mais écris `dossier`.) |
| `"parent": "achat"` alors que le dossier s'appelle « Achats » | `"parent": "Achats"` | Le nom doit être identique, sinon un **nouveau** dossier « achat » est créé. |
| `"parent": "Articles/Étiquettes"` | `"parent": "Étiquettes"` | On ne met jamais de chemin : seulement le nom du dossier qui contient directement la page. |
| `"color": "vert"`, `"color": "rgb(21,128,61)"`, `"color": "#0a0"` | `"color": "#15803d"` | Uniquement `#` + 6 caractères hexadécimaux. |
| `"icon": "📦"`, `"icon": "Article"`, `"icon": "produit"` | `"icon": "article"` | Uniquement un identifiant de la liste du § 5.4. |
| `"pages": [ { "title": "Achats", "type": "dossier", "pages": [ … ] } ]` | Pages à plat dans `pages`, avec `"parent": "Achats"` | Il n'y a **jamais** de pages imbriquées dans un dossier : tout est dans le seul tableau `pages`, le rangement se fait par `parent`. |
| `"children"`, `"folder"`, `"dossier": "Achats"` dans une page | `"parent": "Achats"` | Seule la clé `parent` range une page. |
| Un dossier avec `markdown` ou `code` | Dossier sans contenu + une page `libre` rangée dedans | Un dossier n'a pas de contenu. |

## 6. Ce que fait l'import

- Une page est **mise à jour** seulement si c'est **la même page** : même `type`, même `code` **et même `title`** (sans code : même titre sous le même `parent`). Sinon elle est **créée** : un import n'écrase jamais une autre page.
- Les **dossiers** (`"type": "dossier"`) ne sont jamais modifiés par un import : voir § 5.3.
- Plusieurs pages peuvent partager un `code` (ex. les onglets d'un écran : `wdpram01` › « Description », « Famille »…) : donne-leur le même `parent` et des titres différents.
- Pour **renommer** une page par import, ajoute `"replaces": "Titre actuel"` : la page portant ce titre (même type et code) est mise à jour avec le nouveau titre.
- Toute mise à jour de page existante est signalée dans l'aperçu et demande une confirmation ; une sauvegarde de la base est faite avant chaque import.
- Lors d'une mise à jour, les **captures d'écran et les zones déjà dessinées sont conservées** : chaque champ retrouve sa zone grâce à son `name`.
- L'ancienne version reste disponible dans l'historique de la page.
- Une prévisualisation liste les créations, mises à jour et avertissements avant d'enregistrer.

## 7. Consignes de qualité

1. Une page par menu, programme, VE ou table de paramétrage. Plusieurs pages peuvent être dans un même fichier.
2. Si l'utilisateur demande un classement, crée d'abord les dossiers (`"type": "dossier"`) en tête du tableau `pages`, puis range chaque page avec `"parent"` (§ 5). Sans demande de classement, ne crée pas de dossier.
3. Phrases courtes, vocabulaire de l'utilisateur, pas de jargon de développeur dans les pages `menu` et `procedure`.
4. Toute VE, table de paramétrage ou table citée dans le texte doit aussi figurer dans `uses`.
5. En cas de doute sur une information, omets-la ou écris-le explicitement (« à confirmer »).
6. Rends uniquement le JSON, strictement valide (pas de virgule finale, pas de commentaire).
