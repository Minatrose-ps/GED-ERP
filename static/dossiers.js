// Dossiers de rangement du menu.
import { $, $$, KINDS, KIND_COLORS, api, confirmBox, esc, exportDoc, h, modal, openOnPc, pickFolder, popMenu, toast } from "./util.js";
import { crumbsHtml, isProjectOnDisk, kidsOf, main, saveCollapsed, showDisk, spaceOf, state } from "./etat.js";
import { menuPrefs } from "./theme.js";
import { branchHtml, loadTree, renderTree } from "./arbre.js";
import { newPageDialog } from "./pages.js";
import { newDocDialog } from "./projet.js";
import { docStrip } from "./fiche.js";
import { route } from "./app.js";
import { ICONS, ICON_CATS, iconById, iconSvg } from "./diagram-icons.js";
import { moveToTrash } from "./corbeille.js";

// ---------- Dossiers de rangement (libellés du menu, pas des pages) ----------
export const counts = new Map(); // nombre de pages par dossier, remis à zéro à chaque chargement de l'arbre
const countIn = (id) => {
  if (!counts.has(id)) counts.set(id, kidsOf(id).reduce((n, x) => n + countIn(x.id) + (x.kind === "dossier" ? 0 : 1), 0));
  return counts.get(id);
};
/** Processus projet : clé, libellé, couleur (cartographie Hutchinson). */
export const PROCS = [["lancement", "Lancement", "#f6610e"], ["suivi", "Suivi", "#faba00"], ["execution", "Exécution", "#00863d"], ["surveillance", "Surveillance", "#2980b9"]];
const FOLDER_COLORS = ["#1e3a8a", "#2563eb", "#0891b2", "#0f766e", "#15803d", "#65a30d", "#ca8a04", "#ea580c", "#dc2626", "#db2777", "#7c3aed", "#475569"];
const folderColor = (p) => (/^#[0-9a-f]{6}$/i.test(p?.color || "") ? p.color : "#1e3a8a");
/** Icône d'un dossier : une icône ERP choisie, sinon un dossier (ouvert/fermé), dans la couleur du dossier. */
function folderIcon(p, open = false, size = 16) {
  const c = folderColor(p);
  if (p?.icon && iconById(p.icon)) return `<svg class="fsvg" viewBox="0 0 24 24" width="${size}" height="${size}">${iconSvg(p.icon, 0, 0, 24, c, 2)}</svg>`;
  return `<svg class="fsvg" viewBox="0 0 24 24" width="${size}" height="${size}"><path d="${open ? "M3 7a2 2 0 0 1 2-2h4l2 2h6a2 2 0 0 1 2 2v1H7.5a2 2 0 0 0-1.9 1.4L3 19z M3 19l2.6-7.6A2 2 0 0 1 7.5 10H21l-2.5 7.6A2 2 0 0 1 16.6 19z" : "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"}" fill="${c}" fill-opacity=".18" stroke="${c}" stroke-width="1.8" stroke-linejoin="round"/></svg>`;
}
/** Fenêtre commune « Nouveau dossier » / « Couleur et icône » : nom, emplacement, couleur et icône avec aperçu. */
function folderDialog({ p = null, parent_id = null } = {}) {
  if (!p && !state.space) return toast("Créez d'abord un espace", true);
  const parent = state.tree.find((x) => x.id === parent_id);
  let color = p ? folderColor(p) : parent ? folderColor(parent) : "#1e3a8a", icon = p?.icon && iconById(p.icon) ? p.icon : "";
  let proc = p ? p.processus || "" : parent?.processus || "";
  const folders = state.tree.filter((x) => x.kind === "dossier");
  const tile = (id, label) => `<button class="fo-ic" data-icon="${id}" title="${esc(label)}" data-kw="${esc((label + " " + (iconById(id)?.[4] || "")).toLowerCase())}"></button>`;
  const m = modal({
    title: p ? "Couleur et icône du dossier" : parent ? `Nouveau sous-dossier dans « ${parent.title} »` : "Nouveau dossier", wide: true,
    body: `${p ? "" : `<div class="row"><div class="grow"><label class="lbl">Nom du dossier</label><input class="input" data-t placeholder="ex. Articles, Achats, Procédures logistique…"></div>
        <div class="grow"><label class="lbl">Placer dans</label><select class="input" data-p><option value="">(racine de l'espace)</option>${folders.map((f) => `<option value="${f.id}" ${f.id === parent_id ? "selected" : ""}>📁 ${esc(f.title)}</option>`).join("")}</select></div></div>`}
      <div class="fo-prev"><span>Aperçu dans le menu :</span><div class="tree-item folder" data-prev></div></div>
      <label class="lbl">Processus projet <small style="font-weight:400;color:var(--muted)">(case active du cartouche des exports pour les pages rangées dedans)</small></label>
      <div class="fo-procs"><button class="fo-proc" data-proc="">Aucun</button>${PROCS.map(([k, l, c]) => `<button class="fo-proc" data-proc="${k}" style="--pc:${c}">${l}</button>`).join("")}</div>
      ${p && isProjectOnDisk() ? `<label class="lbl">Emplacement sur OneDrive / Teams</label>
        <div class="row"><select class="input" data-dm style="width:auto"><option value="auto">Sous-dossier du parent (automatique)</option><option value="nom">Nom de dossier différent du titre</option><option value="abs">Autre dossier (chemin complet)</option><option value="none">Pas de dossier sur OneDrive</option></select>
        <input class="input grow" data-dp placeholder="Nom ou chemin du dossier"><button class="btn" data-dpick>Parcourir…</button></div>
        <small class="disk-cur">Actuellement : <span class="mono">${esc(p.disk ?? "aucun dossier sur disque")}</span></small>` : ""}
      <label class="lbl">Couleur</label><div class="fo-colors">${FOLDER_COLORS.map((c) => `<button class="fo-col" data-col="${c}" style="background:${c}" title="${c}"></button>`).join("")}<label class="fo-custom" title="Autre couleur"><input type="color" data-cc value="${color}"> Autre…</label></div>
      <label class="lbl">Icône</label><input class="input" data-q placeholder="🔍 Rechercher une icône (achat, stock, étiquette, batch…)" style="margin-bottom:8px">
      <div class="fo-icons"><div class="fo-cat"><h5>Dossier</h5><div class="fo-grid">${tile("", "Dossier (par défaut)")}</div></div>
      ${ICON_CATS.map(([c, l]) => `<div class="fo-cat"><h5>${esc(l)}</h5><div class="fo-grid">${ICONS.filter((i) => i[2] === c).map((i) => tile(i[0], i[1])).join("")}</div></div>`).join("")}</div>`,
    footer: `<button class="btn" data-reset>Couleur et icône par défaut</button><button class="btn primary" data-ok>${p ? "Enregistrer" : "Créer le dossier"}</button>`,
  });
  const nameInp = $("[data-t]", m.el);
  const dm = $("[data-dm]", m.el), dp = $("[data-dp]", m.el);
  if (dm) {
    const cur = p.disk_setting || "";
    dm.value = cur === "-" ? "none" : !cur ? "auto" : /^([a-z]:[\\/]|\\\\|\/)/i.test(cur) ? "abs" : "nom";
    dp.value = cur === "-" ? "" : cur;
    const syncDm = () => { dp.style.display = $("[data-dpick]", m.el).style.display = dm.value === "auto" || dm.value === "none" ? "none" : ""; };
    dm.onchange = syncDm; syncDm();
    $("[data-dpick]", m.el).onclick = async () => { const d = await pickFolder(spaceOf()?.meta?.root || "", "Dossier OneDrive de ce dossier SilverDoc"); if (d) { dm.value = "abs"; dp.value = d; syncDm(); } };
  }
  const paint = () => {
    const title = p ? p.title : nameInp.value.trim() || "Nouveau dossier";
    $("[data-prev]", m.el).style.setProperty("--fc", color);
    $("[data-prev]", m.el).innerHTML = `<span class="tw">▼</span><span class="fico">${folderIcon({ color, icon }, true)}</span><span class="t"><span class="tt">${esc(title)}</span></span>${p ? `<small class="cnt">${countIn(p.id)}</small>` : ""}`;
    $$(".fo-ic", m.el).forEach((b) => { b.innerHTML = folderIcon({ color, icon: b.dataset.icon }, false, 22); b.classList.toggle("on", b.dataset.icon === icon); });
    $$(".fo-col", m.el).forEach((b) => b.classList.toggle("on", b.dataset.col.toLowerCase() === color.toLowerCase()));
    $("[data-cc]", m.el).value = color;
    $$(".fo-proc", m.el).forEach((b) => b.classList.toggle("on", b.dataset.proc === proc));
  };
  $$(".fo-proc", m.el).forEach((b) => (b.onclick = () => { proc = b.dataset.proc; const pc = PROCS.find((x) => x[0] === proc); if (pc) color = pc[2]; paint(); }));
  $$(".fo-col", m.el).forEach((b) => (b.onclick = () => { color = b.dataset.col; paint(); }));
  $("[data-cc]", m.el).oninput = (e) => { color = e.target.value; paint(); };
  $$(".fo-ic", m.el).forEach((b) => (b.onclick = () => { icon = b.dataset.icon; paint(); }));
  const q = $("[data-q]", m.el);
  q.oninput = () => { const v = q.value.trim().toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, ""); $$(".fo-ic", m.el).forEach((t) => (t.style.display = !v || t.dataset.kw.normalize("NFD").replace(/[\u0300-\u036f]/g, "").includes(v) ? "" : "none")); $$(".fo-cat", m.el).forEach((c) => (c.style.display = $$(".fo-ic", c).some((t) => t.style.display !== "none") ? "" : "none")); };
  $("[data-reset]", m.el).onclick = () => { color = "#1e3a8a"; icon = ""; paint(); };
  const ok = async () => {
    const look = { color, ...(icon ? { icon } : {}), ...(proc ? { processus: proc } : {}) };
    if (p) {
      const full = await api(`/api/pages/${p.id}`);
      const folder = { ...look };
      // L'emplacement disque est gardé (ou modifié dans cette fenêtre)
      const old = full.content?.folder?.path;
      if (dm) { const v = dp.value.trim(); folder.path = dm.value === "none" ? "-" : dm.value === "auto" ? "" : v; if ((dm.value === "nom" || dm.value === "abs") && !v) return toast("Indiquez le nom ou le chemin du dossier", true); }
      else if (old) folder.path = old;
      const r = await api(`/api/pages/${p.id}`, { method: "PUT", json: { title: full.title, kind: "dossier", code: "", summary: full.summary || "", content: { ...(full.content || {}), folder }, module: full.module || "" } });
      showDisk(r); m.close(); await loadTree(); if (state.pageId === p.id) route();
      return;
    }
    const t = nameInp.value.trim(); if (!t) { nameInp.focus(); return toast("Nom obligatoire", true); }
    const pid = +$("[data-p]", m.el).value || null;
    showDisk(await api("/api/pages", { method: "POST", json: { title: t, kind: "dossier", code: "", space_id: state.space, parent_id: pid, content: { blocks: [], meta: { deps: [], tables: [] }, folder: look } } }));
    if (pid) state.collapsed.delete(pid);
    saveCollapsed();
    m.close(); await loadTree(); toast(`Dossier « ${t} » créé : glissez-y vos pages`);
  };
  $("[data-ok]", m.el).onclick = ok;
  if (nameInp) { nameInp.oninput = paint; nameInp.onkeydown = (e) => { if (e.key === "Enter") ok(); }; setTimeout(() => nameInp.focus(), 50); }
  paint();
}
const customizeFolder = (p) => folderDialog({ p });
const newFolderDialog = (parent_id = null) => folderDialog({ parent_id });
const toggleFolder = (id) => {
  state.collapsed.has(id) ? state.collapsed.delete(id) : state.collapsed.add(id);
  saveCollapsed();
  // Seule cette branche du menu est refaite
  const el = $(`.tree-item[data-id="${id}"]`, $("#tree"));
  if (!el || $("#tree-filter").value.trim()) return renderTree();
  if (el.nextElementSibling?.classList.contains("tree-children")) el.nextElementSibling.remove();
  el.outerHTML = branchHtml(state.byId.get(id), menuPrefs());
};
export function folderHtml(p, kids, open) {
  const n = countIn(p.id);
  return `<div class="tree-item folder ${p.id === state.pageId ? "active" : ""}" style="--fc:${folderColor(p)}" draggable="true" data-id="${p.id}" title="Dossier « ${esc(p.title)} » : clic pour ouvrir/fermer, double-clic pour renommer">
    <span class="tw">${open ? "▼" : "▶"}</span><span class="fico">${folderIcon(p, open && kids)}</span>
    <span class="t"><span class="tt">${esc(p.title)}</span></span>${n ? `<small class="cnt">${n}</small>` : ""}
    <button class="btn sm ghost addf" title="Nouveau sous-dossier ici">📁+</button><button class="btn sm ghost add" title="Ajouter une page dans ce dossier">+</button><button class="btn sm ghost more" title="Actions du dossier">⋯</button></div>`;
}
// Clics du menu : une seule écoute pour toutes les lignes
(function treeClicks() {
  const tree = $("#tree");
  const at = (e) => { const el = e.target.closest(".tree-item[data-id]"); return el ? { el, p: state.byId.get(+el.dataset.id) } : {}; };
  tree.addEventListener("click", (e) => {
    const { p } = at(e); if (!p) return;
    const b = e.target.closest("button"), folder = p.kind === "dossier";
    if (b?.classList.contains("add")) return newPageDialog({ parent_id: p.id });
    if (b?.classList.contains("addf")) return newFolderDialog(p.id);
    if (b?.classList.contains("more")) return folderMenu(p, b);
    if (folder || (e.target.closest(".tw") && kidsOf(p.id).length)) return toggleFolder(p.id);
    location.hash = `#/page/${p.id}`;
  });
  tree.addEventListener("dblclick", (e) => { const { p } = at(e); if (p?.kind === "dossier" && !e.target.closest("button")) { e.preventDefault(); renameFolder(p); } });
  tree.addEventListener("contextmenu", (e) => { const { el, p } = at(e); if (p?.kind === "dossier") { e.preventDefault(); folderMenu(p, el, e); } });
})();
/** Petit menu d'actions « ⋯ » : items = [{ label, run, danger }] ou "-" pour un séparateur. */

function folderMenu(p, anchor, ev) {
  document.querySelector(".ctx-menu")?.remove();
  const m = h(`<div class="ctx-menu">
    ${isProjectOnDisk() ? `<button data-a="doc">📄 Nouveau document Word ici</button><button data-a="disk">📂 Ouvrir dans l'Explorateur</button><hr>` : ""}
    <button data-a="page">＋ Nouvelle page dans ce dossier</button><button data-a="sub">📁 Nouveau sous-dossier</button>
    <button data-a="ren">✎ Renommer</button><button data-a="look">🎨 Couleur et icône</button><button data-a="open">📄 Voir le contenu / exporter</button>
    <hr><button data-a="del" class="danger">🗑 Supprimer le dossier</button></div>`);
  document.body.appendChild(m);
  const r = anchor.getBoundingClientRect();
  m.style.left = `${Math.min(ev ? ev.clientX : r.right - 10, innerWidth - m.offsetWidth - 8)}px`;
  m.style.top = `${Math.min(ev ? ev.clientY : r.bottom, innerHeight - m.offsetHeight - 8)}px`;
  const close = () => { m.remove(); document.removeEventListener("mousedown", out, true); };
  const out = (e) => { if (!m.contains(e.target)) close(); };
  setTimeout(() => document.addEventListener("mousedown", out, true));
  m.onclick = async (e) => {
    const a = e.target.closest("[data-a]")?.dataset.a; if (!a) return;
    close();
    if (a === "doc") newDocDialog({ parent_id: p.id });
    else if (a === "disk") openOnPc({ page: p.id });
    else if (a === "page") newPageDialog({ parent_id: p.id, classic: true });
    else if (a === "sub") newFolderDialog(p.id);
    else if (a === "ren") renameFolder(p);
    else if (a === "look") customizeFolder(p);
    else if (a === "open") location.hash = `#/page/${p.id}`;
    else if (a === "del") deleteFolder(p);
  };
}
async function renameFolder(p) {
  const m = modal({ title: "Renommer le dossier", body: `<label class="lbl">Nom</label><input class="input" data-t value="${esc(p.title)}">`, footer: `<button class="btn primary" data-ok>Renommer</button>` });
  const inp = $("[data-t]", m.el); setTimeout(() => { inp.focus(); inp.select(); }, 50);
  const ok = async () => {
    const t = inp.value.trim(); if (!t) return;
    const full = await api(`/api/pages/${p.id}`);
    showDisk(await api(`/api/pages/${p.id}`, { method: "PUT", json: { title: t, kind: "dossier", code: "", summary: full.summary || "", content: full.content, module: full.module || "" } }));
    m.close(); await loadTree(); if (state.pageId === p.id) route();
  };
  $("[data-ok]", m.el).onclick = ok;
  inp.onkeydown = (e) => { if (e.key === "Enter") ok(); };
}
async function deleteFolder(p) {
  const n = countIn(p.id);
  if (!(await confirmBox(`Supprimer le dossier « ${p.title} » ?${n ? ` Les ${n} page(s) rangée(s) dedans ne sont pas supprimées : elles remontent d'un niveau.` : ""}${isProjectOnDisk() ? " Le dossier reste sur OneDrive (vide), SilverDoc ne le réintègre pas." : ""}`, "Supprimer le dossier"))) return;
  await moveToTrash(`/api/pages/${p.id}`, `Dossier « ${p.title} »`); await loadTree();
  if (state.pageId === p.id) location.hash = p.parent_id ? `#/page/${p.parent_id}` : `#/space/${state.space}`;
}
export async function viewFolder(page) {
  const kids = state.tree.filter((x) => x.parent_id === page.id);
  const tp = state.tree.find((x) => x.id === page.id) || page;
  const disk = isProjectOnDisk();
  const n = countIn(page.id);
  main.innerHTML = `<div class="wrap"><div class="doc folder-view">${crumbsHtml(page)}
    <div class="page-head clean"><h1 style="color:${folderColor(tp)}">${folderIcon(tp, true, 34)} ${esc(page.title)}</h1>
      <div class="sub-line"><span>${n ? `${n} élément${n > 1 ? "s" : ""}` : "Dossier vide"}</span>${disk ? `<span class="dot">·</span><span class="mono" title="Emplacement dans OneDrive / Teams">☁ ${esc(tp.disk ?? "pas de dossier sur le disque")}</span>` : ""}</div>
      <div class="page-actions">${disk ? `<button class="btn primary" data-a="doc">📄 Nouveau document</button><button class="btn" data-a="disk">📂 Ouvrir le dossier</button>` : `<button class="btn primary" data-a="page">＋ Page ici</button><button class="btn" data-a="sub">📁 Sous-dossier</button>`}<button class="btn icon" data-more title="Plus d'actions">⋯</button></div>
      ${disk ? "" : `<div data-strip></div>`}</div>
    ${kids.length ? `<div class="folder-list">${kids.map((k) => `<a class="folder-row" href="#/page/${k.id}">${k.kind === "dossier" ? `<span class="fico">${folderIcon(k)}</span>` : k.kind === "fichier" ? `<span class="wbadge">W</span>` : `<span class="kdot" style="background:${KIND_COLORS[k.kind] || "#94a3b8"}"></span>`}<b>${esc(k.title)}</b>${k.code ? `<span class="mono">${esc(k.code)}</span>` : ""}<span class="row-kind">${esc(k.kind === "dossier" ? `Dossier · ${countIn(k.id)}` : k.kind === "fichier" ? "Document" : KINDS[k.kind] || k.kind)}</span></a>`).join("")}</div>`
      : `<p class="empty-hint">${disk ? "Dossier vide. « 📄 Nouveau document » crée un Word à la charte ici. Un dossier ou un document ajouté dans Teams apparaît aussi tout seul." : "Dossier vide. Glissez des pages dessus dans le menu, ou créez-en une avec « ＋ Page ici »."}</p>`}</div></div>`;
  const act = { doc: () => newDocDialog({ parent_id: page.id }), disk: () => openOnPc({ page: page.id }), page: () => newPageDialog({ parent_id: page.id, classic: true }), sub: () => newFolderDialog(page.id) };
  $$("[data-a]", main).forEach((b) => (b.onclick = act[b.dataset.a]));
  $("[data-more]", main).onclick = (e) => popMenu(e.currentTarget, [
    ...(disk ? [{ label: "＋ Page SilverDoc ici", run: act.page }, { label: "📁 Nouveau sous-dossier", run: act.sub }] : []),
    { label: "✎ Renommer", run: () => renameFolder(page) }, { label: "🎨 Couleur et icône", run: () => customizeFolder(tp) },
    "-",
    { label: "⬇ Exporter en Word", run: () => exportDoc("page", page.id, "docx") }, { label: "⬇ Exporter en PDF", run: () => exportDoc("page", page.id, "pdf") }, { label: "⬇ Exporter en Excel", run: () => exportDoc("page", page.id, "xlsx") },
    "-",
    { label: "🗑 Supprimer le dossier", danger: true, run: () => deleteFolder(page) },
  ]);
  const strip = $("[data-strip]", main);
  if (strip) docStrip(page, strip);
}
$("#new-folder").onclick = () => { const cur = state.tree.find((x) => x.id === state.pageId && x.kind === "dossier"); newFolderDialog(cur ? cur.id : null); };
