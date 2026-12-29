// Projets rangés dans OneDrive / Teams : nouveau document, tableau de pilotage, fiche d'un document.
import { $, $$, api, confirmBox, esc, exportDoc, fold, modal, openOnPc, pickFolder, popMenu, saveExport, savedToast, toast } from "./util.js";
import { crumbsHtml, current, isProjectOnDisk, main, spaceOf, state } from "./etat.js";
import { loadTree, spaceLink } from "./arbre.js";
import { PROCS } from "./dossiers.js";
import { spaceDialog } from "./espaces.js";
import { newPageDialog } from "./pages.js";
import { cartoucheCard, docSheetDialog, newVersionDialog } from "./fiche.js";
import { iconById, iconSvg } from "./diagram-icons.js";
import { moveToTrash } from "./corbeille.js";

// ---------- Nouveau document Word (projet sur OneDrive) ----------
export const CLASSES = [["C1", "Interne"], ["C2", "Restreint"], ["C3", "Confidentiel"], ["C4", "Secret"]];
export const STATUTS = ["Brouillon", "En relecture", "Validé", "Diffusé", "Obsolète"];
const todayFr = () => new Date().toLocaleDateString("fr-FR");
export async function newDocDialog({ parent_id = null, back } = {}) {
  if (!state.space) return toast("Créez d'abord un espace", true);
  if (!isProjectOnDisk()) { toast("Définissez d'abord le dossier OneDrive / Teams du projet", true); return spaceDialog(); }
  const models = await api("/api/files/models");
  // Depuis une page (pas un dossier) : le document va dans le dossier qui la contient
  let cur = state.tree.find((x) => x.id === parent_id);
  while (cur && cur.kind !== "dossier") cur = state.tree.find((x) => x.id === cur.parent_id);
  parent_id = cur ? cur.id : null;
  const folders = state.tree.filter((x) => x.kind === "dossier" && x.disk !== null);
  const path = (f) => { const out = []; let cur = f; while (cur) { out.unshift(cur.title); cur = state.tree.find((x) => x.id === cur.parent_id); } return out.join(" › "); };
  let sel = models[0] || null;
  const m = modal({
    title: "Nouveau document", wide: true, back,
    body: `<p style="margin-top:0;color:var(--muted)">Un vrai fichier Word à la charte (couverture, historique, sommaire, cartouche) est créé dans le dossier Teams : toute l'équipe peut le modifier dans Word ou Teams, SilverDoc suit les modifications.</p>
      <div class="model-grid">${models.map((x, i) => `<button class="model" data-m="${i}"><span class="mi">${iconById(x.icon) ? `<svg viewBox="0 0 24 24" width="26" height="26">${iconSvg(x.icon, 0, 0, 24, "#2b579a", 2)}</svg>` : "📄"}</span><b>${esc(x.title)}</b><small>${esc(x.summary || "")}</small></button>`).join("") || `<p class="empty-hint">Aucun modèle : créez-en dans Templates.</p>`}</div>
      <div class="row" style="margin-top:12px"><div class="grow"><label class="lbl">Titre du document</label><input class="input" data-t></div>
        <div class="grow"><label class="lbl">Dossier</label><select class="input" data-p><option value="">(racine du projet)</option>${folders.map((f) => `<option value="${f.id}">${esc(path(f))}</option>`).join("")}</select></div></div>
      <div class="row"><div><label class="lbl">Classification</label><select class="input" data-cl>${CLASSES.map(([c, l]) => `<option value="${c}" ${c === "C2" ? "selected" : ""}>${c} - ${l}</option>`).join("")}</select></div>
        <div class="grow"><label class="lbl">Validé par</label><input class="input" data-v placeholder="Nom du valideur"></div>
        <div><label class="lbl">Statut</label><select class="input" data-st>${STATUTS.slice(0, 4).map((x) => `<option>${x}</option>`).join("")}</select></div></div>
      <small class="disk-cur" data-where></small>`,
    footer: `<button class="btn ghost" data-classic>Créer plutôt une page SilverDoc</button><span class="grow"></span><button class="btn primary" data-ok>Créer et ouvrir dans Word</button>`,
  });
  const t = $("[data-t]", m.el), pSel = $("[data-p]", m.el);
  let titleTouched = false;
  t.oninput = () => (titleTouched = true);
  const where = () => { const f = state.tree.find((x) => x.id === +pSel.value); $("[data-where]", m.el).innerHTML = `Emplacement : <span class="mono">${esc(f ? f.disk : "racine du projet")}</span>`; };
  pSel.onchange = where;
  const pick = (i) => {
    sel = models[i];
    $$(".model", m.el).forEach((b) => b.classList.toggle("on", +b.dataset.m === i));
    if (!titleTouched) t.value = /compte-rendu|ordre du jour/i.test(sel.title) ? `${sel.type_doc || sel.title} du ${todayFr()}` : sel.title === "Document vierge" ? "" : `${sel.title} - ${spaceOf()?.name || ""}`;
    if (!parent_id && sel.dossier_cible) { const f = folders.find((x) => fold(x.title) === fold(sel.dossier_cible)); if (f) pSel.value = f.id; }
    if (sel.classification) $("[data-cl]", m.el).value = sel.classification;
    where();
  };
  $$(".model", m.el).forEach((b) => (b.onclick = () => pick(+b.dataset.m)));
  if (parent_id) pSel.value = parent_id;
  if (models.length) pick(0); else where();
  $("[data-classic]", m.el).onclick = () => { const parent = +pSel.value || parent_id; m.close(); newPageDialog({ parent_id: parent, classic: true, back: { label: "Nouveau document", run: () => newDocDialog({ parent_id: parent, back }) } }); };
  $("[data-ok]", m.el).onclick = async () => {
    const title = t.value.trim(); if (!title) { t.focus(); return toast("Titre obligatoire", true); }
    const btn = $("[data-ok]", m.el); btn.disabled = true; btn.textContent = "Création…";
    try {
      const r = await api("/api/files/new", { method: "POST", json: { space_id: state.space, parent_id: +pSel.value || null, model_id: sel?.id || null, title, doc: { classification: $("[data-cl]", m.el).value, valideur: $("[data-v]", m.el).value, statut: $("[data-st]", m.el).value } } });
      m.close(); await loadTree(); location.hash = `#/page/${r.id}`;
      openOnPc({ page: r.id }); toast("Document créé : ouverture dans Word…");
    } catch (e) { toast(e.message, true); btn.disabled = false; btn.textContent = "Créer et ouvrir dans Word"; }
  };
}

