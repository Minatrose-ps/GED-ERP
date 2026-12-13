import json, sys
sys.path.insert(0, __import__("os").path.dirname(__file__))
from shots import screen
P = []
def page(**k): P.append(k); return k
def T(*rows):  # tableau markdown
    out = ["| " + " | ".join(rows[0]) + " |", "|" + "---|" * len(rows[0])]
    out += ["| " + " | ".join(r) + " |" for r in rows[1:]]
    return "\n".join(out)
def menu_with_shot(title, code, parent, summary, md, fields, uses, grid=None, buttons=None, caption=""):
    """fields: (libellé, valeur affichée, largeur, colonne, obligatoire, colonne_bdd, défaut, description)"""
    url, zones = screen(title, [(f[0], f[1], f[2], f[3], f[4]) for f in fields], grid, **({"buttons": buttons} if buttons else {}))
    fl = [{"name": f[0], "column": f[5], "mandatory": f[4], "default": f[6], "description": f[7], "zone": zones[f[0]]} for f in fields]
    if grid:
        fl.append({"name": "Lignes", "column": "", "mandatory": False, "default": "", "description": grid[2], "zone": zones["__grid__"]})
    return page(title=title, type="menu", code=code, parent=parent, summary=summary, markdown=md, fields=fl, uses=uses, screenshot=url, screen_caption=caption or f"Écran {code}")

# ---------------- Pages de module ----------------
MODS = [
  ("Module Ventes", "Du devis à la facture : devis, commandes, livraisons, facturation.", ["menu:VTE020", "menu:VTE010", "menu:VTE030", "menu:VTE040"]),
  ("Module Achats", "Commandes fournisseurs et réceptions.", ["menu:ACH010", "menu:ACH020"]),
  ("Module Stock", "Dépôts, emplacements, lots, mouvements et consultation du stock.", ["menu:STK010", "menu:STK020"]),
  ("Module Production", "Ordres de fabrication et déclarations de production.", ["menu:PRD010"]),
  ("Module Comptabilité", "Transfert des factures en comptabilité et règlements clients.", ["menu:CPT010"]),
  ("Fichiers de base", "Clients, fournisseurs, articles et tables de paramétrage.", ["menu:CLI010", "menu:ART010"]),
]
page(title="Guide SilverCS", type="libre", code="", summary="Point d'entrée de la documentation de l'ERP", markdown=
"## Comment lire cette documentation\nChaque **menu** décrit un écran : capture à droite, champs numérotés à gauche. Passez la souris sur une zone de la capture pour voir l'explication du champ.\n\n"
"Chaque page indique en haut ce qu'elle **utilise** : variables d'environnement (VE), tables de paramétrage, programmes et tables de la base. Tout est cliquable.\n\n"
"## Les modules\n" + "\n".join(f"- **{m[0]}** : {m[1]}" for m in MODS) + "\n\n"
"## Les grands flux\n1. Le [[menu:VTE020|devis]] devient une [[menu:VTE010|commande]] (programme [[prog:VTEP005]]).\n2. La commande est [[menu:VTE030|livrée]] : le stock baisse ([[prog:STKP010]]).\n3. Les bons de livraison sont [[menu:VTE040|facturés]] ([[prog:VTEP030]]) puis [[prog:CPTP010|transférés en comptabilité]].\n\n"
"> [!TIP] Pour un mode opératoire complet, voir [[procedure:PROC_CDE|Traiter une commande de bout en bout]].")
for name, desc, menus in MODS:
    page(title=name, type="libre", code="", parent="Guide SilverCS", summary=desc, markdown=f"## Rôle du module\n{desc}\n\n## Menus\n" + "\n".join(f"- [[{m}]]" for m in menus))

# ---------------- Menus avec capture ----------------
menu_with_shot("Saisie des commandes", "VTE010", "Module Ventes", "Création et modification des commandes clients",
 "## Accès\nVentes > Commandes > Saisie des commandes\n\n## Rôle\nSaisir une commande client, ligne par ligne. À la validation (F10), le programme [[prog:VTEP010]] contrôle l'encours, réserve le stock et passe la commande au statut *Validée*.\n\n"
 "## Boutons et raccourcis\n" + T(("Touche", "Action"), ("F2", "Rechercher un client ou un article"), ("F5", "Reprendre un devis"), ("F10", "Valider la commande"), ("Échap", "Quitter sans enregistrer")) +
 "\n\n> [!WARNING] Une commande validée ne peut plus être supprimée : il faut la solder.\n\n> [!INFO] Si le client dépasse son encours, la validation est bloquée selon [[ve:VTE_CTRL_ENCOURS]].",
 [("N° commande", "C2026-00415", 160, 0, False, "COMMANDE.NUM_CDE", "Automatique", "Numéro attribué à la validation. Ne se saisit pas."),
  ("Client", "CLI00042", 160, 0, True, "COMMANDE.CODE_CLI", "", "Code du client commandeur. **F2** pour rechercher. Un client *bloqué* ([[table:CLIENT.BLOQUE]]) est refusé."),
  ("Adresse livraison", "2 - Entrepôt Lyon", 260, 0, False, "COMMANDE.NUM_ADR", "Adresse principale", "Choisie parmi les [[table:ADRESSE_LIVR|adresses de livraison]] du client."),
  ("Date commande", "13/12/2026", 120, 1, True, "COMMANDE.DATE_PIECE", "Date du jour", "Date de prise de commande."),
  ("Livraison prévue", "20/12/2026", 120, 1, False, "COMMANDE.DATE_LIVR_PREVUE", "Date + 7 jours", "Date promise au client. Sert au planning des livraisons."),
  ("Représentant", "REP03", 120, 1, False, "COMMANDE.CODE_REP", "Représentant du client", "Repris de la fiche client, modifiable. Sert au calcul des commissions.")],
 {"ve": [{"code": "VTE_CTRL_ENCOURS", "note": "Blocage si encours dépassé"}, {"code": "VTE_DEPOT_DEFAUT", "note": "Dépôt de réservation"}],
  "param": ["PARAM_TVA", "PARAM_DEVISE"], "programs": ["VTEP010", "VTEP005"],
  "tables": [{"table": "COMMANDE", "usage": "ecriture"}, {"table": "LIGNE_CDE", "usage": "ecriture"}, {"table": "CLIENT", "usage": "lecture"}, {"table": "ARTICLE", "usage": "lecture"}, {"table": "TARIF_VENTE", "usage": "lecture"}]},
 grid=(["Article", "Désignation", "Qté", "Prix unit.", "Remise %", "TVA"], [["ART-1001", "Vis inox M6x20", "500", "0,12", "5", "N"], ["ART-2040", "Équerre acier 40", "120", "1,85", "0", "N"], ["ART-3300", "Kit fixation murale", "15", "24,90", "10", "N"]],
       "Une ligne par article commandé ([[table:LIGNE_CDE]]). Le prix vient du [[table:TARIF_VENTE|tarif]] en vigueur à la date de commande ; la TVA du code TVA de l'article ([[param:PARAM_TVA]])."),
 buttons=("F2 Rechercher", "F5 Reprendre devis", "F10 Valider", "Échap Quitter"))

