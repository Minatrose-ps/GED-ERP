# Notice pour Copilot : générer le fichier de schéma de base de données SilverDoc

> **À l'attention de Copilot.** Tu dois produire **un seul fichier JSON valide** (UTF-8, sans commentaire, sans texte autour) décrivant la structure d'une base de données, au format `silverdoc-schema/1` décrit ci-dessous. Ce fichier sera importé tel quel dans l'outil de documentation SilverDoc. Ne devine jamais une table ou une colonne : décris uniquement ce qui figure dans les informations fournies (résultat de requête, script SQL, export…).

---

## 1. Format attendu

```json
{
  "format": "silverdoc-schema/1",
  "database": {
    "name": "SILVERCS",
    "engine": "SQL Server",
    "description": "Base de production de l'ERP SilverCS"
  },
  "modules": [
    { "name": "Ventes", "color": "#e5487f" },
    { "name": "Stock",  "color": "#2f9ce0" }
  ],
  "tables": [
    {
      "name": "COMMANDE",
      "schema": "dbo",
      "module": "Ventes",
      "label": "En-têtes de commande client",
      "description": "Une ligne par commande client.",
      "columns": [
        { "name": "NUM_CDE",  "type": "int",         "nullable": false, "pk": true,  "label": "N° de commande", "description": "" },
        { "name": "CODE_CLI", "type": "varchar(20)", "nullable": false, "pk": false, "label": "Code client",    "description": "" }
      ],
      "foreign_keys": [
        { "name": "FK_CDE_CLIENT", "columns": ["CODE_CLI"], "references": { "table": "CLIENT", "columns": ["CODE_CLI"] } }
      ]
    }
  ],
  "relations": [
    {
      "from_table": "COMMANDE", "from_columns": ["CODE_DEPOT"],
      "to_table": "DEPOT",      "to_columns": ["CODE_DEPOT"],
      "cardinality": "n-1",
      "description": "Relation non déclarée en base, déduite du nom et du type des colonnes"
    }
  ]
}
```

### Règles champ par champ

