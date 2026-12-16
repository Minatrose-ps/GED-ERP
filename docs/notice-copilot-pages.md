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
| `pages[].type` | oui | Un de : `menu`, `prog` (programme / traitement), `ve` (variable d'environnement), `param` (table de paramétrage), `ecran`, `procedure` (mode opératoire), `libre`. |
| `pages[].code` | recommandé | Identifiant unique dans SilverCS : code du menu, nom du programme, nom de la VE, nom de la table de paramétrage. **Sert à retrouver la page lors d'un ré-import** : garde exactement le même code. |
| `pages[].parent` | non | Page sous laquelle ranger celle-ci : soit son titre exact, soit `type:CODE` (ex. `"menu:VTE000"`). La page parente peut être dans le même fichier. Si aucun titre ne correspond, un **dossier de rangement** à ce nom est créé dans le menu. |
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

## 5. Ce que fait l'import

- Une page est **mise à jour** seulement si c'est **la même page** : même `type`, même `code` **et même `title`** (sans code : même titre sous le même `parent`). Sinon elle est **créée** : un import n'écrase jamais une autre page.
- `"type": "dossier"` crée un **dossier de rangement** (libellé du menu, sans contenu) ; options `"color": "#15803d"` et `"icon"` (identifiant d'une icône des schémas, ex. `"etiquette"`, `"batch"`, `"stock"`). Un dossier déjà présent (même titre, même parent) est réutilisé tel quel, jamais modifié.
- Plusieurs pages peuvent partager un `code` (ex. les onglets d'un écran : `wdpram01` › « Description », « Famille »…) : donne-leur le même `parent` et des titres différents.
- Pour **renommer** une page par import, ajoute `"replaces": "Titre actuel"` : la page portant ce titre (même type et code) est mise à jour avec le nouveau titre.
- Toute mise à jour de page existante est signalée dans l'aperçu et demande une confirmation ; une sauvegarde de la base est faite avant chaque import.
- Lors d'une mise à jour, les **captures d'écran et les zones déjà dessinées sont conservées** : chaque champ retrouve sa zone grâce à son `name`.
- L'ancienne version reste disponible dans l'historique de la page.
- Une prévisualisation liste les créations, mises à jour et avertissements avant d'enregistrer.

## 6. Consignes de qualité

1. Une page par menu, programme, VE ou table de paramétrage. Plusieurs pages peuvent être dans un même fichier.
2. Phrases courtes, vocabulaire de l'utilisateur, pas de jargon de développeur dans les pages `menu` et `procedure`.
3. Toute VE, table de paramétrage ou table citée dans le texte doit aussi figurer dans `uses`.
4. En cas de doute sur une information, omets-la ou écris-le explicitement (« à confirmer »).
5. Rends uniquement le JSON, strictement valide (pas de virgule finale, pas de commentaire).