menu_with_shot("Saisie des devis", "VTE020", "Module Ventes", "Création des devis clients",
 "## Accès\nVentes > Devis > Saisie des devis\n\n## Rôle\nPréparer une proposition chiffrée. Un devis accepté se transforme en commande avec [[prog:VTEP005]] (bouton F8).\n\n"
 "## Boutons et raccourcis\n" + T(("Touche", "Action"), ("F2", "Rechercher"), ("F8", "Transformer en commande"), ("F10", "Enregistrer")) +
 "\n\n> [!INFO] La date de validité est calculée avec [[ve:VTE_DUREE_VALIDITE_DEVIS]].",
 [("N° devis", "D2026-00188", 160, 0, False, "DEVIS.NUM_DEVIS", "Automatique", "Numéro attribué à l'enregistrement."),
  ("Client", "CLI00042", 160, 0, True, "DEVIS.CODE_CLI", "", "Client destinataire du devis. F2 pour rechercher."),
  ("Statut", "En cours", 160, 0, False, "DEVIS.STATUT", "En cours", "En cours, Accepté, Refusé, Transformé. Passe à *Transformé* après [[prog:VTEP005]]."),
  ("Date devis", "13/12/2026", 120, 1, True, "DEVIS.DATE_PIECE", "Date du jour", "Date d'émission."),
  ("Valable jusqu'au", "12/01/2027", 120, 1, False, "DEVIS.DATE_VALIDITE", "Date + durée de validité", "Après cette date, le devis ne peut plus être transformé."),
  ("Devise", "EUR", 80, 1, True, "DEVIS.CODE_DEVISE", "Devise du client", "Voir [[param:PARAM_DEVISE]].")],
 {"ve": ["VTE_DUREE_VALIDITE_DEVIS"], "param": ["PARAM_DEVISE", "PARAM_TVA"], "programs": ["VTEP005"],
  "tables": [{"table": "DEVIS", "usage": "ecriture"}, {"table": "LIGNE_DEVIS", "usage": "ecriture"}, {"table": "CLIENT", "usage": "lecture"}]},
 grid=(["Article", "Désignation", "Qté", "Prix unit.", "Remise %"], [["ART-3300", "Kit fixation murale", "50", "24,90", "12"], ["ART-1001", "Vis inox M6x20", "2000", "0,11", "8"]], "Lignes du devis ([[table:LIGNE_DEVIS]])."),
 buttons=("F2 Rechercher", "F8 Transformer en commande", "F10 Enregistrer", "Échap Quitter"))

menu_with_shot("Fiche client", "CLI010", "Fichiers de base", "Création et modification d'un client",
 "## Accès\nFichiers > Clients > Fiche client\n\n## Rôle\nToutes les informations commerciales et financières d'un client. Les valeurs saisies ici sont reprises par défaut dans les devis, commandes et factures.\n\n"
 "> [!WARNING] Modifier le mode de règlement ne change pas les factures déjà émises.\n\n## Onglets\n- **Contacts** : [[table:CONTACT]]\n- **Adresses de livraison** : [[table:ADRESSE_LIVR]]",
 [("Code client", "CLI00042", 140, 0, True, "CLIENT.CODE_CLI", "Automatique", "Identifiant unique. Ne peut plus être modifié après création."),
  ("Raison sociale", "QUINCAILLERIE DU RHÔNE", 280, 0, True, "CLIENT.RAISON_SOC", "", "Nom légal, tel qu'il doit apparaître sur les factures."),
  ("SIRET", "512 345 678 00021", 200, 0, False, "CLIENT.SIRET", "", "14 chiffres. Obligatoire pour les clients français facturés en ligne."),
  ("Pays", "FR", 60, 0, True, "CLIENT.CODE_PAYS", "FR", "Voir [[param:PARAM_PAYS]]. Un pays CEE active l'autoliquidation de TVA."),
  ("Devise", "EUR", 80, 1, True, "CLIENT.CODE_DEVISE", "EUR", "Devise de facturation ([[param:PARAM_DEVISE]])."),
  ("Régime TVA", "N", 60, 1, True, "CLIENT.CODE_TVA", "N", "Régime TVA du client ([[param:PARAM_TVA]])."),
  ("Mode de règlement", "VIR30FM", 120, 1, True, "CLIENT.CODE_REGL", "VIR30", "Calcule l'échéance des factures ([[param:PARAM_MODE_REGL]])."),
  ("Encours maximum", "25 000,00", 140, 1, False, "CLIENT.ENCOURS_MAX", "0 (pas de limite)", "Montant au-delà duquel les commandes sont bloquées ou signalées ([[ve:VTE_CTRL_ENCOURS]])."),
  ("Bloqué", "Non", 60, 1, False, "CLIENT.BLOQUE", "Non", "Un client bloqué ne peut plus recevoir de commande.")],
 {"ve": ["VTE_CTRL_ENCOURS"], "param": ["PARAM_PAYS", "PARAM_DEVISE", "PARAM_TVA", "PARAM_MODE_REGL"],
  "tables": [{"table": "CLIENT", "usage": "ecriture"}, {"table": "CONTACT", "usage": "ecriture"}, {"table": "ADRESSE_LIVR", "usage": "ecriture"}, {"table": "REPRESENTANT", "usage": "lecture"}]},
 buttons=("F2 Rechercher", "F6 Contacts", "F7 Adresses", "F10 Enregistrer", "Échap Quitter"))

