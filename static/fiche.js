// Fiche document (cartouche des exports), versions et modèles.
import { $, $$, api, esc, h, modal, toast } from "./util.js";
import { PROCS } from "./dossiers.js";
import { CLASSES, STATUTS, statutClass } from "./projet.js";
import { route } from "./app.js";
import { openFrom } from "./etat.js";
import { cartouchePreview } from "./cdc.js";

// ---------- Fiche document (cartouche des exports) ----------

/** Cartouche d'en-tête de la page, tel que le template le définit, avec un accès direct à son réglage. */
export async function cartoucheCard(page, host, note) {
  const x = await api(`/api/doc-data?page=${page.id}`).catch(() => null);
  if (!x || !host.isConnected) return;
  const el = h(`<div class="cart-card"><div class="row"><b>Cartouche d'en-tête</b><small class="muted grow">${esc(note)}</small><button class="btn sm" data-tpl>🎨 Régler le cartouche</button></div></div>`);
  el.append(cartouchePreview(x)); host.after(el);
  $("[data-tpl]", el).onclick = () => openFrom("#/modele", { label: page.title, run: () => {} });
}

/** Bandeau résumé de la fiche, sous le titre de la page. */
export async function docStrip(page, host) {
  const r = await api(`/api/pages/${page.id}/doc`).catch(() => null);
  if (!r) return;
  const d = r.resolved, pc = PROCS.find((x) => x[0] === d.processus);
  const el = h(`<div class="doc-strip" title="Fiche document : alimente la couverture et le cartouche des exports Word / PDF">
    <span class="ds-type">${esc(d.type_doc)}</span><span class="ds-ver">V${esc(d.version)}</span><span class="ds-st ${statutClass(d.statut)}">${esc(d.statut || "Brouillon")}</span>
    <span class="ds-cls ds-${esc(d.classification)}">${esc(d.classification)}</span>
    ${pc ? `<span class="ds-proc" style="--pc:${pc[2]}">${esc(pc[1])}${d.sous_processus ? ` › ${esc(d.sous_processus)}` : ""}</span>` : ""}
    <span class="ds-val">${d.valideur ? `Validé par <b>${esc(d.valideur)}</b>` : `<i>Valideur à renseigner</i>`}</span>
    <span class="grow"></span><button class="btn sm" data-sheet>📋 Fiche document</button><button class="btn sm" data-ver>🔖 Nouvelle version</button></div>`);
  host.after(el);
  $("[data-sheet]", el).onclick = () => docSheetDialog(page, r);
  $("[data-ver]", el).onclick = () => newVersionDialog(page, d);
}

export function docSheetDialog(page, r) {
  const d = r.doc || {}, R = r.resolved;
  const f = (k, label, ph = "", list = "") => `<div><label class="lbl">${label}</label><input class="input" data-k="${k}" value="${esc(d[k] || "")}" placeholder="${esc(ph)}" ${list ? `list="${list}"` : ""}></div>`;
  const m = modal({
    title: `Fiche document — ${page.title}`, wide: true,
    body: `<p style="margin-top:0;color:var(--muted)">Ces informations remplissent la couverture, l'historique et le cartouche des exports. Un champ laissé vide prend la valeur grisée (héritée de l'espace ou du dossier).</p>
      <datalist id="dl-types">${r.types.map((t) => `<option value="${esc(t)}">`).join("")}</datalist>
      <div class="sheet-grid">
        ${f("type_doc", "Type de document", R.type_doc, "dl-types")}
        <div><label class="lbl">Statut</label><select class="input" data-k="statut">${(r.statuts || STATUTS).map((x) => `<option ${R.statut === x ? "selected" : ""}>${esc(x)}</option>`).join("")}</select></div>
        ${f("destination", "Destination (haut du cartouche)", R.destination)}
        ${f("valideur", "Validé par", "Nom du valideur")}
        <div><label class="lbl">Classification</label><select class="input" data-k="classification">${r.classifications.map((c) => `<option value="${c.code}" ${R.classification === c.code ? "selected" : ""}>${c.code} - ${esc(c.label)}</option>`).join("")}</select></div>
        ${f("nature", "Nature", R.nature)}
        ${f("sous_nature", "Sous-nature", R.sous_nature || "ex. Facturation")}
        <div><label class="lbl">Processus</label><select class="input" data-k="processus"><option value="">Automatique (dossier) : ${esc(PROCS.find((x) => x[0] === R.processus)?.[1] || "aucun")}</option>${r.processus.map((p) => `<option value="${p.key}" ${d.processus === p.key ? "selected" : ""}>${esc(p.label)}</option>`).join("")}</select></div>
        ${f("sous_processus", "Sous-processus", R.sous_processus || "ex. Analyse")}
        ${f("site", "Site", R.site || "ex. DCI / BRI")}
        ${f("redacteur", "Rédacteur", R.redacteur)}
      </div>
      <div class="sheet-ro"><span>Version actuelle <b>V${esc(R.version)}</b></span><span>Créée le <b>${esc(R.created)}</b></span><span>Modifiée le <b>${esc(R.updated)}</b> par <b>${esc(R.last_author || "—")}</b></span></div>
      <label class="lbl">Historique des modifications</label>
      <table class="t sheet-hist"><tr><th>Date</th><th>Version</th><th>Auteur</th><th>Description</th><th>Pages</th></tr>${R.history.map((x) => `<tr><td>${esc(x.date)}</td><td>${esc(x.version)}</td><td>${esc(x.auteur || "")}</td><td>${esc(x.description || "")}</td><td>${esc(x.pages || "")}</td></tr>`).join("")}</table>`,
    footer: `<button class="btn" data-ver>🔖 Nouvelle version…</button><span class="grow"></span><button class="btn primary" data-ok>Enregistrer</button>`,
  });
  $("[data-ok]", m.el).onclick = async () => {
    const body = {};
    $$("[data-k]", m.el).forEach((x) => (body[x.dataset.k] = x.value));
    if (body.classification === "C2" && !d.classification) body.classification = ""; // reste « par défaut »
    await api(`/api/pages/${page.id}/doc`, { method: "PUT", json: body });
    m.close(); toast(page.kind === "fichier" ? "Fiche enregistrée (le cartouche du fichier Word sera mis à jour à la prochaine version)" : "Fiche document enregistrée"); route();
  };
  $("[data-ver]", m.el).onclick = () => { m.close(); newVersionDialog(page, R); };
}

