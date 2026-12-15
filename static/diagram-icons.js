// Icônes des schémas (orientées ERP), dessinées au trait dans un carré 24×24.
// [id, libellé, catégorie, tracé SVG, mots-clés de recherche]
export const ICON_CATS = [
  ["erp", "SilverCS / ERP"],
  ["data", "Données & échanges"],
  ["metier", "Métier"],
  ["people", "Personnes & sécurité"],
  ["flow", "Flux & états"],
];

export const ICONS = [
  // --- SilverCS / ERP ---
  ["prog", "Programme", "erp", `<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 8h18M10 12l-2 2 2 2M14 12l2 2-2 2"/>`, "programme code wd"],
  ["ecran", "Écran", "erp", `<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>`, "fenetre ecran ihm"],
  ["fenetre", "Fenêtre", "erp", `<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 8h18M6 6h.01M8.5 6h.01M7 12h5M7 15h10"/>`, "fenetre formulaire onglet"],
  ["menu", "Menu", "erp", `<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M7 9h10M7 13h10M7 17h6"/>`, "menu navigation"],
  ["onglet", "Onglet", "erp", `<path d="M3 20V8h5V5h6v3h7v12z"/><path d="M8 8h6"/>`, "onglet page sous-page"],
  ["batch", "Batch", "erp", `<rect x="3" y="3" width="13" height="5" rx="1"/><rect x="3" y="10" width="13" height="5" rx="1"/><rect x="3" y="17" width="13" height="4" rx="1"/><path d="M19.5 5v14M17.5 17l2 2 2-2"/>`, "batch traitement lot nuit job"],
  ["planif", "Tâche planifiée", "erp", `<circle cx="12" cy="13" r="8"/><path d="M12 9v4l3 2M9 2h6"/>`, "planification cron tache horaire"],
  ["ve", "VE (variable)", "erp", `<path d="M8 4c-2 0-3 1-3 3v2c0 1-1 2-2 3 1 1 2 2 2 3v2c0 2 1 3 3 3M16 4c2 0 3 1 3 3v2c0 1 1 2 2 3-1 1-2 2-2 3v2c0 2-1 3-3 3"/><path d="M10 10l4 4M14 10l-4 4"/>`, "variable environnement ve"],
  ["param", "Paramètre", "erp", `<path d="M4 6h9M17 6h3M4 12h3M11 12h9M4 18h11M19 18h1"/><circle cx="15" cy="6" r="2"/><circle cx="9" cy="12" r="2"/><circle cx="17" cy="18" r="2"/>`, "parametre reglage option"],
  ["table", "Table", "erp", `<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9h18M3 14h18M9 9v11"/>`, "table bdd sql"],
  ["champ", "Champ", "erp", `<rect x="3" y="8" width="18" height="8" rx="2"/><path d="M7 10v4"/>`, "champ zone saisie colonne"],
  ["bdd", "Base de données", "erp", `<ellipse cx="12" cy="5" rx="8" ry="3"/><path d="M4 5v14c0 1.7 3.6 3 8 3s8-1.3 8-3V5"/><path d="M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3"/>`, "base donnees sql serveur"],
  ["sql", "Requête", "erp", `<ellipse cx="10" cy="5" rx="7" ry="2.5"/><path d="M3 5v10c0 1.4 3.1 2.5 7 2.5M17 5v4"/><circle cx="17" cy="15" r="3"/><path d="M19.2 17.2L22 20"/>`, "requete sql select vue"],
  ["procedure", "Procédure", "erp", `<rect x="5" y="4" width="14" height="17" rx="2"/><path d="M9 4V3h6v1M9 10h6M9 14h6M9 18h4"/>`, "procedure mode operatoire"],
  ["etiquette", "Étiquette", "erp", `<path d="M3 12V4a1 1 0 0 1 1-1h8l9 9-9 9z"/><circle cx="7.5" cy="7.5" r="1.5"/>`, "etiquette label impression"],
  ["codebarre", "Code-barres", "erp", `<path d="M3 7V4h3M21 7V4h-3M3 17v3h3M21 17v3h-3M7 8v8M10 8v8M12 8v8M15 8v8M17 8v8"/>`, "code barre scan ean datamatrix"],
  ["imprimante", "Imprimante", "erp", `<path d="M6 9V3h12v6"/><rect x="3" y="9" width="18" height="8" rx="2"/><rect x="7" y="14" width="10" height="7"/>`, "impression imprimante"],
  ["etat", "État / édition", "erp", `<path d="M6 2h9l5 5v15H6z"/><path d="M15 2v5h5M9 18v-3M12 18v-6M15 18v-4"/>`, "etat edition rapport report"],
  ["journal", "Journal / log", "erp", `<rect x="4" y="3" width="16" height="18" rx="2"/><path d="M8 8h.01M11 8h5M8 12h.01M11 12h5M8 16h.01M11 16h5"/>`, "journal log trace historique"],
  ["script", "Script / code", "erp", `<path d="M8 7l-5 5 5 5M16 7l5 5-5 5M14 4l-4 16"/>`, "script code developpement"],
  ["declencheur", "Déclencheur", "erp", `<path d="M13 2L4 14h7l-1 8 9-12h-7z"/>`, "declencheur trigger evenement"],
  ["module", "Module", "erp", `<rect x="3" y="3" width="8" height="8" rx="1"/><rect x="13" y="3" width="8" height="8" rx="1"/><rect x="3" y="13" width="8" height="8" rx="1"/><rect x="13" y="13" width="8" height="8" rx="1"/>`, "module domaine application"],
  ["engrenage", "Traitement", "erp", `<circle cx="12" cy="12" r="3"/><circle cx="12" cy="12" r="7"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9L7 7M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1"/>`, "traitement calcul moteur engrenage"],
  // --- Données & échanges ---
  ["fichier", "Fichier", "data", `<path d="M6 2h9l5 5v15H6z"/><path d="M15 2v5h5"/>`, "fichier document"],
  ["dossier", "Dossier", "data", `<path d="M3 6a1 1 0 0 1 1-1h5l2 2h9a1 1 0 0 1 1 1v11a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z"/>`, "dossier repertoire partage"],
  ["excel", "Excel / CSV", "data", `<path d="M6 2h9l5 5v15H6z"/><path d="M15 2v5h5M9 12h8M9 16h8M12 10v8"/>`, "excel csv tableur xlsx"],
  ["import", "Import", "data", `<path d="M12 3v12M7 10l5 5 5-5M4 17v3h16v-3"/>`, "import integration entree"],
  ["export", "Export", "data", `<path d="M12 15V3M7 8l5-5 5 5M4 17v3h16v-3"/>`, "export extraction sortie"],
  ["edi", "EDI / échange", "data", `<path d="M4 8h14M14 4l4 4-4 4M20 16H6M10 12l-4 4 4 4"/>`, "edi echange flux interface"],
  ["api", "Web service / API", "data", `<path d="M9 2v5M15 2v5M6 7h12v4a6 6 0 0 1-12 0zM12 17v5"/>`, "api web service rest soap connecteur"],
  ["email", "E-mail", "data", `<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M3 7l9 6 9-6"/>`, "mail email courriel notification"],
  ["cloud", "Cloud / FTP", "data", `<path d="M7 18a4.5 4.5 0 0 1-.5-9 6 6 0 0 1 11.5 1.5A3.5 3.5 0 0 1 17.5 18z"/>`, "cloud ftp sftp internet"],
  ["serveur", "Serveur", "data", `<rect x="3" y="3" width="18" height="7" rx="1.5"/><rect x="3" y="14" width="18" height="7" rx="1.5"/><path d="M7 6.5h.01M7 17.5h.01M11 6.5h6M11 17.5h6"/>`, "serveur machine as400"],
  ["poste", "Poste / PC", "data", `<rect x="3" y="4" width="18" height="12" rx="1.5"/><path d="M1 20h22"/>`, "poste pc ordinateur portable"],
  ["terminal", "Terminal RF", "data", `<rect x="7" y="2" width="10" height="20" rx="2"/><path d="M10 6h4M10 18h4M9.5 10h5v4h-5z"/>`, "terminal rf scanner mobile douchette"],
  ["web", "Web / navigateur", "data", `<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/>`, "web internet navigateur portail"],
  ["sync", "Synchronisation", "data", `<path d="M20 11a8 8 0 0 0-14.3-4.9L3 9M3 4v5h5M4 13a8 8 0 0 0 14.3 4.9L21 15M21 20v-5h-5"/>`, "synchro mise a jour rafraichir"],
  ["archive", "Archive", "data", `<rect x="3" y="3" width="18" height="5" rx="1"/><path d="M5 8v13h14V8M10 12h4"/>`, "archive historique purge"],
  ["filtre", "Filtre", "data", `<path d="M3 4h18l-7 8v7l-4 2v-9z"/>`, "filtre selection critere"],
  ["recherche", "Recherche", "data", `<circle cx="11" cy="11" r="7"/><path d="M16 16l5 5"/>`, "recherche loupe consultation"],
  ["lien", "Lien", "data", `<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>`, "lien url relation"],
  // --- Métier ---
  ["article", "Article / produit", "metier", `<path d="M12 2l9 5v10l-9 5-9-5V7z"/><path d="M3 7l9 5 9-5M12 12v10"/>`, "article produit reference"],
  ["colis", "Colis", "metier", `<rect x="3" y="7" width="18" height="14" rx="1"/><path d="M3 7l3-4h12l3 4M12 3v8"/>`, "colis carton emballage"],
  ["stock", "Stock / entrepôt", "metier", `<path d="M3 21V9l9-5 9 5v12"/><path d="M7 21v-8h10v8M7 17h10"/>`, "stock entrepot depot magasin"],
  ["emplacement", "Emplacement", "metier", `<path d="M12 22s7-6.5 7-12a7 7 0 0 0-14 0c0 5.5 7 12 7 12z"/><circle cx="12" cy="10" r="2.5"/>`, "emplacement adresse site lieu"],
  ["client", "Client", "metier", `<path d="M3 9l2-5h14l2 5"/><path d="M3 9a3 3 0 0 0 6 0 3 3 0 0 0 6 0 3 3 0 0 0 6 0M5 12v9h14v-9M10 21v-5h4v5"/>`, "client magasin vente"],
  ["fournisseur", "Fournisseur / usine", "metier", `<path d="M3 21V10l5 3v-3l5 3v-3l5 3V4h3v17z"/><path d="M7 17h2M12 17h2M17 17h1"/>`, "fournisseur usine production fabrication"],
  ["livraison", "Livraison / transport", "metier", `<path d="M2 6h12v10H2zM14 9h4l3 3v4h-7z"/><circle cx="6" cy="18" r="2"/><circle cx="17" cy="18" r="2"/>`, "livraison camion transport expedition"],
  ["commande", "Commande", "metier", `<circle cx="9" cy="20" r="1.5"/><circle cx="18" cy="20" r="1.5"/><path d="M2 3h3l2.5 12h12L22 7H6.2"/>`, "commande achat panier"],
  ["facture", "Facture", "metier", `<path d="M5 2h14v20l-3-2-2 2-2-2-2 2-2-2-3 2z"/><path d="M9 7h6M9 11h6M9 15h4"/>`, "facture avoir comptabilite"],
  ["paiement", "Montant / €", "metier", `<path d="M18 6.5A7 7 0 1 0 18 17.5M4 10h9M4 14h9"/>`, "paiement euro prix tarif montant"],
  ["qualite", "Qualité", "metier", `<circle cx="12" cy="9" r="6"/><path d="M8.5 14l-1.5 8 5-3 5 3-1.5-8"/>`, "qualite certification controle"],
  ["planning", "Planning", "metier", `<path d="M3 4v16h18M7 8h6M9 12h8M7 16h5"/>`, "planning gantt ordonnancement"],
  ["kpi", "Indicateur / KPI", "metier", `<path d="M3 3v18h18M7 15l4-4 3 3 5-6"/>`, "kpi indicateur statistique graphique"],
  ["calendrier", "Calendrier", "metier", `<rect x="3" y="5" width="18" height="16" rx="2"/><path d="M3 10h18M8 3v4M16 3v4"/>`, "date calendrier echeance"],
  ["horloge", "Heure / délai", "metier", `<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>`, "heure delai temps"],
  ["telephone", "Téléphone", "metier", `<path d="M5 3h4l2 5-2.5 1.5a11 11 0 0 0 6 6L16 13l5 2v4a2 2 0 0 1-2 2A16 16 0 0 1 3 5a2 2 0 0 1 2-2"/>`, "telephone appel contact"],
  // --- Personnes & sécurité ---
  ["utilisateur", "Utilisateur", "people", `<circle cx="12" cy="8" r="4"/><path d="M4 21c0-4 3.6-7 8-7s8 3 8 7"/>`, "utilisateur personne operateur"],
  ["groupe", "Groupe / service", "people", `<circle cx="9" cy="8" r="3.5"/><path d="M2 20c0-3.5 3-6 7-6s7 2.5 7 6M16 4.5a3.5 3.5 0 0 1 0 7M18 14c2.4.6 4 2.9 4 6"/>`, "groupe service equipe"],
  ["droits", "Droits / sécurité", "people", `<path d="M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z"/><path d="M9 12l2 2 4-4"/>`, "droits securite habilitation"],
  ["cle", "Clé / accès", "people", `<circle cx="8" cy="15" r="4"/><path d="M11 12l9-9M17 6l3 3M15 8l2 2"/>`, "cle acces mot de passe"],
  ["cadenas", "Verrouillé", "people", `<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>`, "verrou cadenas bloque"],
  // --- Flux & états ---
  ["debut", "Début", "flow", `<circle cx="12" cy="12" r="9"/><path d="M10 8l6 4-6 4z"/>`, "debut demarrage start lancer"],
  ["fin", "Fin", "flow", `<circle cx="12" cy="12" r="9"/><rect x="9" y="9" width="6" height="6"/>`, "fin arret stop"],
  ["ok", "Validé", "flow", `<circle cx="12" cy="12" r="9"/><path d="M8 12l3 3 5-6"/>`, "ok valide succes"],
  ["erreur", "Erreur", "flow", `<circle cx="12" cy="12" r="9"/><path d="M9 9l6 6M15 9l-6 6"/>`, "erreur echec rejet ko"],
  ["alerte", "Alerte", "flow", `<path d="M12 3l10 18H2z"/><path d="M12 10v5M12 18h.01"/>`, "alerte attention warning"],
  ["info", "Information", "flow", `<circle cx="12" cy="12" r="9"/><path d="M12 11v6M12 7.5h.01"/>`, "info information"],
  ["question", "Question", "flow", `<circle cx="12" cy="12" r="9"/><path d="M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.6.3-1 .9-1 1.6v.6M12 17.5h.01"/>`, "question aide"],
  ["attente", "Attente", "flow", `<path d="M6 2h12M6 22h12M7 2v4l5 6-5 6v4M17 2v4l-5 6 5 6v4"/>`, "attente sablier pause"],
  ["boucle", "Boucle", "flow", `<path d="M17 2l3 3-3 3M4 11V9a4 4 0 0 1 4-4h12M7 22l-3-3 3-3M20 13v2a4 4 0 0 1-4 4H4"/>`, "boucle repetition iteration"],
  ["workflow", "Workflow", "flow", `<rect x="3" y="3" width="7" height="6" rx="1"/><rect x="14" y="15" width="7" height="6" rx="1"/><path d="M6.5 9v4a2 2 0 0 0 2 2H14"/>`, "workflow processus enchainement"],
  ["idee", "Idée / astuce", "flow", `<path d="M9 18h6M10 22h4M12 2a7 7 0 0 0-4 12.7V16h8v-1.3A7 7 0 0 0 12 2z"/>`, "idee astuce conseil ampoule"],
  ["commentaire", "Commentaire", "flow", `<path d="M4 4h16v12H9l-5 4z"/>`, "commentaire note remarque"],
  ["etoile", "Important", "flow", `<path d="M12 3l2.8 5.7 6.2.9-4.5 4.4 1 6.2L12 17.3 6.5 20.2l1-6.2L3 9.6l6.2-.9z"/>`, "important favori etoile"],
];

export const iconById = (id) => ICONS.find((i) => i[0] === id);

/** Tracé de l'icône `id` dans le carré (x, y, taille), trait de couleur `color`. */
export function iconSvg(id, x, y, size, color, width = 1.8) {
  const ic = iconById(id);
  if (!ic) return "";
  const k = size / 24;
  return `<g transform="translate(${x},${y}) scale(${k})" fill="none" stroke="${color}" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round">${ic[3]}</g>`;
}