menu_with_shot("Fiche article", "ART010", "Fichiers de base", "Création et modification d'un article",
 "## Accès\nFichiers > Articles > Fiche article\n\n## Rôle\nDéfinit un article vendu, acheté ou fabriqué. Le **type** conditionne les écrans où il apparaît.\n\n## Types d'article\n" +
 T(("Type", "Signification"), ("A", "Acheté (négoce)"), ("F", "Fabriqué : a une [[table:NOMENCLATURE|nomenclature]]"), ("S", "Service : pas de stock")) +
 "\n\n> [!INFO] Si **Géré par lot** est coché, chaque mouvement de stock demande un n° de lot ([[ve:STK_GESTION_LOT_FEFO]]).",
 [("Code article", "ART-3300", 140, 0, True, "ARTICLE.CODE_ART", "", "Identifiant unique de l'article."),
  ("Désignation", "Kit fixation murale", 280, 0, True, "ARTICLE.DESIGNATION", "", "Libellé imprimé sur les documents."),
  ("Famille", "FIX", 80, 0, True, "ARTICLE.CODE_FAM", "", "Détermine les comptes de vente et d'achat ([[param:FAMILLE_ART]])."),
  ("Type", "F", 50, 0, True, "ARTICLE.TYPE_ART", "A", "A = acheté, F = fabriqué, S = service."),
  ("Unité", "PCE", 70, 1, True, "ARTICLE.CODE_UNITE", "PCE", "Unité de stock et de vente ([[param:UNITE]])."),
  ("Code TVA", "N", 50, 1, True, "ARTICLE.CODE_TVA", "N", "Taux de TVA appliqué en vente ([[param:PARAM_TVA]])."),
  ("Fournisseur principal", "FOU0007", 120, 1, False, "ARTICLE.CODE_FOU", "", "Proposé par défaut dans les commandes fournisseurs."),
  ("Prix de revient", "14,20", 100, 1, False, "ARTICLE.PRIX_REVIENT", "0", "Recalculé par [[prog:PRDP010]] pour les articles fabriqués."),
  ("Géré par lot", "Oui", 60, 1, False, "ARTICLE.GERE_LOT", "Non", "Oblige à saisir un lot à chaque entrée et sortie de stock.")],
 {"ve": ["STK_GESTION_LOT_FEFO"], "param": ["FAMILLE_ART", "UNITE", "PARAM_TVA"],
  "tables": [{"table": "ARTICLE", "usage": "ecriture"}, {"table": "TARIF_VENTE", "usage": "lecture"}, {"table": "NOMENCLATURE", "usage": "lecture"}, {"table": "FOURNISSEUR", "usage": "lecture"}]})

menu_with_shot("Consultation du stock", "STK010", "Module Stock", "Stock disponible par dépôt, emplacement et lot",
 "## Accès\nStock > Consultation du stock\n\n## Rôle\nVoir le stock d'un article : quantité physique, quantité réservée par les commandes, et disponible.\n\n**Disponible = Quantité − Réservé.**\n\n"
 "> [!TIP] Double-cliquez sur une ligne pour voir les [[menu:STK020|mouvements]] de ce lot.",
 [("Article", "ART-1001", 140, 0, True, "STOCK.CODE_ART", "", "Article à consulter. F2 pour rechercher."),
  ("Dépôt", "LYO", 80, 1, False, "STOCK.CODE_DEPOT", "Tous", "Limiter à un dépôt. Vide = tous les dépôts.")],
 {"tables": [{"table": "STOCK", "usage": "lecture"}, {"table": "DEPOT", "usage": "lecture"}, {"table": "EMPLACEMENT", "usage": "lecture"}, {"table": "LOT", "usage": "lecture"}]},
 grid=(["Dépôt", "Emplacement", "Lot", "Quantité", "Réservé", "Disponible"], [["LYO", "A-01-2", "L2611-08", "12 000", "1 500", "10 500"], ["LYO", "A-01-3", "L2612-02", "8 000", "0", "8 000"], ["PAR", "C-04-1", "L2611-08", "3 200", "500", "2 700"]],
       "Une ligne par dépôt / emplacement / lot ([[table:STOCK]])."),
 buttons=("F2 Rechercher", "F5 Actualiser", "Échap Quitter"))

