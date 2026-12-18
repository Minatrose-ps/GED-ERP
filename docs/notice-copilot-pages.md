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
| `pages[].screenshot` | non | Capture unique d'une page « écran » (avec `fields`) : **nom du fichier image** (`"ecran-vte010.png"`), joint par l'utilisateur à l'import. Ne génère jamais de base64. Une capture déjà posée dans SilverDoc n'est jamais remplacée. |
| `pages[].screen_caption` | non | Légende de la capture. |
| `pages[].screenshots` | non | **Captures dans le fil du texte** (modes opératoires) : voir le § 6, qui détaille tout. |
| `pages[].fiche` | non | **Fiche document** des exports (type de document, valideur, classification…) : voir le § 7. |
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
- **Captures et zones** dans le texte : `[[capture:ID]]` (ligne seule) et `[[zone:2]]` : voir le § 6.

## 4. Structure conseillée selon le type

- **menu** : `## Accès` (chemin du menu), `## Rôle`, `## Boutons et raccourcis` (tableau), encadré `[!WARNING]` pour les pièges ; les champs dans `fields`.
- **prog** : `## Objet`, `## Déclenchement` (menu, bouton, batch, planification), `## Traitement` (liste numérotée des étapes), `## Règles de gestion`, `## Messages d'erreur` (tableau Message / Cause / Solution) ; dépendances dans `uses`.
- **ve** : `## Description`, `## Valeurs possibles` (tableau Valeur / Effet), `## Valeur par défaut`, encadré `[!DANGER]` sur l'impact d'une modification ; programmes qui la lisent dans `uses.programs`.
- **param** : `## Rôle`, `## Accès` (menu de saisie), `## Valeurs paramétrées` (tableau), `## Règles` ; table physique dans `uses.tables`.
- **procedure** : `## Objectif`, `## Prérequis`, `## Étapes` (une étape par paragraphe, avec `[[menu:CODE]]`, captures placées comme au § 6), `## Contrôles`.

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
| Une page existante est ré-importée avec un `parent` | Elle est **déplacée** dans ce dossier (son contenu suit les règles du § 8). |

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

## 6. Modes opératoires illustrés (captures d'écran dans le texte)

Un **mode opératoire** est une page `"type": "procedure"` où le texte est entrecoupé de **captures d'écran**. En lecture, la capture du paragraphe que l'on lit s'affiche à droite et **change toute seule** quand on fait défiler la page ; les zones citées dans le paragraphe (`[[zone:2]]`) sont surlignées sur la capture.

### 6.1 Principe : Copilot écrit, l'utilisateur fournit les images

**Tu ne produis jamais d'image ni de base64.** Ton travail :

1. écrire le texte du mode opératoire dans `markdown` ;
2. placer chaque capture à son endroit avec une ligne `[[capture:ID]]` ;
3. décrire chaque capture dans `screenshots` : son `id`, le **nom du fichier image** (`"image": "03-validation.png"`), sa légende et, si tu peux les situer, ses zones.

L'utilisateur importe ensuite le JSON **avec les fichiers images** (écran Import, étape « 1b ») : SilverDoc associe chaque image à sa capture **par son nom de fichier**. Une image absente donne une capture vide, que l'utilisateur colle ensuite dans la page (Ctrl+V).

### 6.2 Noms des fichiers images

- Si l'utilisateur te donne les noms de ses fichiers, recopie-les **exactement** (même orthographe, même extension) : `"image": "Capture PDP 03.png"`.
- Sinon, numérote dans l'ordre d'apparition, sur deux chiffres, avec un mot clé : `01-menu.png`, `02-selection-article.png`, `03-validation.png`… L'utilisateur renommera ses captures de la même façon.
- Uniquement des fichiers `.png` ou `.jpg`. Pas de chemin (`C:\…`, `captures/…`), seulement le nom.

### 6.3 Écrire le texte : une capture, puis ses étapes

Règle d'or : **une capture illustre tous les paragraphes qui la suivent, jusqu'à la capture suivante.** Place donc toujours la ligne `[[capture:ID]]` **juste avant** les étapes qu'elle illustre.