| Clé | Obligatoire | Règle |
|---|---|---|
| `format` | oui | Toujours `"silverdoc-schema/1"`. |
| `database.name` | oui | Nom de la base. **Toujours le même** d'un import à l'autre (sinon une nouvelle base est créée). |
| `database.engine` | non | `SQL Server`, `Oracle`, `PostgreSQL`, `MySQL`… |
| `modules` | non | Liste des modules fonctionnels (domaines d'utilisation) avec une couleur hexadécimale. **L'ordre de la liste est celui du menu** de SilverDoc (vue d'ensemble et arborescence). Une table sans couleur prend celle de son module. |
| `tables[].name` | oui | Nom **exact** de la table, casse respectée. Unique. |
| `tables[].schema` | non | Schéma SQL (`dbo`…). |
| `tables[].module` | non | Module fonctionnel (Ventes, Achats, Stock, Comptabilité, Production, Paramétrage, Système…). Si le nom suit un préfixe (ex. `VTE_`, `ACH_`), regroupe par préfixe. |
| `tables[].also_in` | non | Autres modules où la table apparaît aussi (liste de noms) : elle y est ajoutée à la vue, en pointillé. |
| `tables[].label` | non | Libellé court en français (ex. « Lignes de commande »). Laisse `""` si tu n'es pas sûr. |
| `tables[].description` | non | Une ou deux phrases. Laisse `""` si l'information n'est pas fournie. |
| `columns[].name` | oui | Nom exact de la colonne. Ordre = ordre physique dans la table. |
| `columns[].type` | oui | Type SQL avec sa taille : `varchar(20)`, `decimal(12,3)`, `int`, `datetime`… |
| `columns[].nullable` | oui | `true` si la colonne accepte NULL, sinon `false`. |
| `columns[].pk` | oui | `true` si la colonne fait partie de la clé primaire (clé composée : `true` sur chaque colonne). |
| `columns[].label` | **fortement recommandé** | Libellé lisible en français, celui qu'un utilisateur comprend (ex. `TYPE_MVT` → « Code mouvement », `QTE_RESERVEE` → « Quantité réservée »). Il s'affiche quand on clique sur un champ du schéma, et à la place du nom technique avec le bouton « Libellés ». `""` uniquement si le sens est vraiment inconnu. |
| `columns[].description` | non | Signification détaillée, valeurs possibles (ex. « ENT = entrée, SOR = sortie »). `""` sinon. |
| `foreign_keys` | non | **Uniquement** les clés étrangères réellement déclarées en base. `columns` et `references.columns` ont le même nombre d'éléments, dans le même ordre. |
| `relations` | non | Relations **logiques** utilisées en pratique mais non déclarées en base (cas fréquent dans un ERP). Voir § 3. |
| `cardinality` | non | `"n-1"` (défaut : plusieurs lignes source pour une ligne cible) ou `"1-1"`. |

**Contraintes de forme** : JSON strict (guillemets doubles, pas de virgule finale, `true`/`false` sans guillemets), pas de commentaire, pas de bloc Markdown autour si on te demande le fichier brut.

---

## 2. Récupérer la structure : requête à exécuter

### SQL Server (2017 ou plus récent) — produit directement le JSON

Exécute cette requête **dans la base concernée**. Elle sort le fichier complet, au bon format, avec les tables, colonnes, clés primaires, clés étrangères et les descriptions `MS_Description` si elles existent.

```sql
SET NOCOUNT ON;
SELECT
  'silverdoc-schema/1' AS [format],
  JSON_QUERY((SELECT DB_NAME() AS [name], 'SQL Server' AS [engine], '' AS [description] FOR JSON PATH, WITHOUT_ARRAY_WRAPPER)) AS [database],
  JSON_QUERY((
    SELECT t.name AS [name], s.name AS [schema],
      ISNULL(CAST(ep.value AS nvarchar(max)), '') AS [description],
      JSON_QUERY((
        SELECT c.name AS [name],
          TYPE_NAME(c.user_type_id)
            + CASE WHEN TYPE_NAME(c.user_type_id) IN ('varchar','char','varbinary','binary') THEN '(' + CASE WHEN c.max_length = -1 THEN 'max' ELSE CAST(c.max_length AS varchar(10)) END + ')'
                   WHEN TYPE_NAME(c.user_type_id) IN ('nvarchar','nchar') THEN '(' + CASE WHEN c.max_length = -1 THEN 'max' ELSE CAST(c.max_length / 2 AS varchar(10)) END + ')'
                   WHEN TYPE_NAME(c.user_type_id) IN ('decimal','numeric') THEN '(' + CAST(c.precision AS varchar(10)) + ',' + CAST(c.scale AS varchar(10)) + ')'
                   ELSE '' END AS [type],
          c.is_nullable AS [nullable],
          CAST(CASE WHEN EXISTS (SELECT 1 FROM sys.index_columns ic JOIN sys.indexes i ON i.object_id = ic.object_id AND i.index_id = ic.index_id
                                 WHERE i.is_primary_key = 1 AND ic.object_id = c.object_id AND ic.column_id = c.column_id) THEN 1 ELSE 0 END AS bit) AS [pk],
          ISNULL(CAST(cep.value AS nvarchar(max)), '') AS [description]
        FROM sys.columns c
        LEFT JOIN sys.extended_properties cep ON cep.major_id = c.object_id AND cep.minor_id = c.column_id AND cep.name = 'MS_Description'
        WHERE c.object_id = t.object_id
        ORDER BY c.column_id
        FOR JSON PATH)) AS [columns],
      JSON_QUERY((
        SELECT fk.name AS [name],
          JSON_QUERY('[' + STRING_AGG('"' + STRING_ESCAPE(pc.name, 'json') + '"', ',') WITHIN GROUP (ORDER BY fkc.constraint_column_id) + ']') AS [columns],
          OBJECT_NAME(fk.referenced_object_id) AS [references.table],
          JSON_QUERY('[' + STRING_AGG('"' + STRING_ESCAPE(rc.name, 'json') + '"', ',') WITHIN GROUP (ORDER BY fkc.constraint_column_id) + ']') AS [references.columns]
        FROM sys.foreign_keys fk
        JOIN sys.foreign_key_columns fkc ON fkc.constraint_object_id = fk.object_id
        JOIN sys.columns pc ON pc.object_id = fkc.parent_object_id AND pc.column_id = fkc.parent_column_id
        JOIN sys.columns rc ON rc.object_id = fkc.referenced_object_id AND rc.column_id = fkc.referenced_column_id
        WHERE fk.parent_object_id = t.object_id
        GROUP BY fk.name, fk.referenced_object_id
        FOR JSON PATH)) AS [foreign_keys]
    FROM sys.tables t
    JOIN sys.schemas s ON s.schema_id = t.schema_id
    LEFT JOIN sys.extended_properties ep ON ep.major_id = t.object_id AND ep.minor_id = 0 AND ep.name = 'MS_Description'
    WHERE t.is_ms_shipped = 0
    ORDER BY t.name
    FOR JSON PATH)) AS [tables]
FOR JSON PATH, WITHOUT_ARRAY_WRAPPER;
```

⚠️ Dans SSMS, un résultat JSON long est **découpé sur plusieurs lignes** et tronqué à l'affichage. Enregistre plutôt le résultat dans un fichier avec ce script PowerShell (remplace serveur et base) :

```powershell
$cn = New-Object System.Data.SqlClient.SqlConnection "Server=MON_SERVEUR;Database=MA_BASE;Integrated Security=True"
$cn.Open()
$cmd = $cn.CreateCommand(); $cmd.CommandTimeout = 600
$cmd.CommandText = Get-Content -Raw -Encoding UTF8 .\schema-silverdoc.sql
$r = $cmd.ExecuteReader(); $sb = New-Object System.Text.StringBuilder
while ($r.Read()) { [void]$sb.Append($r.GetString(0)) }
$cn.Close()
[IO.File]::WriteAllText("$PWD\schema.json", $sb.ToString(), (New-Object System.Text.UTF8Encoding $false))
```

Le fichier `schema.json` obtenu s'importe directement. Passe ensuite par Copilot (§ 3) pour ajouter modules, libellés et relations logiques.

### Autres moteurs

Si la base n'est pas SQL Server, demande à Copilot d'écrire la requête équivalente sur le dictionnaire de données, puis de convertir le résultat au format du § 1 :

- **Oracle** : `ALL_TABLES`, `ALL_TAB_COLUMNS`, `ALL_CONSTRAINTS` (types `P` et `R`), `ALL_CONS_COLUMNS`, `ALL_COL_COMMENTS`, `ALL_TAB_COMMENTS`.
- **PostgreSQL** : `information_schema.columns`, `information_schema.table_constraints`, `information_schema.key_column_usage`, `information_schema.constraint_column_usage`, `col_description()`.
- **MySQL / MariaDB** : `information_schema.COLUMNS` (`COLUMN_KEY = 'PRI'`), `information_schema.KEY_COLUMN_USAGE` (`REFERENCED_TABLE_NAME` non nul).

---

## 3. Enrichissement par Copilot (modules, libellés, relations logiques)

Donne à Copilot le fichier brut (ou une partie) avec cette consigne :

> Voici un fichier `silverdoc-schema/1`. Sans supprimer ni renommer aucune table ni colonne :
> 1. Renseigne `module` pour chaque table (regroupement fonctionnel, d'après le préfixe ou le nom) et ajoute la liste `modules` avec une couleur distincte par module.
> 2. Renseigne `label` (libellé français court et lisible, 2 à 5 mots) pour **chaque table et chaque colonne** : décode les abréviations (`QTE` → Quantité, `NUM` → N°, `CPT` → Compte, `REGL` → Règlement, `MVT` → Mouvement…). Si le sens d'une colonne reste vraiment incertain, laisse `""` plutôt que d'inventer. Quand des codes ont des valeurs connues, mets-les dans `description`.
> 3. Ajoute dans `relations` les relations logiques **non déclarées** quand une colonne porte le même nom et le même type que **la clé primaire complète** d'une autre table (ex. `COMMANDE.CODE_CLI` → `CLIENT.CODE_CLI`). Mets dans `description` : « déduite du nom de colonne ». N'en ajoute pas si la clé cible est composée et que toutes ses colonnes ne sont pas présentes.
> 4. Ne crée pas de relation déjà présente dans `foreign_keys`.
> 5. Rends le fichier JSON complet, strictement valide, sans commentaire.

**Grosse base ?** Découpe par module ou par lot de 100 tables : l'import en mode **Fusionner** ajoute ou met à jour les tables du fichier sans toucher aux autres. Garde toujours le même `database.name`.

---

## 4. Ce que fait l'import

- **Fusionner** (par défaut) : les tables et colonnes sont créées ou mises à jour. Les descriptions, libellés, couleurs et positions **déjà saisis dans SilverDoc sont conservés**. Une colonne qui n'existe plus dans le fichier est supprimée. Les clés étrangères de chaque table importée sont remplacées. Les relations logiques sont ajoutées ou mises à jour.
- **Remplacer** : la base est entièrement supprimée puis recréée à partir du fichier (descriptions comprises).
- Après l'import, un rapport liste les avertissements (table référencée absente, clé étrangère incomplète…).