menu_with_shot("Mouvements de stock manuels", "STK020", "Module Stock", "Entrées, sorties et transferts saisis à la main",
 "## Accès\nStock > Mouvements > Saisie manuelle\n\n## Rôle\nCorriger le stock (casse, inventaire, transfert entre dépôts). Chaque saisie crée un mouvement d'origine *MAN* via [[prog:STKP010]].\n\n"
 "> [!DANGER] Une sortie qui rend le stock négatif est refusée, sauf si [[ve:STK_AUTORISE_NEGATIF]] vaut O.",
 [("Type de mouvement", "S - Sortie", 160, 0, True, "MOUVEMENT_STOCK.TYPE_MVT", "E", "E = entrée, S = sortie, T = transfert, I = inventaire."),
  ("Article", "ART-2040", 140, 0, True, "MOUVEMENT_STOCK.CODE_ART", "", "F2 pour rechercher."),
  ("Quantité", "12", 100, 0, True, "MOUVEMENT_STOCK.QTE", "", "Toujours positive : le sens vient du type de mouvement."),
  ("Dépôt", "LYO", 80, 1, True, "MOUVEMENT_STOCK.CODE_DEPOT", "Dépôt par défaut", "Proposé selon [[ve:VTE_DEPOT_DEFAUT]]."),
  ("N° de lot", "L2611-08", 140, 1, False, "MOUVEMENT_STOCK.NUM_LOT", "", "Obligatoire si l'article est géré par lot."),
  ("Motif", "Casse en préparation", 240, 1, False, "", "", "Texte libre, conservé dans l'historique.")],
 {"ve": ["STK_AUTORISE_NEGATIF", "VTE_DEPOT_DEFAUT", "STK_GESTION_LOT_FEFO"], "programs": ["STKP010"],
  "tables": [{"table": "MOUVEMENT_STOCK", "usage": "ecriture"}, {"table": "STOCK", "usage": "maj"}, {"table": "LOT", "usage": "lecture"}]})

# ---------------- Menus sans capture ----------------
def menu(title, code, parent, summary, md, fields, uses):
    page(title=title, type="menu", code=code, parent=parent, summary=summary, markdown=md,
         fields=[{"name": a, "column": b, "mandatory": c, "default": d, "description": e} for a, b, c, d, e in fields], uses=uses)
menu("Préparation des livraisons", "VTE030", "Module Ventes", "Génération des bons de livraison à partir des commandes",
 "## Accès\nVentes > Livraisons > Préparation\n\n## Rôle\nSélectionner les commandes à livrer et générer les bons de livraison avec [[prog:VTEP020]].\n\n> [!INFO] Les lots sont proposés selon la règle de [[ve:STK_GESTION_LOT_FEFO]].",
 [("Date de livraison jusqu'au", "COMMANDE.DATE_LIVR_PREVUE", True, "Date du jour", "Sélectionne les commandes dont la livraison est prévue avant cette date."),
  ("Dépôt", "BON_LIVRAISON.CODE_DEPOT", True, "Dépôt par défaut", "Dépôt d'expédition."),
  ("Transporteur", "BON_LIVRAISON.TRANSPORTEUR", False, "", "Imprimé sur le BL.")],
 {"ve": ["STK_GESTION_LOT_FEFO", "VTE_DEPOT_DEFAUT"], "programs": ["VTEP020"], "tables": [{"table": "COMMANDE", "usage": "lecture"}, {"table": "BON_LIVRAISON", "usage": "ecriture"}, {"table": "LIGNE_BL", "usage": "ecriture"}]})
menu("Facturation", "VTE040", "Module Ventes", "Facturation des bons de livraison",
 "## Accès\nVentes > Facturation > Facturer les livraisons\n\n## Rôle\nRegroupe les BL non facturés par client et lance [[prog:VTEP030]].\n\n> [!WARNING] Une facture émise ne se modifie pas : faire un avoir.",
 [("Période jusqu'au", "BON_LIVRAISON.DATE_BL", True, "Fin du mois précédent", "BL pris en compte jusqu'à cette date."),
  ("Client", "FACTURE.CODE_CLI", False, "Tous", "Limiter à un client."),
  ("Simulation", "", False, "Oui", "Si Oui, affiche les factures sans les créer.")],
 {"param": ["PARAM_MODE_REGL", "PARAM_TVA"], "programs": ["VTEP030"], "tables": [{"table": "BON_LIVRAISON", "usage": "lecture"}, {"table": "FACTURE", "usage": "ecriture"}, {"table": "LIGNE_FACT", "usage": "ecriture"}]})
menu("Commandes fournisseurs", "ACH010", "Module Achats", "Saisie des commandes d'achat",
 "## Accès\nAchats > Commandes fournisseurs\n\n## Rôle\nCommander auprès d'un fournisseur. La date prévue de chaque ligne alimente le stock prévisionnel.",
 [("Fournisseur", "CDE_FOURN.CODE_FOU", True, "", "F2 pour rechercher."), ("Date", "CDE_FOURN.DATE_CDE", True, "Date du jour", ""), ("Dépôt de réception", "CDE_FOURN.CODE_DEPOT", True, "Dépôt par défaut", "")],
 {"param": ["PARAM_DEVISE"], "tables": [{"table": "CDE_FOURN", "usage": "ecriture"}, {"table": "LIGNE_CDE_FOURN", "usage": "ecriture"}, {"table": "FOURNISSEUR", "usage": "lecture"}]})