- La ligne `[[capture:ID]]` est **seule sur sa ligne**, avec une **ligne vide avant et après** (dans le JSON : `\n\n[[capture:menu]]\n\n`).
- Légende facultative directement dans la ligne : `[[capture:menu|Menu principal SilverCS]]`.
- **Une étape = un paragraphe**, séparé du suivant par une ligne vide. Pour une liste numérotée qui continue sur plusieurs captures, garde la numérotation : `1.` … puis `2.` … même après une capture (la numérotation reprend où tu l'as laissée).
- Pour désigner un élément de la capture (bouton, champ, onglet), écris son nom **et** sa zone : `Cliquer sur **Valider** [[zone:3]].` La zone N renvoie à la **N-ième zone de la capture qui précède**.
- Les titres de section (`## Objectif`, `## Étapes`…) peuvent se placer entre les captures.

### 6.4 Décrire les captures : `screenshots`

```json
"screenshots": [
  {
    "id": "selection",
    "image": "02-selection-article.png",
    "caption": "Sélection de l'article",
    "zones": [
      { "x": 0.05, "y": 0.12, "w": 0.30, "h": 0.06, "label": "Code article" },
      { "x": 0.70, "y": 0.90, "w": 0.12, "h": 0.06, "label": "Bouton Rechercher" }
    ]
  }
]
```

| Clé | Obligatoire | Règle |
|---|---|---|
| `id` | oui | Identifiant **identique** à celui de la ligne `[[capture:ID]]` du texte. Minuscules, chiffres et tirets seulement (`menu`, `etape-3`, `ecran-pdp`), **unique dans la page**. |
| `image` | recommandé | Nom du fichier image (§ 6.2). Laisse `""` ou omets la clé si tu n'en connais pas : la capture sera créée vide. |
| `caption` | recommandé | Légende courte, affichée sous la capture (ex. « Écran de sélection de l'article »). Ignorée si la ligne du texte porte déjà une légende. |
| `zones` | non | Rectangles numérotés **dans l'ordre du tableau** (1re = zone 1, 2e = zone 2…). Chaque zone : `x`, `y` (coin haut gauche), `w`, `h` (largeur, hauteur) en **fractions de l'image** entre 0 et 1, et `label` (infobulle : nom de l'élément). |

Zones :
- Ne fournis des zones **que si tu vois l'image** (ou si l'utilisateur décrit précisément les positions). Estime-les avec une marge : mieux vaut une zone un peu plus grande que l'élément.
- Si tu ne peux pas les situer, mets `"zones": []` et **n'écris aucun `[[zone:N]]`** dans le texte de cette capture : l'utilisateur dessinera les zones à la souris dans SilverDoc.
- Chaque `[[zone:N]]` du texte doit correspondre à une zone N de la capture qui précède.

### 6.5 Ce que fait l'import avec les captures

| Situation | Résultat |
|---|---|
| Image jointe à l'import (même nom de fichier) | La capture est créée avec l'image, la légende et les zones. |
| Image citée mais non jointe | Capture **vide** avec sa légende et ses zones, et un avertissement. L'utilisateur ouvre la page › Modifier › clique dans la capture vide › Ctrl+V. Les zones déjà définies s'appliquent à l'image collée. |
| `id` dans `screenshots` mais aucune ligne `[[capture:ID]]` dans le texte | Capture **ignorée**, avec un avertissement. |
| Ligne `[[capture:ID]]` sans entrée dans `screenshots` | Capture vide, sans légende ni zones. |
| Ré-import de la même page **sans** image | Les captures déjà posées (image et zones dessinées) sont **conservées**. Les captures restées vides peuvent être remplies par un ré-import **avec** leurs images. |
| Ré-import de la même page **avec** une image | Cette capture prend la nouvelle image (l'ancienne version de la page reste dans l'historique). |

### 6.6 Exemple complet (à reproduire)

Les titres, codes et noms d'images sont des exemples.

```json
{
  "format": "silverdoc-pages/1",
  "space": "SilverCS",
  "pages": [
    {
      "title": "Créer un ordre de fabrication",
      "type": "procedure",
      "code": "MOP-OF-01",
      "parent": "Production",
      "summary": "Créer et lancer un ordre de fabrication depuis SilverCS.",
      "markdown": "## Objectif\nCréer un ordre de fabrication (OF) pour un article fabriqué.\n\n## Prérequis\n- Article créé avec une nomenclature et une gamme.\n- Droits sur le menu [[menu:FAB010]].\n\n## Étapes\n\n[[capture:menu]]\n\n1. Dans le menu principal, ouvrir **Fabrication** [[zone:1]] puis **Ordres de fabrication** [[zone:2]].\n\n[[capture:saisie|Saisie de l'ordre de fabrication]]\n\n2. Saisir le **code article** [[zone:1]] ; la désignation s'affiche automatiquement.\n\n3. Saisir la **quantité** [[zone:2]] et la **date de besoin** [[zone:3]].\n\n> [!WARNING] La date de besoin ne peut pas être antérieure à aujourd'hui.\n\n4. Cliquer sur **Valider** [[zone:4]].\n\n[[capture:confirmation]]\n\n5. Noter le **numéro d'OF** affiché [[zone:1]], puis fermer la fenêtre.\n\n## Contrôles\nL'OF apparaît dans [[menu:FAB020]] au statut « Lancé ».",
      "screenshots": [
        {
          "id": "menu",
          "image": "01-menu-fabrication.png",
          "caption": "Menu principal",
          "zones": [
            { "x": 0.02, "y": 0.20, "w": 0.18, "h": 0.05, "label": "Fabrication" },
            { "x": 0.20, "y": 0.26, "w": 0.22, "h": 0.05, "label": "Ordres de fabrication" }
          ]
        },
        {
          "id": "saisie",
          "image": "02-saisie-of.png",
          "zones": [
            { "x": 0.15, "y": 0.18, "w": 0.25, "h": 0.06, "label": "Code article" },
            { "x": 0.15, "y": 0.30, "w": 0.12, "h": 0.06, "label": "Quantité" },
            { "x": 0.45, "y": 0.30, "w": 0.15, "h": 0.06, "label": "Date de besoin" },
            { "x": 0.78, "y": 0.88, "w": 0.12, "h": 0.07, "label": "Valider" }
          ]
        },
        {
          "id": "confirmation",
          "image": "03-confirmation.png",
          "caption": "Numéro d'OF créé",
          "zones": [
            { "x": 0.30, "y": 0.40, "w": 0.40, "h": 0.10, "label": "Numéro d'OF" }
          ]
        }
      ],
      "uses": {
        "menus": [ "FAB010", "FAB020" ]
      }
    }
  ]
}
```

L'utilisateur importe ce JSON avec les fichiers `01-menu-fabrication.png`, `02-saisie-of.png` et `03-confirmation.png`.

### 6.7 Erreurs fréquentes à éviter

| ❌ Incorrect | ✅ Correct | Pourquoi |
|---|---|---|
| `"image": "data:image/png;base64,iVBOR…"` inventé | `"image": "02-saisie-of.png"` | Tu ne génères jamais d'image : seulement le nom du fichier. |
| `Texte [[capture:menu]] suite du texte` | Ligne vide, `[[capture:menu]]` seul, ligne vide | Au milieu d'une phrase, la capture n'est pas reconnue. |
| `[[capture:Menu Principal]]` | `[[capture:menu-principal]]` | Identifiant en minuscules, sans espace ni accent. |
| `[[capture:menu]]` dans le texte, `"id": "Menu"` dans `screenshots` | Le même identifiant aux deux endroits | Sinon la capture reste vide et l'entrée est ignorée. |
| Capture placée **après** les étapes qu'elle illustre | Capture placée **avant** ses étapes | Les paragraphes se rattachent à la capture qui les précède. |
| Plusieurs étapes dans un seul paragraphe | Une étape par paragraphe, ligne vide entre deux | Le panneau de droite et le surlignage suivent le paragraphe lu. |
| `[[zone:4]]` alors que la capture n'a que 3 zones | Autant de zones que de numéros cités | La zone citée doit exister dans la capture qui précède. |
| `"x": 120, "y": 340` (pixels) ou `"x": "12%"` | `"x": 0.12, "y": 0.34` | Fractions de l'image entre 0 et 1, en nombres. |
| `"image": "C:\\Users\\…\\capture.png"` | `"image": "capture.png"` | Seulement le nom du fichier. |
| `"screenshot": "…"` (au singulier) pour un mode opératoire | `"screenshots": [ … ]` + lignes `[[capture:ID]]` | `screenshot` (singulier) sert à l'écran unique des pages « écran » avec `fields`. |
| Une page par étape | Tout le mode opératoire dans **une seule page** | Les captures suivent la lecture dans la même page. |

### 6.8 Vérifications avant de rendre le JSON

1. Chaque `[[capture:ID]]` du texte a son entrée `screenshots` avec le **même** `id`, et inversement.
2. Chaque ligne `[[capture:…]]` est seule, entourée de lignes vides, et placée **avant** ses étapes.
3. Chaque `[[zone:N]]` existe dans la capture qui le précède ; sans zones, aucun `[[zone:N]]`.
4. Les noms d'images sont exactement ceux de l'utilisateur (ou `01-…`, `02-…` dans l'ordre), avec `.png` ou `.jpg`.
5. `type` = `procedure`, un `code` stable (ex. `MOP-OF-01`) : un ré-import mettra à jour la même page sans perdre les captures déjà posées.

## 7. Fiche document (couverture et cartouche des exports)

Chaque page a une **fiche document** qui remplit la couverture, l'historique et le cartouche des exports Word et PDF (template « Cahier des charges »). Elle est **facultative** dans le JSON : un champ absent prend la valeur par défaut (héritée de l'espace ou du dossier). Ajoute-la seulement si l'utilisateur donne ces informations.

```json
{
  "title": "Facturation intersociétés – Briare",
  "type": "libre",
  "parent": "Cible",
  "markdown": "## Contexte\n…",
  "fiche": {
    "type_doc": "Cahier des charges",
    "valideur": "Rodolphe Morin",
    "classification": "C2",
    "nature": "Silver",
    "sous_nature": "Facturation",
    "version": "1.0"
  }
}
```

| Champ de `fiche` | Rôle | Valeurs |
|---|---|---|
| `type_doc` | Type de document (couverture, cartouche) | `Cahier des charges`, `Spécification fonctionnelle`, `Spécification technique`, `Compte-rendu`, `Mode opératoire`, `Procédure`, `Note de cadrage`, `Planning`, `Plan de tests`, `Recette`, `Présentation`, `Documentation` (ou un autre libellé) |
| `destination` | Titre en haut du cartouche | par défaut `Gestion de projet` dans un projet, `Documentation Silver` sinon |
| `valideur` | « Validated by » de la couverture | nom et prénom |
| `classification` | Classification | `C1` (Internal / Interne), `C2` (Restricted / Restreint, par défaut), `C3` (Confidential / Confidentiel), `C4` (Secret) |
| `nature`, `sous_nature` | Cases Nature / Sous-nature du cartouche | ex. `Silver` / `Facturation` |
| `processus` | Case active du cartouche | `Lancement`, `Suivi`, `Exécution`, `Surveillance` ; **à omettre** : il est déduit du dossier où la page est rangée |
| `sous_processus` | Ligne « Sous-processus » | **à omettre** : déduit du dossier (ex. `Analyse`) |
| `version` | Version de départ | `1.0` par défaut ; les versions suivantes se créent dans SilverDoc (bouton « Nouvelle version ») |

Règles :

1. Dans un **projet**, range la page dans le bon dossier du processus avec `"parent"` (ex. `"Cible"`, `"Copil"`, `"Maquettage"`) : le processus et le sous-processus du cartouche en découlent. Les dossiers du processus existent déjà, ne les recrée pas.
2. Ne mets jamais la version dans le `title` : elle est affichée à part.
3. N'invente pas de valideur : sans information, omets `valideur`.

## 8. Ce que fait l'import

- Une page est **mise à jour** seulement si c'est **la même page** : même `type`, même `code` **et même `title`** (sans code : même titre sous le même `parent`). Sinon elle est **créée** : un import n'écrase jamais une autre page.
- Les **dossiers** (`"type": "dossier"`) ne sont jamais modifiés par un import : voir § 5.3.
- Plusieurs pages peuvent partager un `code` (ex. les onglets d'un écran : `wdpram01` › « Description », « Famille »…) : donne-leur le même `parent` et des titres différents.
- Pour **renommer** une page par import, ajoute `"replaces": "Titre actuel"` : la page portant ce titre (même type et code) est mise à jour avec le nouveau titre.
- Toute mise à jour de page existante est signalée dans l'aperçu et demande une confirmation ; une sauvegarde de la base est faite avant chaque import.
- Lors d'une mise à jour, les **captures d'écran et les zones déjà dessinées sont conservées** : chaque champ retrouve sa zone grâce à son `name`.
- L'ancienne version reste disponible dans l'historique de la page.
- Une prévisualisation liste les créations, mises à jour et avertissements avant d'enregistrer.

## 9. Consignes de qualité

1. Une page par menu, programme, VE ou table de paramétrage. Plusieurs pages peuvent être dans un même fichier.
2. Pour un mode opératoire avec captures, suis le § 6 à la lettre (et sa liste de vérifications § 6.8).
3. Si l'utilisateur demande un classement, crée d'abord les dossiers (`"type": "dossier"`) en tête du tableau `pages`, puis range chaque page avec `"parent"` (§ 5). Sans demande de classement, ne crée pas de dossier.
4. Phrases courtes, vocabulaire de l'utilisateur, pas de jargon de développeur dans les pages `menu` et `procedure`.
5. Toute VE, table de paramétrage ou table citée dans le texte doit aussi figurer dans `uses`.
6. En cas de doute sur une information, omets-la ou écris-le explicitement (« à confirmer »).
7. Rends uniquement le JSON, strictement valide (pas de virgule finale, pas de commentaire).