// Clic sur une référence non documentée → proposer la création
document.addEventListener("click", (e) => {
  const a = e.target.closest("a.ref.missing");
  if (!a || a.closest(".editor")) return;
  e.preventDefault();
  if (a.dataset.kind === "table") return toast("Cette table n'est pas dans le schéma importé (menu Bases de données).", true);
  if (a.dataset.kind === "db") return toast("Cette base ou ce domaine n'existe pas (menu Bases de données).", true);
  newPageDialog({ kind: a.dataset.kind === "page" ? "libre" : a.dataset.kind, code: a.dataset.kind === "page" ? "" : a.dataset.target, title: a.dataset.target });
});

// ---------- Pilotage d'un projet (documents dans OneDrive / Teams) ----------
const fmtTime = (sec) => (sec ? new Date(sec * 1000).toLocaleString("fr-FR", { dateStyle: "short", timeStyle: "short" }) : "—");
export const statutClass = (x) => "st-" + fold(x || "Brouillon").replace(/[^a-z]/g, "");
export async function viewProject(sp) {
  const meta = sp.meta || {};
  main.innerHTML = `<div class="wrap proj"><div class="home-hero"><h1>${esc(sp.name)}</h1><p style="color:var(--muted)">${esc([meta.site, sp.description].filter(Boolean).join(" · "))}</p></div><div data-body><p class="empty-hint">Lecture du dossier du projet…</p></div></div>`;
  const body = $("[data-body]", main);
  if (!meta.root) {
    body.innerHTML = `<div class="card proj-setup"><h3>☁ Associez le dossier Teams du projet</h3><p>Choisissez le dossier de l'équipe Teams synchronisé sur votre PC. SilverDoc y crée l'arborescence du processus, les documents Word à la charte, et suit les modifications de l'équipe.</p><button class="btn primary" data-set>Choisir le dossier Teams…</button></div>
      <div class="page-actions" style="margin-top:14px"><button class="btn" data-new>+ Nouvelle page SilverDoc</button><button class="btn" data-x="docx">⬇ Word (tout l'espace)</button><button class="btn" data-x="pdf">⬇ PDF</button></div>`;
    $("[data-set]", body).onclick = () => spaceDialog();
    $("[data-new]", body).onclick = () => newPageDialog({ classic: true });
    $$("[data-x]", body).forEach((b) => (b.onclick = () => exportDoc("space", sp.id, b.dataset.x)));
    return;
  }
  const v = await current(api(`/api/spaces/${sp.id}/files`));
  await current(loadTree());
  const docs = v.docs || [];
  const n = (f) => docs.filter(f).length;
  const filt = JSON.parse(sessionStorage.getItem(`projFilter${sp.id}`) || "{}");
  const rootName = String(v.root || "").split(/[\\/]/).filter(Boolean).pop() || v.root;
  body.innerHTML = `
    <div class="proj-bar">
      <div class="proj-where ${v.root_ok ? "" : "bad"}" title="${esc(v.root)}">${v.root_ok ? `☁ Teams / OneDrive : <b>${esc(rootName)}</b>` : `⚠ Dossier introuvable : OneDrive est-il démarré sur ce PC ?`}</div>
      <span class="grow"></span>
      <button class="btn primary" data-a="new">📄 Nouveau document</button><button class="btn" data-a="explorer">📂 Explorateur</button>${v.url ? `<a class="btn" href="${esc(v.url)}" target="_blank" rel="noopener">🌐 Teams</a>` : ""}
      <button class="btn icon" data-a="refresh" title="Actualiser">⟳</button><button class="btn icon" data-more title="Plus d'actions">⋯</button>
    </div>
    <div class="kpis">
      <div class="kpi"><b>${docs.length}</b><span>documents</span></div>
      <button class="kpi warn" data-chg title="Afficher seulement les documents modifiés"><b>${n((d) => d.changed)}</b><span>modifiés par l'équipe</span></button>
      <div class="kpi"><b>${n((d) => d.locked_by)}</b><span>ouverts en ce moment</span></div>
      ${STATUTS.slice(0, 4).map((x) => `<button class="kpi ${statutClass(x)}" data-kst="${x}" title="Afficher seulement ces documents"><b>${n((d) => (d.statut || "Brouillon") === x)}</b><span>${x === "En relecture" ? "à valider (en relecture)" : x.toLowerCase()}</span></button>`).join("")}
    </div>
    ${v.missing_dirs.length ? `<div class="proj-alert">📁 ${v.missing_dirs.length} dossier(s) du menu absent(s) de OneDrive <span class="mono">${v.missing_dirs.slice(0, 3).map((d) => esc(d.rel)).join(", ")}${v.missing_dirs.length > 3 ? "…" : ""}</span><button class="btn sm" data-a="sync">Les créer</button></div>` : ""}
    <div class="row proj-filter"><input class="input grow" data-f="q" placeholder="Filtrer : titre, type, auteur…" value="${esc(filt.q || "")}">
      <select class="input" data-f="st" style="width:auto"><option value="">Tous les statuts</option>${STATUTS.map((x) => `<option ${filt.st === x ? "selected" : ""}>${x}</option>`).join("")}</select>
      <label class="chip-opt"><input type="checkbox" data-f="chg" ${filt.chg ? "checked" : ""}> Modifiés seulement</label></div>
    <div data-list></div>
    ${(v.orphan_files.length || v.orphan_dirs.length) ? `<div class="card proj-box"><h3>➕ Ajouté directement dans Teams / OneDrive</h3><p style="color:var(--muted)">Ces éléments ne sont pas encore suivis par SilverDoc. Cochez ceux à rattacher : les dossiers sont ajoutés au menu, les fichiers deviennent des documents suivis.</p>
      <label class="chip-opt"><input type="checkbox" data-all checked> Tout cocher</label>
      <div class="orphans">${v.orphan_dirs.map((d) => `<label><input type="checkbox" data-od="${esc(d.rel)}" checked> 📁 <span class="mono">${esc(d.rel)}</span></label>`).join("")}${v.orphan_files.map((f) => `<label><input type="checkbox" data-of="${esc(f.rel)}" checked> 📄 <span class="mono">${esc(f.rel)}</span> <small>${fmtTime(f.mtime)}</small></label>`).join("")}</div>
      <div class="row"><button class="btn primary" data-a="adopt">Rattacher la sélection</button><button class="btn ghost" data-a="ignore" title="Ne plus proposer ces éléments">Ignorer la sélection</button></div></div>` : ""}`;
  const list = $("[data-list]", body);
  const paint = () => {
    const q = fold($("[data-f=q]", body).value.trim()), st = $("[data-f=st]", body).value, chg = $("[data-f=chg]", body).checked;
    sessionStorage.setItem(`projFilter${sp.id}`, JSON.stringify({ q: $("[data-f=q]", body).value, st, chg }));
    $$("[data-kst]", body).forEach((b) => b.classList.toggle("on", b.dataset.kst === st));
    const shown = docs.filter((d) => (!st || (d.statut || "Brouillon") === st) && (!chg || d.changed) && (!q || fold([d.title, d.type_doc, d.modified_by, d.rel, d.sous_processus].join(" ")).includes(q)));
    const groups = [...PROCS.map(([k, l, c]) => [k, l, c]), ["", "Hors processus", "#64748b"]];
    const rows = groups.map(([k, l, c]) => {
      const g = shown.filter((d) => (d.processus || "") === k);
      if (!g.length) return "";
      return `<tr class="grp" style="--pc:${c}"><td colspan="6"><span>${esc(l)}</span> <small>${g.length}</small></td></tr>
        ${g.map((d) => `<tr class="doc-row ${d.exists ? "" : "missing"} ${d.changed ? "changed" : ""}" style="--pc:${c}">
          <td title="${esc(d.rel || d.name || "")}"><a href="#/page/${d.id}">${esc(d.title)}</a>${d.sous_processus ? `<small class="sub">${esc(d.sous_processus)}</small>` : ""}
            ${d.exists ? "" : `<span class="tag bad">introuvable</span>`}${d.locked_by ? `<span class="tag lock">🔒 ${esc(d.locked_by)}</span>` : ""}${d.changed ? `<span class="tag chg">modifié</span>` : ""}</td>
          <td class="muted">${esc(d.type_doc || "")}</td><td><span class="ver">V${esc(d.version || "1.0")}</span></td>
          <td><select class="st-sel ${statutClass(d.statut)}" data-st="${d.id}">${STATUTS.map((x) => `<option ${(d.statut || "Brouillon") === x ? "selected" : ""}>${x}</option>`).join("")}</select></td>
          <td class="when">${fmtTime(d.mtime)}${d.modified_by ? `<small>${esc(d.modified_by)}</small>` : ""}</td>
          <td class="acts">${d.exists ? `<button class="btn icon sm" data-open="${d.id}" title="Ouvrir dans Word">✎</button><button class="btn icon sm" data-dir="${d.id}" title="Ouvrir le dossier">📂</button>` : ""}</td></tr>`).join("")}`;
    }).join("");
    list.innerHTML = rows ? `<table class="proj-table"><thead><tr><th>Document</th><th>Type</th><th>Version</th><th>Statut</th><th>Modifié</th><th></th></tr></thead><tbody>${rows}</tbody></table>`
      : `<p class="empty-hint">${docs.length ? "Aucun document ne correspond au filtre." : "Aucun document pour l'instant : « 📄 Nouveau document » crée un Word à la charte dans le dossier Teams."}</p>`;
    $$("[data-open]", list).forEach((b) => (b.onclick = () => openOnPc({ page: +b.dataset.open })));
    $$("[data-dir]", list).forEach((b) => (b.onclick = () => openOnPc({ page: +b.dataset.dir, folder: true })));
    $$("[data-st]", list).forEach((x) => (x.onchange = async () => {
      await api(`/api/pages/${x.dataset.st}/doc`, { method: "PUT", json: { statut: x.value } });
      const d = docs.find((y) => y.id === +x.dataset.st); if (d) d.statut = x.value;
      const p = state.byId.get(+x.dataset.st); if (p) { p.statut = x.value; spaceLink(); }
      $$("[data-kst] b", body).forEach((b) => (b.textContent = n((y) => (y.statut || "Brouillon") === b.parentElement.dataset.kst)));
      x.className = `st-sel ${statutClass(x.value)}`; toast(`Statut : ${x.value}`);
    }));
  };
  $$("[data-f]", body).forEach((x) => (x.oninput = x.onchange = paint));
  paint();
  const act = {
    new: () => newDocDialog(), page: () => newPageDialog({ classic: true }), explorer: () => openOnPc({ space: sp.id }), refresh: () => viewProject(sp),
    seen: async () => { await api(`/api/spaces/${sp.id}/seen`, { method: "POST" }); viewProject(sp); },
    sync: async () => { try { const r = await api(`/api/spaces/${sp.id}/sync-dirs`, { method: "POST" }); toast(`${r.created} dossier(s) créé(s)`); viewProject(sp); } catch (e) { toast(e.message, true); } },
    adopt: async () => {
      const dirs = $$("[data-od]:checked", body).map((x) => x.dataset.od), files = $$("[data-of]:checked", body).map((x) => x.dataset.of);
      if (!dirs.length && !files.length) return toast("Rien de coché", true);
      const r = await api(`/api/spaces/${sp.id}/adopt`, { method: "POST", json: { dirs, files } });
      toast(`${r.folders} dossier(s) et ${r.files} document(s) rattaché(s)`); await loadTree(); viewProject(sp);
    },
    ignore: async () => {
      const dirs = $$("[data-od]:checked", body).map((x) => x.dataset.od), files = $$("[data-of]:checked", body).map((x) => x.dataset.of);
      if (!dirs.length && !files.length) return toast("Rien de coché", true);
      await api(`/api/spaces/${sp.id}/ignore`, { method: "POST", json: { dirs, files } }); toast("Ces éléments ne seront plus proposés"); viewProject(sp);
    },
  };
  $$("[data-a]", body).forEach((b) => (b.onclick = act[b.dataset.a]));
  $("[data-chg]", body).onclick = () => { const c = $("[data-f=chg]", body); c.checked = !c.checked; paint(); };
  $$("[data-kst]", body).forEach((b) => (b.onclick = () => { const s = $("[data-f=st]", body); s.value = s.value === b.dataset.kst ? "" : b.dataset.kst; paint(); }));
  $("[data-more]", body).onclick = (e) => popMenu(e.currentTarget, [
    { label: "✓ Tout marquer comme vu", run: act.seen },
    { label: "＋ Nouvelle page SilverDoc", run: act.page },
    "-",
    { label: "⬇ Exporter les pages SilverDoc en Word", run: () => exportDoc("space", sp.id, "docx") }, { label: "⬇ Exporter les pages SilverDoc en PDF", run: () => exportDoc("space", sp.id, "pdf") },
    "-",
    { label: "⚙ Réglages du projet", run: () => spaceDialog(sp) },
  ]);
  const all = $("[data-all]", body); if (all) all.onchange = () => $$("[data-od],[data-of]", body).forEach((x) => (x.checked = all.checked));
}