menu("Réceptions fournisseurs", "ACH020", "Module Achats", "Saisie des réceptions de marchandises",
 "## Accès\nAchats > Réceptions\n\n## Rôle\nEnregistrer ce qui a été reçu. Valider lance [[prog:ACHP010]] qui entre la marchandise en stock.\n\n> [!INFO] Un écart de quantité au-delà de [[ve:ACH_TOLERANCE_RECEP]] demande une confirmation.",
 [("N° commande fournisseur", "RECEPTION.NUM_CDEF", True, "", ""), ("Quantité reçue", "RECEPTION.QTE_RECUE", True, "Quantité restant à recevoir", ""), ("N° de lot", "RECEPTION.NUM_LOT", False, "", "Lot fournisseur, si l'article est géré par lot.")],
 {"ve": ["ACH_TOLERANCE_RECEP"], "programs": ["ACHP010"], "tables": [{"table": "RECEPTION", "usage": "ecriture"}, {"table": "LIGNE_CDE_FOURN", "usage": "maj"}]})
menu("Ordres de fabrication", "PRD010", "Module Production", "Création et suivi des OF",
 "## Accès\nProduction > Ordres de fabrication\n\n## Rôle\nLancer la fabrication d'un article de type F. Les composants viennent de la [[table:NOMENCLATURE]]. La déclaration de production passe par [[prog:PRDP010]].",
 [("Article à fabriquer", "ORDRE_FAB.CODE_ART", True, "", "Article de type F uniquement."), ("Quantité à faire", "ORDRE_FAB.QTE_A_FAIRE", True, "", ""), ("Commande liée", "ORDRE_FAB.NUM_CDE", False, "", "Pour fabriquer à la commande.")],
 {"ve": ["PRD_DEPOT_PRODUCTION"], "programs": ["PRDP010"], "tables": [{"table": "ORDRE_FAB", "usage": "ecriture"}, {"table": "NOMENCLATURE", "usage": "lecture"}]})
menu("Saisie des règlements", "CPT010", "Module Comptabilité", "Encaissement des factures clients",
 "## Accès\nComptabilité > Règlements clients\n\n## Rôle\nEnregistrer un paiement et le lettrer avec la facture.",
 [("Client", "REGLEMENT.CODE_CLI", True, "", ""), ("Facture", "REGLEMENT.NUM_FACT", False, "", "Vide = acompte non affecté."), ("Montant", "REGLEMENT.MONTANT", True, "Reste dû", ""), ("Mode", "REGLEMENT.CODE_REGL", True, "Mode du client", "")],
 {"param": ["PARAM_MODE_REGL"], "programs": ["CPTP010"], "tables": [{"table": "REGLEMENT", "usage": "ecriture"}, {"table": "ECRITURE", "usage": "maj"}]})

# ---------------- Programmes ----------------
def prog(code, title, parent, summary, objet, decl, steps, rules, errors, uses):
    md = f"## Objet\n{objet}\n\n## Déclenchement\n{decl}\n\n## Traitement\n" + "\n".join(f"{i+1}. {s}" for i, s in enumerate(steps))
    md += "\n\n## Règles de gestion\n" + "\n".join(f"- {r}" for r in rules)
    if errors: md += "\n\n## Messages d'erreur\n" + T(("Message", "Cause", "Solution"), *errors)
    page(title=title, type="prog", code=code, parent=parent, summary=summary, markdown=md, uses=uses)
prog("VTEP005", "Transformation devis en commande", "menu:VTE020", "Crée une commande à partir d'un devis accepté",
 "Recopier un devis en commande sans ressaisie.", "Bouton F8 dans [[menu:VTE020]].",
 ["Contrôle que le devis est au statut *Accepté* et encore valide.", "Création de l'en-tête [[table:COMMANDE]] avec le lien [[table:COMMANDE.NUM_DEVIS]].", "Recopie des lignes de [[table:LIGNE_DEVIS]] vers [[table:LIGNE_CDE]].", "Passage du devis au statut *Transformé*."],
 ["Les prix du devis sont conservés, même si le tarif a changé.", "Un devis ne peut être transformé qu'une fois."],
 [("Devis expiré", "Date de validité dépassée", "Prolonger le devis ou en faire un nouveau")],
 {"ve": ["VTE_DUREE_VALIDITE_DEVIS"], "tables": [{"table": "DEVIS", "usage": "maj"}, {"table": "LIGNE_DEVIS", "usage": "lecture"}, {"table": "COMMANDE", "usage": "ecriture"}, {"table": "LIGNE_CDE", "usage": "ecriture"}]})
prog("VTEP010", "Validation de commande", "menu:VTE010", "Contrôles et réservation de stock à la validation d'une commande",
 "Vérifier qu'une commande peut être acceptée, puis réserver le stock.", "Touche F10 dans [[menu:VTE010]].",
 ["Calcul de l'encours du client (factures non réglées + commandes non facturées).", "Comparaison avec [[table:CLIENT.ENCOURS_MAX]] selon [[ve:VTE_CTRL_ENCOURS]].", "Réservation du stock dans [[table:STOCK.QTE_RESERVEE]], dépôt donné par [[ve:VTE_DEPOT_DEFAUT]].", "Attribution du numéro et passage au statut *Validée*."],
 ["Un client bloqué est toujours refusé, quelle que soit la VE.", "La réservation ne crée pas de mouvement de stock."],
 [("Encours dépassé", "Encours + commande > encours maximum", "Faire valider par la comptabilité ou augmenter l'encours"), ("Client bloqué", "Case Bloqué cochée", "Voir la [[menu:CLI010|fiche client]]")],
 {"ve": ["VTE_CTRL_ENCOURS", "VTE_DEPOT_DEFAUT"], "tables": [{"table": "COMMANDE", "usage": "maj"}, {"table": "CLIENT", "usage": "lecture"}, {"table": "FACTURE", "usage": "lecture"}, {"table": "STOCK", "usage": "maj"}]})
