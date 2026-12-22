// Données d'exemple, entièrement fictives, saisies à la première ouverture par les mêmes demandes que l'interface.
export function fill(p, texts) {
  const te = new TextEncoder(), td = new TextDecoder();
  const call = (user) => (method, url, json) => {
    const r = p.ask({ method, url, headers: { "content-type": "application/json", "x-silverdoc-user": encodeURIComponent(user) }, body: json === undefined ? undefined : te.encode(typeof json === "string" ? json : JSON.stringify(json)) });
    if (r.status >= 400) throw new Error(`${method} ${url} : ${td.decode(r.body)}`);
    return (r.headers.find(([k]) => k === "content-type")?.[1] || "").includes("json") ? JSON.parse(td.decode(r.body)) : r.body;
  };
  const camille = call("Camille Durand"), sam = call("Sam Petit");
  const teams = "/Exemple Industrie";
  for (const d of ["Migration ERP Atelier Nord - Documents", "Équipe Logistique - Documents", "Équipe Finance - Documents"]) p.disk.put(`${teams}/${d}`);
  camille("POST", "/api/import/pages", texts.pages);
  camille("POST", "/api/dbs/import", texts.schema);
  const base = camille("GET", "/api/dbs")[0].id;

  const project = camille("POST", "/api/spaces", { name: "Migration ERP Atelier Nord", color: "#00863d", process_tree: true, meta: { type: "projet", site: "Atelier Nord", nature: "Silver", root: `${teams}/Migration ERP Atelier Nord - Documents` } }).id;
  const tree = camille("GET", `/api/spaces/${project}/tree`), models = camille("GET", "/api/files/models");
  const folder = (t) => tree.find((x) => x.title === t)?.id ?? null, model = (t) => models.find((x) => x.title === t);
  const doc = (who, title, m, dir, fiche) => { const x = model(m); return who("POST", "/api/files/new", { space_id: project, parent_id: folder(dir || x?.dossier_cible), model_id: x?.id ?? null, title, doc: { classification: "C1", valideur: "Alex Bernard", ...fiche } }).id; };
  const cdc = doc(camille, "Cahier des charges facturation", "Cahier des charges", "", { statut: "Validé" });
  camille("POST", `/api/pages/${cdc}/version`, { version: "1.1", description: "Périmètre étendu aux avoirs", pages: "4, 5" });
  doc(sam, "Compte-rendu du comité de lancement", "Compte-rendu de réunion", "", { statut: "Diffusé" });
  doc(sam, "Spécification des bons de livraison", "Spécification fonctionnelle", "", { statut: "En relecture" });
  doc(camille, "Cahier de recette ventes", "Cahier de recette", "", { statut: "Brouillon" });
  // Un fichier « déposé dans Teams par un collègue » : SilverDoc le découvre en ouvrant le projet
  const dir = [...p.disk.all()].find(([x, d]) => !d && x.startsWith("Exemple Industrie/Migration") && x.endsWith("Copil"))?.[0];
  if (dir) p.disk.put(`${dir}/Liste des tables ERP.xlsx`, camille("GET", `/api/export/db/${base}/xlsx`));
}