/** Page d'un document de projet : le fichier Word dans OneDrive et sa fiche. */
export async function viewFile(page) {
  const [f, r] = await Promise.all([api(`/api/pages/${page.id}/file`), api(`/api/pages/${page.id}/doc`).catch(() => null)]);
  const d = r?.resolved || {};
  const pc = PROCS.find((x) => x[0] === d.processus);
  const size = f.size ? (f.size > 1048576 ? `${(f.size / 1048576).toFixed(1)} Mo` : `${Math.ceil(f.size / 1024)} Ko`) : "";
  const isDocx = /\.docx$/i.test(f.name || "");
  const info = (label, html) => `<div><span class="lbl">${label}</span><div>${html}</div></div>`;
  main.innerHTML = `<div class="wrap"><div class="doc file-view">${crumbsHtml(page)}
    <div class="page-head clean"><h1>${isDocx ? `<span class="wbadge big">W</span>` : "📄"} ${esc(page.title)}</h1>
      <div class="sub-line">${d.type_doc ? `<span class="ds-type">${esc(d.type_doc)}</span>` : ""}${d.version ? `<span class="ver">V${esc(d.version)}</span>` : ""}${r ? `<span class="pill ${statutClass(d.statut)}">${esc(d.statut || "Brouillon")}</span><span class="pill cls ds-${esc(d.classification)}">${esc(d.classification)}</span>` : ""}${f.changed ? `<span class="tag chg">modifié depuis votre dernière visite</span>` : ""}</div>
      <div class="page-actions">${f.exists ? `<button class="btn primary" data-a="open">✎ Ouvrir dans ${isDocx ? "Word" : "l'application"}</button><button class="btn" data-a="dir">📂 Ouvrir le dossier</button>` : ""}${r ? `<button class="btn" data-a="ver">🔖 Nouvelle version</button>` : ""}<button class="btn icon" data-more title="Plus d'actions">⋯</button></div></div>
    ${f.exists ? "" : `<div class="proj-alert bad">⚠ Fichier introuvable dans OneDrive. S'il a été renommé ou déplacé dans Teams, SilverDoc l'a intégré sous son nouveau nom : vous pouvez retirer cette fiche.</div>`}
    ${f.locked_by ? `<div class="proj-alert lock">🔒 Ouvert en ce moment par <b>${esc(f.locked_by)}</b></div>` : ""}
    <div class="file-card">
      ${info("Emplacement", `<span class="mono">${esc(f.rel || f.path || f.name || "—")}</span>`)}
      ${f.exists ? info("Dernière modification", `${fmtTime(f.mtime)}${f.modified_by ? ` par <b>${esc(f.modified_by)}</b>` : ""}${size ? ` <span class="muted">· ${size}</span>` : ""}`) : ""}
      ${r ? info("Processus", pc ? `<span class="proc-dot" style="--pc:${pc[2]}"></span>${esc(pc[1])}${d.sous_processus ? ` › ${esc(d.sous_processus)}` : ""}` : "—") : ""}
      ${r ? info("Rédacteur / valideur", `${esc(d.redacteur || "—")} <span class="muted">/</span> ${d.valideur ? esc(d.valideur) : `<i class="muted">à renseigner</i>`}`) : ""}
    </div>
    ${f.text ? `<details class="file-text"><summary>Aperçu du texte (utilisé par la recherche)</summary><pre>${esc(f.text)}</pre></details>` : ""}
  </div></div>`;
  const doc = $(".doc", main);
  if (r && isDocx) cartoucheCard(page, $(".file-card", doc), "Réglage actuel. Un document garde le modèle de cartouche de sa création, un fichier ajouté à la main garde sa présentation.");
  if (f.changed) api(`/api/pages/${page.id}/file/seen`, { method: "POST" }).catch(() => {});
  const act = {
    open: () => openOnPc({ page: page.id }), dir: () => openOnPc({ page: page.id, folder: true }),
    ver: () => newVersionDialog(page, d),
    pdf: async () => {
      const where = await new Promise((res) => {
        const m = modal({ title: "PDF du document", body: `<div class="dest-list"><button class="dest" data-d="ici"><b>📁 À côté du document (OneDrive)</b><small class="mono">${esc((f.rel || "").replace(/[^/]*$/, "") || "dossier du document")}</small></button><button class="dest" data-d="choisir"><b>📂 Un dossier de mon PC…</b></button></div><p style="color:var(--muted);font-size:13px">Le PDF est produit par Word installé sur ce PC.</p>`, onClose: () => res(null) });
        $$("[data-d]", m.el).forEach((b) => (b.onclick = () => { res(b.dataset.d); m.el.remove(); }));
      });
      if (!where) return;
      const dir = where === "choisir" ? await pickFolder(localStorage.getItem("lastExportDir") || "", "Dossier du PDF") : "";
      if (where === "choisir" && !dir) return;
      toast("Conversion en PDF par Word…");
      try { const x = await saveExport(`/api/pages/${page.id}/file/pdf`, dir || ""); if (x) savedToast(x.path); } catch (e) { toast(e.message, true); }
    },
    del: async () => {
      if (!(await confirmBox(`Retirer « ${page.title} » de SilverDoc ? Le fichier reste dans OneDrive / Teams, mais SilverDoc ne le suivra plus.`, "Retirer"))) return;
      await moveToTrash(`/api/pages/${page.id}`, `« ${page.title} »`); await loadTree();
      location.hash = page.parent_id ? `#/page/${page.parent_id}` : `#/space/${state.space}`;
    },
  };
  $$("[data-a]", doc).forEach((b) => (b.onclick = act[b.dataset.a]));
  $("[data-more]", doc).onclick = (e) => popMenu(e.currentTarget, [
    ...(r ? [{ label: "📋 Fiche document (cartouche, valideur…)", run: () => docSheetDialog(page, r) }] : []),
    ...(f.exists && isDocx ? [{ label: "⬇ Enregistrer en PDF (par Word)", run: act.pdf }] : []),
    ...(f.web ? [{ label: "🌐 Ouvrir dans le navigateur", run: () => window.open(f.web, "_blank", "noopener") }] : []),
    "-",
    { label: "🗑 Retirer de SilverDoc", danger: true, run: act.del },
  ]);
}