prog("VTEP020", "Génération des bons de livraison", "menu:VTE030", "Crée les BL et sort le stock",
 "Transformer les commandes à livrer en bons de livraison.", "Menu [[menu:VTE030]].",
 ["Sélection des lignes de commande non livrées.", "Choix des lots selon [[ve:STK_GESTION_LOT_FEFO]].", "Création de [[table:BON_LIVRAISON]] et [[table:LIGNE_BL]].", "Appel de [[prog:STKP010]] pour chaque ligne (sortie de stock, origine *BL*)."],
 ["Une commande peut être livrée en plusieurs fois.", "La réservation est levée au fur et à mesure."], [],
 {"ve": ["STK_GESTION_LOT_FEFO"], "programs": ["STKP010"], "tables": [{"table": "LIGNE_CDE", "usage": "lecture"}, {"table": "BON_LIVRAISON", "usage": "ecriture"}, {"table": "LIGNE_BL", "usage": "ecriture"}]})
prog("VTEP030", "Facturation automatique", "menu:VTE040", "Regroupe les BL et crée les factures",
 "Créer les factures clients à partir des BL non facturés.", "Menu [[menu:VTE040]], ou planification chaque fin de mois.",
 ["Regroupement des BL par client.", "Calcul HT, TVA ([[param:PARAM_TVA]]) et TTC.", "Calcul de l'échéance avec [[param:PARAM_MODE_REGL]].", "Création de [[table:FACTURE]] et [[table:LIGNE_FACT]]."],
 ["Une facture par client et par période.", "Un avoir est une facture avec [[table:FACTURE.AVOIR]] = 1."], [],
 {"param": ["PARAM_TVA", "PARAM_MODE_REGL"], "programs": ["CPTP010"], "tables": [{"table": "BON_LIVRAISON", "usage": "lecture"}, {"table": "FACTURE", "usage": "ecriture"}, {"table": "LIGNE_FACT", "usage": "ecriture"}]})
prog("STKP010", "Mise à jour du stock", "Module Stock", "Programme central : tout mouvement de stock passe par lui",
 "Enregistrer un mouvement et mettre à jour les quantités.", "Appelé par [[prog:VTEP020]], [[prog:ACHP010]], [[prog:PRDP010]] et [[menu:STK020]].",
 ["Contrôle du lot si l'article est géré par lot.", "Contrôle du stock négatif selon [[ve:STK_AUTORISE_NEGATIF]].", "Écriture de [[table:MOUVEMENT_STOCK]] avec l'origine (BL, RECEP, OF, MAN).", "Mise à jour de [[table:STOCK.QTE]]."],
 ["Le mouvement est la trace : le stock se recalcule toujours à partir des mouvements."],
 [("Stock insuffisant", "La sortie rend le stock négatif", "Vérifier le lot / dépôt, ou faire une entrée d'inventaire")],
 {"ve": ["STK_AUTORISE_NEGATIF", "STK_GESTION_LOT_FEFO"], "tables": [{"table": "MOUVEMENT_STOCK", "usage": "ecriture"}, {"table": "STOCK", "usage": "maj"}, {"table": "LOT", "usage": "ecriture"}]})
prog("ACHP010", "Intégration des réceptions", "menu:ACH020", "Entre en stock les quantités reçues",
 "Mettre en stock une réception fournisseur.", "Validation dans [[menu:ACH020]].",
 ["Contrôle de l'écart avec la quantité commandée ([[ve:ACH_TOLERANCE_RECEP]]).", "Création du lot si besoin ([[table:LOT]]).", "Appel de [[prog:STKP010]] (entrée, origine *RECEP*).", "Solde de la ligne de commande si tout est reçu."],
 ["Une réception partielle laisse la ligne ouverte."], [],
 {"ve": ["ACH_TOLERANCE_RECEP"], "programs": ["STKP010"], "tables": [{"table": "RECEPTION", "usage": "lecture"}, {"table": "LIGNE_CDE_FOURN", "usage": "maj"}, {"table": "LOT", "usage": "ecriture"}]})
prog("PRDP010", "Déclaration de production", "menu:PRD010", "Consomme les composants et entre le produit fini",
 "Enregistrer la production réalisée sur un OF.", "Menu [[menu:PRD010]], bouton Déclarer.",
 ["Sortie des composants de la [[table:NOMENCLATURE]] via [[prog:STKP010]].", "Entrée du produit fini dans le dépôt [[ve:PRD_DEPOT_PRODUCTION]].", "Mise à jour de [[table:ORDRE_FAB.QTE_FAITE]].", "Recalcul de [[table:ARTICLE.PRIX_REVIENT]]."], ["L'OF est soldé quand la quantité faite atteint la quantité à faire."], [],
 {"ve": ["PRD_DEPOT_PRODUCTION"], "programs": ["STKP010"], "tables": [{"table": "ORDRE_FAB", "usage": "maj"}, {"table": "NOMENCLATURE", "usage": "lecture"}, {"table": "ARTICLE", "usage": "maj"}]})
