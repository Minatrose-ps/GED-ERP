//! Templates de pages fournis par défaut (modifiables ensuite dans l'outil).
use serde_json::{Value, json};

fn h(id: &str, level: u8, text: &str) -> Value {
    json!({"id": id, "type": "heading", "level": level, "text": text})
}
fn t(id: &str, hint: &str) -> Value {
    json!({"id": id, "type": "text", "text": "", "hint": hint})
}
fn page(blocks: Vec<Value>) -> Value {
    json!({"blocks": blocks, "meta": {"deps": [], "tables": []}})
}

pub fn builtin() -> Vec<(&'static str, &'static str, Value)> {
    vec![
        (
            "Menu",
            "menu",
            page(vec![
                h("b1", 2, "Accès"),
                t("b2", "Chemin du menu, ex. : Ventes > Commandes > Saisie des commandes"),
                h("b3", 2, "Rôle"),
                t("b4", "À quoi sert ce menu, qui l'utilise, à quel moment du processus."),
                h("b5", 2, "Écran"),
                json!({"id":"b6","type":"screenshot","image_id":null,"caption":"Écran principal","zones":[]}),
                h("b7", 2, "Champs"),
                json!({"id":"b8","type":"field","name":"","shot":"b6","zone":null,"column":"","mandatory":false,"default":"","text":"","hint":"Description du champ, règles de saisie, contrôles."}),
                h("b9", 2, "Boutons et actions"),
                json!({"id":"b10","type":"table","header":true,"rows":[["Bouton / touche","Action"],["",""]]}),
                json!({"id":"b11","type":"callout","variant":"warn","text":"","hint":"Points d'attention, pièges connus."}),
            ]),
        ),
        (
            "Variable d'environnement (VE)",
            "ve",
            page(vec![
                h("b1", 2, "Description"),
                t("b2", "Ce que contrôle cette variable d'environnement."),
                h("b3", 2, "Valeurs possibles"),
                json!({"id":"b4","type":"table","header":true,"rows":[["Valeur","Effet"],["",""]]}),
                h("b5", 2, "Valeur par défaut"),
                t("b6", "Valeur livrée et valeur actuellement utilisée chez nous."),
                json!({"id":"b7","type":"callout","variant":"danger","text":"","hint":"Impact d'une modification (programmes concernés, données existantes…)."}),
            ]),
        ),
        (
            "Programme",
            "prog",
            page(vec![
                h("b1", 2, "Objet"),
                t("b2", "Ce que fait le programme en une ou deux phrases."),
                h("b3", 2, "Déclenchement"),
                t("b4", "Depuis quel menu, quel bouton, quel traitement batch… Utilisez [[menu:CODE]] pour lier un menu."),
                h("b5", 2, "Traitement"),
                t("b6", "1. Première étape\n2. Deuxième étape"),
                h("b7", 2, "Écran"),
                json!({"id":"b8","type":"screenshot","image_id":null,"caption":"","zones":[]}),
                json!({"id":"b9","type":"field","name":"","shot":"b8","zone":null,"column":"","mandatory":false,"default":"","text":"","hint":"Description du champ."}),
                h("b10", 2, "Messages d'erreur"),
                json!({"id":"b11","type":"table","header":true,"rows":[["Message","Cause","Solution"],["","",""]]}),
            ]),
        ),
        (
            "Table de paramétrage",
            "param",
            page(vec![
                h("b1", 2, "Rôle"),
                t("b2", "Ce que paramètre cette table. Table physique : [[table:NOM_TABLE]]"),
                h("b3", 2, "Accès"),
                t("b4", "Menu de saisie : [[menu:CODE]]"),
                h("b5", 2, "Valeurs paramétrées"),
                json!({"id":"b6","type":"table","header":true,"rows":[["Code","Libellé","Commentaire"],["","",""]]}),
                json!({"id":"b7","type":"callout","variant":"info","text":"","hint":"Règles de gestion, qui a le droit de modifier."}),
            ]),
        ),
        (
            "Écran",
            "ecran",
            page(vec![
                json!({"id":"b1","type":"screenshot","image_id":null,"caption":"","zones":[]}),
                json!({"id":"b2","type":"field","name":"","shot":"b1","zone":null,"column":"","mandatory":false,"default":"","text":"","hint":"Description du champ."}),
            ]),
        ),
        (
            "Procédure / mode opératoire",
            "procedure",
            page(vec![
                h("b1", 2, "Objectif"),
                t("b2", "Ce que l'utilisateur doit obtenir à la fin."),
                h("b3", 2, "Prérequis"),
                t("b4", "- Droits nécessaires\n- Paramétrage préalable"),
                h("b5", 2, "Étapes"),
                t("b6", "1. Ouvrir [[menu:CODE]]\n2. …"),
                json!({"id":"b7","type":"callout","variant":"tip","text":"","hint":"Astuce."}),
            ]),
        ),
    ]
}

pub fn welcome() -> Value {
    json!({"blocks": [
        h("w1", 1, "Bienvenue dans SilverDoc"),
        json!({"id":"w2","type":"text","text":"Cet espace documente l'ERP **SilverCS**. Chaque page a un **type** (menu, programme, VE, table de paramétrage, écran, procédure…) et peut être créée à partir d'un **template**."}),
        h("w3", 2, "Écrire une page"),
        json!({"id":"w4","type":"text","text":"- Cliquez sur **Modifier** puis ajoutez des blocs avec le bouton **+**.\n- Mise en forme : `**gras**`, `*italique*`, `` `code` ``, listes avec `- ` ou `1. `.\n- Collez une capture d'écran (Ctrl+V) directement dans un bloc Capture."}),
        h("w5", 2, "Références cliquables"),
        json!({"id":"w6","type":"text","text":"Dans n'importe quel texte : `[[ve:CODE]]` pour une variable d'environnement, `[[param:CODE]]` pour une table de paramétrage, `[[menu:CODE]]`, `[[prog:CODE]]`, `[[table:CLIENT]]` ou `[[table:CLIENT.CODE_CLI]]` pour la base de données. Le bouton **Référence** de l'éditeur les insère pour vous."}),
        json!({"id":"w7","type":"callout","variant":"tip","text":"Le panneau **Dépendances** en haut de chaque page liste les VE, tables de paramétrage et tables de la base utilisées : un clic vous y emmène."}),
    ], "meta": {"deps": [], "tables": []}})
}