function nextVersions(v) {
  const [a, b] = String(v || "1.0").split(".").map((x) => parseInt(x, 10) || 0);
  return [`${a}.${b + 1}`, `${a + 1}.0`];
}

export function newVersionDialog(page, d) {
  const [minor, major] = nextVersions(d.version);
  const m = modal({
    title: `Nouvelle version — ${page.title}`,
    body: `<p style="margin-top:0">Version actuelle : <b>V${esc(d.version)}</b>. La nouvelle version est ajoutée à l'historique des modifications (page 2 des exports) avec la date du jour et votre nom.</p>
      <label class="lbl">Numéro</label><div class="row"><label class="chip-opt"><input type="radio" name="v" value="${minor}" checked> V${minor} <small>évolution</small></label><label class="chip-opt"><input type="radio" name="v" value="${major}"> V${major} <small>version majeure</small></label><label class="chip-opt"><input type="radio" name="v" value="autre"> Autre : <input class="input" data-other style="width:80px;padding:3px 6px"></label></div>
      <label class="lbl">Description de la modification</label><textarea class="input" rows="3" data-desc placeholder="ex. Ajout des règles de TVA intracommunautaire"></textarea>
      <label class="lbl">Pages modifiées <small style="font-weight:400;color:var(--muted)">(facultatif)</small></label><input class="input" data-pages placeholder="ex. 4, 5">
      ${page.kind === "fichier" ? `<p class="disk-cur" style="margin-top:12px">Le cartouche (version, date) et l'historique sont écrits dans le fichier Word. Il doit être fermé par tout le monde.</p><label class="chip-opt"><input type="checkbox" data-keep checked> Garder une copie de la version précédente dans le sous-dossier <b>_Versions</b></label>` : ""}`,
    footer: `<button class="btn primary" data-ok>Créer la version</button>`,
  });
  $("[data-other]", m.el).onfocus = () => ($("input[value=autre]", m.el).checked = true);
  setTimeout(() => $("[data-desc]", m.el).focus(), 50);
  $("[data-ok]", m.el).onclick = async () => {
    let v = $("input[name=v]:checked", m.el).value;
    if (v === "autre") v = $("[data-other]", m.el).value.trim();
    try {
      const keep = $("[data-keep]", m.el);
      const r = await api(`/api/pages/${page.id}/version`, { method: "POST", json: { version: v, description: $("[data-desc]", m.el).value, pages: $("[data-pages]", m.el).value, keep_copy: keep ? keep.checked : false } });
      m.close(); if (r.file) toast(r.file, true); else toast(`Version V${r.version} créée${page.kind === "fichier" ? " et écrite dans le fichier Word" : ""}`); route();
    } catch (e) { toast(e.message, true); }
  };
}

/** Réglages d'un modèle de document Word : type de document, dossier proposé, icône. */
export async function modelStrip(page, host) {
  const r = await api(`/api/pages/${page.id}/doc`).catch(() => null); if (!r) return;
  const d = r.doc || {};
  const el = h(`<div class="doc-strip"><span>Modèle de document Word :</span><span class="ds-type">${esc(d.type_doc || "Documentation")}</span>${d.dossier_cible ? `<span>dossier proposé : <b>${esc(d.dossier_cible)}</b></span>` : ""}<span class="grow"></span><button class="btn sm" data-set>⚙ Réglages du modèle</button></div>`);
  host.after(el);
  cartoucheCard(page, el, "Le même pour tous les modèles. Posé sur chaque page du document Word, sauf la couverture.");
  $("[data-set]", el).onclick = () => {
    const m = modal({ title: `Modèle « ${page.title} »`, body: `<datalist id="dl-types2">${r.types.map((t) => `<option value="${esc(t)}">`).join("")}</datalist>
      <label class="lbl">Type de document (cartouche)</label><input class="input" data-k="type_doc" list="dl-types2" value="${esc(d.type_doc || "")}">
      <label class="lbl">Dossier proposé à la création <small style="font-weight:400;color:var(--muted)">(nom du dossier du projet, ex. Copil)</small></label><input class="input" data-k="dossier_cible" value="${esc(d.dossier_cible || "")}">
      <label class="lbl">Classification par défaut</label><select class="input" data-k="classification"><option value="">C2 - Restreint (défaut)</option>${CLASSES.map(([c, l]) => `<option value="${c}" ${d.classification === c ? "selected" : ""}>${c} - ${l}</option>`).join("")}</select>
      <p style="color:var(--muted);font-size:13px">Les sections se modifient avec « ✏️ Modifier ». Les consignes grisées des sections vides sont écrites en italique dans le document Word, pour guider le rédacteur.</p>`, footer: `<button class="btn primary" data-ok>Enregistrer</button>` });
    $("[data-ok]", m.el).onclick = async () => { const b = {}; $$("[data-k]", m.el).forEach((x) => (b[x.dataset.k] = x.value)); await api(`/api/pages/${page.id}/doc`, { method: "PUT", json: b }); m.close(); route(); };
  };
}