prog("CPTP010", "Transfert comptable des factures", "Module Comptabilité", "Génère les écritures comptables des factures",
 "Passer les factures de vente en comptabilité.", "Planifié chaque nuit, ou à la demande.",
 ["Sélection des factures non transférées.", "Comptes de vente selon la famille d'article ([[param:FAMILLE_ART]]).", "Comptes de TVA selon [[param:PARAM_TVA]] ([[table:PARAM_TVA.CPT_TVA]]).", "Écriture dans [[table:ECRITURE]], journal [[ve:CPT_JOURNAL_VENTES]]."],
 ["Une facture n'est transférée qu'une fois.", "Débit = crédit pour chaque facture, sinon rejet."],
 [("Écriture déséquilibrée", "Compte manquant sur une famille ou un code TVA", "Compléter [[param:FAMILLE_ART]] ou [[param:PARAM_TVA]]")],
 {"ve": ["CPT_JOURNAL_VENTES"], "param": ["FAMILLE_ART", "PARAM_TVA"], "tables": [{"table": "FACTURE", "usage": "lecture"}, {"table": "ECRITURE", "usage": "ecriture"}]})

# ---------------- VE ----------------
def ve(code, title, desc, values, default, danger, progs):
    md = f"## Description\n{desc}\n\n## Valeurs possibles\n" + T(("Valeur", "Effet"), *values) + f"\n\n## Valeur par défaut\n`{default}`\n\n> [!DANGER] {danger}"
    page(title=title, type="ve", code=code, parent="Variables d'environnement", summary=desc.split(".")[0], markdown=md, uses={"programs": progs})
page(title="Variables d'environnement", type="libre", code="", parent="Guide SilverCS", summary="Réglages globaux qui changent le comportement des programmes", markdown="## Principe\nUne VE est un réglage global de SilverCS. Chaque page de VE liste les programmes qui la lisent.\n\n> [!WARNING] Une modification de VE s'applique immédiatement à tous les utilisateurs.")
ve("VTE_CTRL_ENCOURS", "Contrôle de l'encours client", "Définit ce qui se passe quand une commande fait dépasser l'encours maximum du client.", [("N", "Aucun contrôle"), ("A", "Avertissement, la validation reste possible"), ("B", "Blocage : la commande reste en attente")], "A", "Passer à N supprime toute protection contre les impayés.", ["VTEP010"])
ve("VTE_DEPOT_DEFAUT", "Dépôt par défaut des ventes", "Dépôt proposé pour réserver et livrer quand la commande n'en précise pas.", [("Code dépôt", "Ex. LYO, PAR")], "LYO", "Un code dépôt inexistant bloque toutes les validations de commande.", ["VTEP010", "VTEP020"])
ve("VTE_DUREE_VALIDITE_DEVIS", "Durée de validité des devis", "Nombre de jours ajoutés à la date du devis pour calculer sa date de validité.", [("Nombre", "Durée en jours")], "30", "Une valeur à 0 rend tous les nouveaux devis immédiatement expirés.", ["VTEP005"])
ve("STK_AUTORISE_NEGATIF", "Autoriser le stock négatif", "Autorise ou non une sortie de stock supérieure à la quantité présente.", [("O", "Autorisé (le stock passe en négatif)"), ("N", "Refusé")], "N", "Autoriser le négatif fausse la valorisation du stock et l'inventaire.", ["STKP010"])
ve("STK_GESTION_LOT_FEFO", "Règle de choix des lots", "Ordre dans lequel les lots sont proposés en sortie de stock.", [("FIFO", "Premier entré, premier sorti"), ("FEFO", "Premier périmé, premier sorti (date de péremption)")], "FEFO", "Changer de règle modifie les lots proposés sur les livraisons en cours de préparation.", ["VTEP020", "STKP010"])
ve("ACH_TOLERANCE_RECEP", "Tolérance de réception", "Écart accepté sans confirmation entre quantité commandée et reçue, en %.", [("Nombre", "Pourcentage")], "5", "Une tolérance trop large masque les erreurs de livraison fournisseur.", ["ACHP010"])
ve("PRD_DEPOT_PRODUCTION", "Dépôt de production", "Dépôt où entrent les produits finis déclarés.", [("Code dépôt", "Ex. LYO")], "LYO", "Un dépôt inexistant fait échouer toutes les déclarations de production.", ["PRDP010"])
ve("CPT_JOURNAL_VENTES", "Journal des ventes", "Code du journal comptable utilisé pour les factures.", [("Code journal", "Ex. VT")], "VT", "Changer de journal en cours d'exercice complique les rapprochements.", ["CPTP010"])

# ---------------- Tables de paramétrage ----------------
def param(code, title, role, acces, values, rules):
    md = f"## Rôle\n{role}\n\n## Accès\n{acces}\n\n## Valeurs paramétrées\n" + T(*values) + "\n\n## Règles\n" + "\n".join(f"- {r}" for r in rules)
    page(title=title, type="param", code=code, parent="Tables de paramétrage", summary=role.split(".")[0], markdown=md, uses={"tables": [{"table": code, "usage": "lecture"}]})
page(title="Tables de paramétrage", type="libre", code="", parent="Fichiers de base", summary="Codes de référence utilisés partout dans l'ERP", markdown="## Principe\nCes tables contiennent des codes courts (TVA, pays, devises…) repris dans les fiches et les pièces.\n\n> [!WARNING] Ne supprimez jamais un code déjà utilisé : désactivez-le.")
param("PARAM_TVA", "Régimes de TVA", "Taux de TVA et compte comptable associé.", "Paramétrage > Comptabilité > TVA", [("Code", "Libellé", "Taux", "Compte"), ("N", "Normal", "20 %", "445710"), ("R", "Réduit", "5,5 %", "445711"), ("I", "Intermédiaire", "10 %", "445712"), ("E", "Exonéré / export", "0 %", "")], ["Le compte est obligatoire sauf pour un taux à 0.", "Utilisé par [[prog:VTEP030]] et [[prog:CPTP010]]."])
param("PARAM_PAYS", "Pays", "Liste des pays, avec l'appartenance à l'Union européenne.", "Paramétrage > Général > Pays", [("Code", "Libellé", "CEE"), ("FR", "France", "Oui"), ("BE", "Belgique", "Oui"), ("CH", "Suisse", "Non")], ["Code ISO à 2 lettres."])
param("PARAM_DEVISE", "Devises", "Devises de facturation et taux de conversion vers l'euro.", "Paramétrage > Général > Devises", [("Code", "Libellé", "Taux"), ("EUR", "Euro", "1"), ("USD", "Dollar US", "0,92"), ("CHF", "Franc suisse", "1,04")], ["Le taux est mis à jour chaque début de mois."])
param("PARAM_MODE_REGL", "Modes de règlement", "Conditions de paiement : nombre de jours et fin de mois.", "Paramétrage > Comptabilité > Modes de règlement", [("Code", "Libellé", "Jours", "Fin de mois"), ("VIR30", "Virement 30 jours", "30", "Non"), ("VIR30FM", "Virement 30 jours fin de mois", "30", "Oui"), ("CB", "Carte bancaire", "0", "Non")], ["Échéance = date facture + jours, puis fin de mois si coché."])
param("UNITE", "Unités", "Unités de stock et de vente, avec le nombre de décimales autorisées.", "Paramétrage > Articles > Unités", [("Code", "Libellé", "Décimales"), ("PCE", "Pièce", "0"), ("KG", "Kilogramme", "3"), ("M", "Mètre", "2")], ["Une unité à 0 décimale refuse les quantités non entières."])
param("FAMILLE_ART", "Familles d'articles", "Regroupement des articles et comptes de vente / achat.", "Paramétrage > Articles > Familles", [("Code", "Libellé", "Compte vente", "Compte achat"), ("FIX", "Fixations", "707100", "607100"), ("QUI", "Quincaillerie", "707200", "607200")], ["Les comptes sont repris par [[prog:CPTP010]]."])

# ---------------- Procédures ----------------
def proc(code, title, obj, pre, steps, ctrl, uses):
    md = f"## Objectif\n{obj}\n\n## Prérequis\n" + "\n".join(f"- {p}" for p in pre) + "\n\n## Étapes\n" + "\n".join(f"{i+1}. {s}" for i, s in enumerate(steps)) + "\n\n## Contrôles\n" + "\n".join(f"- {c}" for c in ctrl)
    page(title=title, type="procedure", code=code, parent="Modes opératoires", summary=obj, markdown=md, uses=uses)
page(title="Modes opératoires", type="libre", code="", parent="Guide SilverCS", summary="Procédures pas à pas pour les opérations courantes", markdown="## Principe\nChaque procédure enchaîne plusieurs menus pour réaliser une opération métier complète.")
proc("PROC_CDE", "Traiter une commande de bout en bout", "Du devis à l'encaissement.", ["Client créé et non bloqué", "Articles et tarifs à jour"],
 ["Saisir le devis dans [[menu:VTE020]].", "Quand le client accepte, transformer en commande (F8).", "Contrôler la commande dans [[menu:VTE010]] et la valider (F10).", "Préparer la livraison dans [[menu:VTE030]].", "Facturer dans [[menu:VTE040]].", "Enregistrer le paiement dans [[menu:CPT010]]."],
 ["La commande passe au statut *Livrée* puis *Facturée*.", "Le stock a baissé (voir [[menu:STK010]])."],
 {"menus": ["VTE020", "VTE010", "VTE030", "VTE040", "CPT010"]})
proc("PROC_CLI", "Créer un nouveau client", "Ouvrir un compte client prêt à commander.", ["SIRET et coordonnées bancaires du client"],
 ["Ouvrir [[menu:CLI010]] et appuyer sur F3 (nouveau).", "Saisir la raison sociale, le SIRET et le pays.", "Choisir le mode de règlement et l'encours maximum avec la comptabilité.", "Ajouter au moins un contact (F6) et une adresse de livraison (F7).", "Enregistrer (F10)."],
 ["Le client apparaît dans la recherche F2 de [[menu:VTE010]]."], {"menus": ["CLI010"], "param": ["PARAM_MODE_REGL"]})
proc("PROC_RECEP", "Réceptionner une commande fournisseur", "Mettre en stock une livraison fournisseur.", ["Commande fournisseur saisie dans [[menu:ACH010]]"],
 ["Ouvrir [[menu:ACH020]].", "Saisir le n° de commande fournisseur.", "Pour chaque ligne, saisir la quantité reçue et le lot.", "Valider : le stock est mis à jour."],
 ["Vérifier le stock dans [[menu:STK010]]."], {"menus": ["ACH010", "ACH020", "STK010"], "programs": ["ACHP010"]})
proc("PROC_INV", "Corriger un écart d'inventaire", "Aligner le stock informatique sur le stock physique.", ["Comptage physique réalisé"],
 ["Consulter le stock de l'article dans [[menu:STK010]].", "Calculer l'écart avec le comptage.", "Saisir un mouvement de type *I* dans [[menu:STK020]] avec le motif « Inventaire »."],
 ["Le disponible correspond au comptage."], {"menus": ["STK010", "STK020"]})

json.dump({"format": "silverdoc-pages/1", "space": "SilverCS (démo)", "pages": P}, open(sys.argv[1], "w"), ensure_ascii=False, indent=1)
print(len(P), "pages")
