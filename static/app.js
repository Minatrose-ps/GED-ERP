// Application : navigation, arborescence, recherche, pages, templates, import.
import { fold, highlightText } from "./util.js";
import { KINDS, SHORT, KIND_COLORS, api, esc, h, $, $$, toast, modal, confirmBox, exportDoc, download, fileDrop, currentUser, setCurrentUser, frDate, uploadImage, openOnPc, pickFolder, savedToast } from "./util.js";
import { renderPage } from "./viewer.js";
import { ICONS, ICON_CATS, iconById, iconSvg } from "./diagram-icons.js";
import { openEditor } from "./editor.js";
import { renderSchema, renderDbList, renderDbImport } from "./schema.js";
import { renderTemplateEditor } from "./tpleditor.js";

const main = $("#main");
const state = { spaces: [], space: null, tree: [], byId: new Map(), kids: new Map(), pageId: null, ready: Promise.resolve(), editor: null, editorHash: "", cleanup: null, collapsed: new Set(JSON.parse(localStorage.getItem("collapsed") || "[]")) };

// ---------- Espaces et arborescence ----------
async function loadSpaces() {
  state.spaces = await api("/api/spaces");
  const saved = +localStorage.getItem("space");
  if (!state.space || !state.spaces.some((s) => s.id === state.space)) state.space = (state.spaces.find((s) => s.id === saved) || state.spaces[0])?.id || null;
  $("#space-select").innerHTML = state.spaces.map((s) => `<option value="${s.id}">${esc(s.name)}</option>`).join("");
  if (state.space) $("#space-select").value = state.space;
}
async function loadTree() {
  const space = state.space;
  const tree = space ? await api(`/api/spaces/${space}/tree`) : [];
  if (space !== state.space) return; // l'espace a changé entre-temps : un autre chargement est en cours
  state.tree = tree;
  state.byId = new Map(); state.kids = new Map(); counts.clear();
  for (const p of tree) {
    state.byId.set(p.id, p);
    const k = p.parent_id ?? 0, list = state.kids.get(k);
    if (list) list.push(p); else state.kids.set(k, [p]);
  }
  renderTree();
}
const kidsOf = (id) => state.kids.get(id) || [];
const saveCollapsed = () => localStorage.setItem("collapsed", JSON.stringify([...state.collapsed]));
// ---------- Thème de l'application (propre à chaque poste) ----------
// « verre » : thème d'origine (barre du haut + arborescence). « doux » : blanc cassé en relief,
// un seul menu latéral (navigation, recherche, espaces, réglages), repliable, avec mode nuit.
const SEARCH_PH = $("#search").placeholder;
function appTheme() { return localStorage.getItem("theme") === "doux" ? "doux" : "verre"; }
function isCollapsed() { return document.documentElement.classList.contains("m-col"); }
function setCollapsed(on) { localStorage.setItem("menuCol", on ? "1" : "0"); applyTheme(); }
function applyTheme() {
  const doux = appTheme() === "doux", cl = document.documentElement.classList;
  cl.toggle("th-doux", doux);
  cl.toggle("nuit", doux && localStorage.getItem("nuit") === "1");
  cl.toggle("m-col", doux && localStorage.getItem("menuCol") === "1");
  $("#nuit-btn").setAttribute("aria-pressed", String(cl.contains("nuit")));
  if (doux) {
    // Les éléments de la barre du haut rejoignent le menu latéral (mêmes boutons, mêmes actions)
    $("#brand-slot").append($("#brand")); $("#back-slot").append($("#back"));
    $("#search-slot").append($("#search-wrap")); $("#nav-slot").append($("#mainnav"));
    $("#foot-slot").append($("#settings")); $("#user-row").append($("#user-chip"), $("#quit"));
    $("#search").placeholder = "Rechercher…   Ctrl+K";
  } else {
    $("#topbar").append(...["#brand", "#back", "#mainnav", "#search-wrap", "#user-chip", "#settings", "#quit"].map((x) => $(x)));
    $("#search").placeholder = SEARCH_PH;
  }
}
applyTheme();
$("#menu-col").onclick = () => setCollapsed(!isCollapsed());
$("#menu-spaces").onclick = () => { if (isCollapsed()) setCollapsed(false); };
$("#menu-search").onclick = () => { setCollapsed(false); $("#search").focus(); };
$("#nuit-btn").onclick = () => { localStorage.setItem("nuit", localStorage.getItem("nuit") === "1" ? "0" : "1"); applyTheme(); };

// ---------- Personnalisation du menu (propre à chaque poste) ----------
const MENU_DEFAULT = { code: "below", dot: true, wrap: false, size: "normal", add: true };
function menuPrefs() { return { ...MENU_DEFAULT, ...JSON.parse(localStorage.getItem("menuPrefs") || "{}") }; }
function resetSideWidth() { localStorage.setItem("sideWidth", "0"); applyMenuPrefs(); }
function applyMenuPrefs() {
  const m = menuPrefs(), sb = $("#sidebar");
  sb.classList.toggle("m-wrap", !!m.wrap); sb.classList.toggle("m-nodot", !m.dot); sb.classList.toggle("m-noadd", !m.add);
  sb.classList.toggle("m-compact", m.size === "compact"); sb.classList.toggle("m-large", m.size === "large");
  const w = +localStorage.getItem("sideWidth");
  sb.style.width = w ? `${Math.min(700, Math.max(200, w))}px` : "";
}
// Bord du menu : glisser pour l'élargir ou le rétrécir, double-clic pour revenir à la largeur d'origine
(function sideResizer() {
  const sb = $("#sidebar"), gr = h(`<div class="side-resizer" title="Glisser pour élargir ou rétrécir le menu (double-clic : largeur d'origine)"></div>`);
  sb.appendChild(gr);
  gr.addEventListener("mousedown", (e) => {
    e.preventDefault();
    const x0 = e.clientX, w0 = sb.getBoundingClientRect().width;
    document.body.classList.add("resizing");
    const move = (ev) => { const w = Math.min(700, Math.max(200, w0 + ev.clientX - x0)); sb.style.width = w + "px"; localStorage.setItem("sideWidth", Math.round(w)); };
    const up = () => { document.removeEventListener("mousemove", move); document.removeEventListener("mouseup", up); document.body.classList.remove("resizing"); };
    document.addEventListener("mousemove", move); document.addEventListener("mouseup", up);
  });
  gr.ondblclick = resetSideWidth;
})();
applyMenuPrefs();

/** Menu des pages : construit en une seule fois ; les clics et glissers sont suivis sur le menu entier (voir plus bas). */
function renderTree() {
  const mp = menuPrefs(), filter = fold($("#tree-filter").value.trim());
  // Avec un filtre : les pages trouvées et leurs parents
  const shown = filter ? new Set() : null;
  if (filter) for (const p of state.tree) {
    if (!fold(p.title).includes(filter) && !fold(p.code).includes(filter)) continue;
    for (let x = p; x && !shown.has(x.id); x = state.byId.get(x.parent_id)) shown.add(x.id);
  }
  $("#tree").innerHTML = state.tree.length ? kidsOf(0).map((p) => branchHtml(p, mp, shown)).join("") : `<p class="empty-hint" style="padding:10px">Aucune page. Créez-en une avec « + Page » ou importez un fichier Copilot.</p>`;
}
/** Une ligne du menu et, si elle est dépliée, tout ce qu'elle contient. `shown` : pages retenues par le filtre. */
function branchHtml(p, mp, shown = null) {
  if (shown && !shown.has(p.id)) return "";
  const kids = kidsOf(p.id), open = !!shown || !state.collapsed.has(p.id);
  return (p.kind === "dossier" ? folderHtml(p, kids.length, open) : pageItemHtml(p, kids.length, open, mp))
    + (kids.length && open ? `<div class="tree-children">${kids.map((k) => branchHtml(k, mp, shown)).join("")}</div>` : "");
}
function pageItemHtml(p, kids, open, mp) {
  const code = p.code ? `<small class="code mono">${esc(p.code)}</small>` : "", below = code && mp.code === "below", ext = p.kind === "fichier" ? fileExt(p) : "";
  return `<div class="tree-item ${p.id === state.pageId ? "active" : ""}" draggable="true" data-id="${p.id}" title="${esc(KINDS[p.kind] || "")}${p.code ? " " + esc(p.code) : ""}">
        <span class="tw">${kids ? (open ? "▼" : "▶") : ""}</span>${ext ? `<span class="wbadge ${esc(ext)}">${esc(ext.toUpperCase().slice(0, 1) || "F")}</span>` : `<span class="kdot" style="background:${KIND_COLORS[p.kind] || "#94a3b8"}"></span>`}
        <span class="t ${below ? "two" : ""}"><span class="tt">${esc(p.title)}</span>${below ? code : ""}</span>${mp.code === "side" ? code : ""}
        <button class="btn sm ghost add" title="Ajouter une sous-page">+</button></div>`;
}
/** Page ouverte : ses parents sont dépliés et elle est surlignée, sans reconstruire le menu quand c'est inutile. */
function markPage(id) {
  state.pageId = id;
  let unfolded = false;
  for (let x = state.byId.get(state.byId.get(id)?.parent_id); x; x = state.byId.get(x.parent_id)) if (state.collapsed.delete(x.id)) unfolded = true;
  if (unfolded) { saveCollapsed(); return renderTree(); }
  $$(".tree-item.active", $("#tree")).forEach((el) => el.classList.remove("active"));
  if (id) $(`.tree-item[data-id="${id}"]`, $("#tree"))?.classList.add("active");
}

/** Extension du fichier d'une page « fichier » (docx, xlsx, pdf…), d'après l'arbre. */
function fileExt(p) { return String(p.file || "docx").split(".").pop().toLowerCase().replace(/^doc[xm]?$/, "w").replace(/^xls[xm]?$/, "x").replace(/^ppt[xm]?$/, "p"); }
const spaceOf = (id = state.space) => state.spaces.find((s) => s.id === id);
const isProjectOnDisk = (id = state.space) => !!spaceOf(id)?.meta?.root;
const showDisk = (r) => { if (r && r.disk) toast(r.disk, true); return r; };

// ---------- Dossiers de rangement (libellés du menu, pas des pages) ----------
const counts = new Map(); // nombre de pages par dossier, remis à zéro à chaque chargement de l'arbre
const countIn = (id) => {
  if (!counts.has(id)) counts.set(id, kidsOf(id).reduce((n, x) => n + countIn(x.id) + (x.kind === "dossier" ? 0 : 1), 0));
  return counts.get(id);
};
/** Processus projet : clé, libellé, couleur (cartographie Hutchinson). */
const PROCS = [["lancement", "Lancement", "#f6610e"], ["suivi", "Suivi", "#faba00"], ["execution", "Exécution", "#00863d"], ["surveillance", "Surveillance", "#2980b9"]];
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
function folderHtml(p, kids, open) {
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
function popMenu(anchor, items, ev) {
  document.querySelector(".ctx-menu")?.remove();
  const m = h(`<div class="ctx-menu">${items.map((x, i) => (x === "-" ? "<hr>" : `<button data-i="${i}" class="${x.danger ? "danger" : ""}">${x.label}</button>`)).join("")}</div>`);
  document.body.appendChild(m);
  const r = anchor.getBoundingClientRect();
  m.style.left = `${Math.max(8, Math.min(ev ? ev.clientX : r.right - m.offsetWidth, innerWidth - m.offsetWidth - 8))}px`;
  m.style.top = `${Math.min(ev ? ev.clientY : r.bottom + 4, innerHeight - m.offsetHeight - 8)}px`;
  const close = () => { m.remove(); document.removeEventListener("mousedown", out, true); };
  const out = (e) => { if (!m.contains(e.target)) close(); };
  setTimeout(() => document.addEventListener("mousedown", out, true));
  addEventListener("hashchange", close, { once: true });
  m.onclick = (e) => { const b = e.target.closest("[data-i]"); if (!b) return; close(); items[+b.dataset.i].run(); };
}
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
  await api(`/api/pages/${p.id}`, { method: "DELETE" }); await loadTree();
  if (state.pageId === p.id) location.hash = p.parent_id ? `#/page/${p.parent_id}` : `#/space/${state.space}`;
}
async function viewFolder(page) {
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

// Glisser-déposer : au-dessus / dedans / en dessous
let dragId = null;
// Pendant un glisser, le menu défile tout seul quand la souris approche de son bord haut ou bas
(function treeAutoScroll() {
  const tree = $("#tree");
  let speed = 0, raf = 0;
  const step = () => { if (!speed) { raf = 0; return; } tree.scrollTop += speed; raf = requestAnimationFrame(step); };
  const onOver = (e) => {
    if (!dragId) return;
    const r = tree.getBoundingClientRect(), zone = Math.min(48, r.height / 5);
    const inside = e.clientX >= r.left - 40 && e.clientX <= r.right + 40;
    let v = 0;
    if (inside && e.clientY < r.top + zone) v = -Math.ceil(((r.top + zone - e.clientY) / zone) * 16);
    else if (inside && e.clientY > r.bottom - zone) v = Math.ceil(((e.clientY - (r.bottom - zone)) / zone) * 16);
    if (v) e.preventDefault();
    speed = Math.max(-24, Math.min(24, v));
    if (speed && !raf) raf = requestAnimationFrame(step);
  };
  document.addEventListener("dragover", onOver);
  document.addEventListener("dragend", () => { speed = 0; dragId = null; });
  document.addEventListener("drop", () => { speed = 0; });
})();
(function treeDrag() {
  const tree = $("#tree"), MARKS = ["drop-before", "drop-after", "drop-inside"];
  let over = null, mode = "";
  const mark = (el, m) => {
    if (el === over && m === mode) return;
    over?.classList.remove(...MARKS);
    over = el; mode = m;
    el?.classList.add(`drop-${m}`);
  };
  const target = (e) => { const el = e.target.closest(".tree-item[data-id]"), p = el && state.byId.get(+el.dataset.id); return dragId && p && p.id !== dragId ? { el, p } : null; };
  tree.addEventListener("dragstart", (e) => { const el = e.target.closest?.(".tree-item[data-id]"); if (el) { dragId = +el.dataset.id; e.dataTransfer.effectAllowed = "move"; } });
  tree.addEventListener("dragover", (e) => {
    const t = target(e); if (!t) return mark(null, "");
    e.preventDefault();
    const r = t.el.getBoundingClientRect(), y = (e.clientY - r.top) / r.height;
    mark(t.el, y < 0.28 ? "before" : y > 0.72 ? "after" : "inside");
  });
  tree.addEventListener("dragleave", (e) => { if (!tree.contains(e.relatedTarget)) mark(null, ""); });
  document.addEventListener("dragend", () => mark(null, ""));
  tree.addEventListener("drop", async (e) => {
    const t = target(e), m = mode || "inside", moved = dragId;
    mark(null, ""); dragId = null;
    if (!t) return;
    e.preventDefault();
    const p = t.p, siblings = kidsOf(p.parent_id ?? 0).filter((x) => x.id !== moved);
    const body = m === "inside" ? { space_id: state.space, parent_id: p.id, position: 9999 }
      : { space_id: state.space, parent_id: p.parent_id ?? null, position: siblings.findIndex((x) => x.id === p.id) + (m === "after" ? 1 : 0) };
    try { showDisk(await api(`/api/pages/${moved}/move`, { method: "POST", json: body })); if (m === "inside" && state.collapsed.delete(p.id)) saveCollapsed(); await loadTree(); }
    catch (err) { toast(err.message, true); }
  });
})();
// Un fichier lâché à côté d'une zone prévue ne doit pas remplacer l'application par ce fichier
for (const ev of ["dragover", "drop"]) document.addEventListener(ev, (e) => {
  if (e.defaultPrevented || ![...(e.dataTransfer?.types || [])].includes("Files")) return;
  e.preventDefault(); if (ev === "dragover") e.dataTransfer.dropEffect = "none";
});

$("#space-select").onchange = async (e) => { state.space = +e.target.value; localStorage.setItem("space", state.space); await loadTree(); location.hash = `#/space/${state.space}`; };
$("#tree-filter").oninput = renderTree;
$("#new-page").onclick = () => newPageDialog({ parent_id: state.tree.some((p) => p.id === state.pageId && p.kind === "dossier") ? state.pageId : null });
$("#space-menu").onclick = () => spaceDialog();

function spaceDialog() {
  const sp = state.spaces.find((s) => s.id === state.space);
  const meta = sp?.meta || {};
  const m = modal({
    title: "Espaces de documentation", wide: true,
    body: `<p style="margin-top:0;color:var(--muted)">Un espace regroupe une arborescence de pages : la <b>documentation Silver</b> (fonctionnement du logiciel) ou un <b>projet</b> d'un site (ex. « Migration ERP département CYCLING »), rangé selon le processus projet.</p>
      ${sp ? `<div class="sp-box"><label class="lbl">Espace actuel</label><div class="row"><input class="input" data-n value="${esc(sp.name)}"><input type="color" data-c value="${esc(sp.color)}" style="width:44px;height:36px;border:0"></div>
        <div class="row" style="margin-top:8px">
          <div><label class="lbl">Type</label><select class="input" data-ty><option value="doc">Documentation Silver</option><option value="projet" ${meta.type === "projet" ? "selected" : ""}>Projet</option></select></div>
          <div class="grow"><label class="lbl">Site (cartouche)</label><input class="input" data-site value="${esc(meta.site || "")}" placeholder="ex. DCI / BRI"></div>
          <div class="grow"><label class="lbl">Nature</label><input class="input" data-nat value="${esc(meta.nature || "")}" placeholder="Silver"></div>
          <div class="grow"><label class="lbl">Destination</label><input class="input" data-dest value="${esc(meta.destination || "")}" placeholder="${meta.type === "projet" ? "Gestion de projet" : "Documentation Silver"}"></div></div>
        ${rootField("cur", meta.root || "", meta.url || "")}
        <div class="row" style="margin-top:10px"><button class="btn primary" data-ren>Enregistrer</button><button class="btn" data-tree title="Ajoute les dossiers Lancement, Suivi, Exécution, Surveillance et leurs sous-processus (les dossiers existants sont gardés)">🗂 Ajouter l'arborescence du processus</button><span class="grow"></span><button class="btn danger" data-del>Supprimer l'espace</button></div></div>` : ""}
      <div class="sp-box"><label class="lbl">Nouvel espace</label>
        <div class="row"><input class="input grow" data-new placeholder="Nom (ex. Migration ERP CYCLING)">
          <select class="input" data-nty style="width:auto"><option value="projet">Projet (arborescence du processus)</option><option value="doc">Documentation Silver</option></select></div>
        <div class="row" style="margin-top:8px"><input class="input" data-nsite placeholder="Site (ex. DCI / BRI)"><input class="input" data-nnat placeholder="Nature (Silver)"></div>
        <div data-nroot>${rootField("new", "", "")}</div>
        <div class="row" style="margin-top:8px"><span class="grow"></span><button class="btn primary" data-add>Créer</button></div></div>`,
  });
  wireRootField(m.el, "cur"); wireRootField(m.el, "new");
  $("[data-nty]", m.el).onchange = () => ($("[data-nroot]", m.el).style.display = $("[data-nty]", m.el).value === "projet" ? "" : "none");
  $("[data-add]", m.el).onclick = async () => {
    const name = $("[data-new]", m.el).value.trim(); if (!name) return $("[data-new]", m.el).focus();
    const type = $("[data-nty]", m.el).value;
    const root = type === "projet" ? rootValue(m.el, "new") : {};
    const r = await api("/api/spaces", { method: "POST", json: { name, color: type === "projet" ? "#00863d" : "#2563eb", meta: { type, site: $("[data-nsite]", m.el).value, nature: $("[data-nnat]", m.el).value, ...root }, process_tree: type === "projet" } });
    state.space = r.id; localStorage.setItem("space", r.id); m.close(); await loadSpaces(); await loadTree(); location.hash = `#/space/${r.id}`;
    if (r.disk) toast(r.disk, true);
    else if (type === "projet") toast(root.root ? "Projet créé : l'arborescence du processus est aussi créée dans le dossier Teams" : "Projet créé avec l'arborescence du processus");
  };
  if (sp) {
    const metaNow = () => ({ ...meta, type: $("[data-ty]", m.el).value, site: $("[data-site]", m.el).value, nature: $("[data-nat]", m.el).value, destination: $("[data-dest]", m.el).value, root: "", url: "", ...rootValue(m.el, "cur") });
    $("[data-ren]", m.el).onclick = async () => {
      const r = await api(`/api/spaces/${sp.id}`, { method: "PUT", json: { name: $("[data-n]", m.el).value, description: sp.description, color: $("[data-c]", m.el).value, meta: metaNow() } });
      m.close(); await loadSpaces(); await loadTree(); toast(r.disk || "Espace enregistré", !!r.disk); route();
    };
    $("[data-tree]", m.el).onclick = async () => {
      const r = await api(`/api/spaces/${sp.id}/process-tree`, { method: "POST" });
      await loadTree(); toast(r.disk || (r.created ? `${r.created} dossier(s) du processus ajoutés` : "L'arborescence du processus est déjà complète"), !!r.disk);
    };
    $("[data-del]", m.el).onclick = async () => {
      if (!(await confirmBox(`Supprimer l'espace « ${sp.name} » et toutes ses pages (${sp.pages}) ?`, "Supprimer"))) return;
      await api(`/api/spaces/${sp.id}`, { method: "DELETE" }); state.space = null; m.close(); await loadSpaces(); await loadTree(); location.hash = "#/";
    };
  }
}

/** Champ « Dossier OneDrive / Teams du projet » : bibliothèques synchronisées détectées, Parcourir…, chemin. */
function rootField(key, root, url) {
  return `<div class="root-field" data-rf="${key}"><label class="lbl">Dossier OneDrive / Teams du projet <small style="font-weight:400;color:var(--muted)">(documents Word et dossiers créés dedans ; vide = tout reste dans SilverDoc)</small></label>
    <div class="row"><input class="input grow mono" data-root value="${esc(root)}" placeholder="ex. C:\\Users\\vous\\Hutchinson\\Migration CYCLING - Documents"><button class="btn" data-pick>Parcourir…</button><button class="btn" data-libs title="Équipes Teams synchronisées sur ce PC">☁ Équipes synchronisées</button></div>
    <input type="hidden" data-url value="${esc(url)}"><div class="libs hidden" data-liblist></div></div>`;
}
function wireRootField(root, key) {
  const box = $(`[data-rf="${key}"]`, root); if (!box) return;
  const inp = $("[data-root]", box), url = $("[data-url]", box), list = $("[data-liblist]", box);
  inp.oninput = () => (url.value = "");
  $("[data-pick]", box).onclick = async () => { const d = await pickFolder(inp.value, "Dossier Teams / OneDrive du projet"); if (d) { inp.value = d; url.value = ""; } };
  $("[data-libs]", box).onclick = async () => {
    list.classList.remove("hidden"); list.innerHTML = `<p class="empty-hint">Recherche des équipes synchronisées…</p>`;
    const libs = await api("/api/fs/onedrive").catch(() => []);
    if (!libs.length) { list.innerHTML = `<p class="empty-hint">Aucune bibliothèque Teams synchronisée trouvée. Dans Teams, onglet <b>Fichiers</b>, cliquez <b>Synchroniser</b>, puis réessayez (ou utilisez Parcourir…).</p>`; return; }
    list.innerHTML = libs.map((l, i) => `<button class="lib" data-i="${i}"><b>${esc(l.name)}</b><small class="mono">${esc(l.path)}</small></button>`).join("");
    $$("[data-i]", list).forEach((b) => (b.onclick = async () => {
      const l = libs[+b.dataset.i];
      // Un sous-dossier de l'équipe peut être choisi ensuite avec Parcourir…
      inp.value = l.path; url.value = l.url || ""; list.classList.add("hidden");
    }));
  };
}
function rootValue(root, key) {
  const box = $(`[data-rf="${key}"]`, root); if (!box) return {};
  const r = $("[data-root]", box).value.trim();
  return r ? { root: r, url: $("[data-url]", box).value.trim() } : {};
}

// ---------- Nouvelle page ----------
async function newPageDialog({ parent_id = null, kind = "", code = "", title = "", classic = false } = {}) {
  if (!state.space) return toast("Créez d'abord un espace", true);
  // Projet sur OneDrive : on crée d'abord un vrai document Word (une page SilverDoc reste possible)
  if (!classic && !kind && isProjectOnDisk()) return newDocDialog({ parent_id });
  const templates = await api("/api/templates");
  const parents = state.tree.slice().sort((a, b) => (b.kind === "dossier") - (a.kind === "dossier")).map((p) => `<option value="${p.id}" ${p.id === parent_id ? "selected" : ""}>${p.kind === "dossier" ? "📁 " : ""}${esc(p.title)}</option>`).join("");
  const m = modal({
    title: "Nouvelle page",
    body: `<label class="lbl">Titre</label><input class="input" data-t value="${esc(title)}" placeholder="ex. Saisie des commandes">
      <div class="row"><div class="grow"><label class="lbl">Type</label><select class="input" data-k>${Object.entries(KINDS).filter(([k]) => k !== "fichier").map(([k, l]) => `<option value="${k}">${esc(l)}</option>`).join("")}</select></div>
      <div class="grow"><label class="lbl">Code</label><input class="input mono" data-c value="${esc(code)}" placeholder="ex. VTE010"></div></div>
      <label class="lbl">Sections conseillées</label><select class="input" data-tpl><option value="">Aucune (page libre)</option>${templates.filter((t) => t.kind !== "fichier").map((t) => `<option value="${t.id}" data-kind="${t.kind}">${esc(t.title)}</option>`).join("")}</select>
      <label class="lbl">Placer sous</label><select class="input" data-p><option value="">(racine de l'espace)</option>${parents}</select>`,
    footer: `<button class="btn primary" data-ok>Créer</button>`,
  });
  const k = $("[data-k]", m.el), tpl = $("[data-tpl]", m.el);
  const syncTpl = () => { const t = templates.find((x) => x.kind === k.value); tpl.value = t ? t.id : ""; };
  k.onchange = syncTpl;
  if (kind) { k.value = kind; syncTpl(); }
  tpl.onchange = () => { const o = tpl.selectedOptions[0]; if (o?.dataset.kind) k.value = o.dataset.kind; };
  setTimeout(() => $("[data-t]", m.el).focus(), 50);
  const ok = async () => {
    const t = $("[data-t]", m.el).value.trim(); if (!t) return toast("Titre obligatoire", true);
    const r = await api("/api/pages", { method: "POST", json: { title: t, kind: k.value, code: $("[data-c]", m.el).value.trim(), space_id: state.space, parent_id: +$("[data-p]", m.el).value || null, template_id: +tpl.value || null, content: { blocks: [], meta: { deps: [], tables: [] } } } });
    m.close(); await loadTree(); location.hash = `#/page/${r.id}/edit`;
  };
  $("[data-ok]", m.el).onclick = ok;
  $("[data-t]", m.el).onkeydown = (e) => { if (e.key === "Enter") ok(); };
}

// ---------- Nouveau document Word (projet sur OneDrive) ----------
const CLASSES = [["C1", "Interne"], ["C2", "Restreint"], ["C3", "Confidentiel"], ["C4", "Secret"]];
const STATUTS = ["Brouillon", "En relecture", "Validé", "Diffusé", "Obsolète"];
const todayFr = () => new Date().toLocaleDateString("fr-FR");
async function newDocDialog({ parent_id = null } = {}) {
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
    title: "Nouveau document", wide: true,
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
  $("[data-classic]", m.el).onclick = () => { m.close(); newPageDialog({ parent_id: +pSel.value || parent_id, classic: true }); };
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

// ---------- Recherche ----------
const search = $("#search"), results = $("#search-results");
let sTimer = null, sSel = 0, sAsked = 0;
search.oninput = () => {
  clearTimeout(sTimer);
  sTimer = setTimeout(async () => {
    const q = search.value.trim();
    const n = ++sAsked;
    if (q.length < 2) return results.classList.add("hidden");
    const rows = await api(`/api/search?q=${encodeURIComponent(q)}`);
    if (n !== sAsked || document.activeElement !== search) return; // une frappe plus récente a pris le relais
    sSel = 0;
    results.innerHTML = rows.length ? rows.map((r, i) => r.type === "page"
      ? `<a href="#/page/${r.id}" class="${i === 0 ? "sel" : ""}"><span class="kind k-${esc(r.kind)}">${esc(SHORT[r.kind] || r.kind)}</span> <b>${esc(r.title)}</b> ${r.code ? `<span class="mono" style="color:var(--muted)">${esc(r.code)}</span>` : ""}<small>${esc(r.space || "")} · ${esc(r.snippet)}</small></a>`
      : `<a href="#/db/${r.db_id}?table=${encodeURIComponent(r.title)}" class="${i === 0 ? "sel" : ""}"><span class="kind k-table">Table</span> <b class="mono">${esc(r.title)}</b><small>${esc(r.snippet)}</small></a>`).join("")
      : `<p style="padding:12px;margin:0;color:var(--muted)">Aucun résultat</p>`;
    results.classList.remove("hidden");
  }, 180);
};
search.onkeydown = (e) => {
  const links = $$("a", results);
  if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); sSel = Math.max(0, Math.min(links.length - 1, sSel + (e.key === "ArrowDown" ? 1 : -1))); links.forEach((l, i) => l.classList.toggle("sel", i === sSel)); }
  if (e.key === "Enter" && links[sSel]) { rememberSearch(links[sSel]); location.hash = links[sSel].getAttribute("href"); results.classList.add("hidden"); search.blur(); }
  if (e.key === "Escape") { results.classList.add("hidden"); search.blur(); }
};
search.onblur = () => setTimeout(() => results.classList.add("hidden"), 200);
// Page ouverte depuis la recherche : le mot cherché y sera encadré
function rememberSearch(a) {
  const m = /^#\/page\/(\d+)/.exec(a?.getAttribute("href") || "");
  state.hl = m ? { id: +m[1], q: search.value.trim() } : null;
}
results.addEventListener("mousedown", (e) => { const a = e.target.closest("a"); if (a) rememberSearch(a); });
/** Encadre le mot cherché dans la page et affiche une barre pour passer d'une occurrence à l'autre. */
function showSearchHits(id) {
  $("#hl-bar")?.remove();
  if (!state.hl || state.hl.id !== id) { state.hl = null; return; }
  const q = state.hl.q, doc = $(".doc", main);
  if (!doc) return;
  const marks = highlightText(doc, q);
  let cur = -1;
  const bar = h(`<div id="hl-bar" class="hl-bar"><span>🔍 « <b>${esc(q)}</b> » : <b data-n>${marks.length ? `${marks.length} occurrence(s)` : "aucune occurrence visible"}</b></span>
    ${marks.length > 1 ? `<button class="btn sm" data-p title="Précédente (Maj+Entrée)">▲</button><button class="btn sm" data-nx title="Suivante (Entrée)">▼</button>` : ""}<button class="btn sm ghost" data-x title="Ne plus encadrer">✕</button></div>`);
  document.body.appendChild(bar);
  const go = (d) => {
    if (!marks.length) return;
    marks[cur]?.classList.remove("cur");
    cur = (cur + d + marks.length) % marks.length;
    marks[cur].classList.add("cur");
    marks[cur].scrollIntoView({ block: "center", behavior: "smooth" });
    $("[data-n]", bar).textContent = `${cur + 1} / ${marks.length}`;
  };
  const clear = () => { marks.forEach((m) => m.replaceWith(document.createTextNode(m.textContent))); doc.normalize(); bar.remove(); state.hl = null; };
  $("[data-p]", bar)?.addEventListener("click", () => go(-1));
  $("[data-nx]", bar)?.addEventListener("click", () => go(1));
  $("[data-x]", bar).onclick = clear;
  setTimeout(() => go(1), 150);
}
document.addEventListener("keydown", (e) => { if ((e.ctrlKey || e.metaKey) && e.key === "k" && !e.target.closest("textarea, .editor input")) { e.preventDefault(); if (isCollapsed()) setCollapsed(false); search.focus(); search.select(); } });

// ---------- Vues ----------
function setNav(name) { $$("#mainnav a").forEach((a) => a.classList.toggle("active", a.dataset.nav === name)); }
/** `canvas` : la vue gère elle-même son défilement (schéma) ; sinon la zone principale défile. */
function showSidebar(on, canvas = false) { $("#sidebar").classList.toggle("hidden", !on); main.classList.toggle("full", canvas); }

// ---------- Navigation : retour à l'écran précédent, fil d'Ariane ----------
const nav = { stack: [], going: null, label: "" }; // going : écran quitté par le bouton Retour
/** Nom lisible de l'écran courant, utilisé par le bouton Retour. */
function setLabel(l) { nav.label = l; const top = nav.stack[nav.stack.length - 1]; if (top) top.label = l; }
function pushNav() {
  const hash = location.hash || "#/";
  // En sortant de l'édition vers la page, l'écran d'édition ne compte pas comme « précédent »
  const top = nav.stack[nav.stack.length - 1];
  if (top && top.hash.endsWith("/edit") && top.hash.slice(0, -5) === hash) nav.stack.pop();
  if (nav.going) { nav.going = null; } else if (nav.stack[nav.stack.length - 1]?.hash !== hash) { nav.stack.push({ hash, label: "" }); if (nav.stack.length > 50) nav.stack.shift(); }
  docLink();
}
/** « Documentation » ramène à la dernière page de doc vue (jamais un template, jamais une page supprimée). */
function docLink(hash) {
  if (hash !== undefined) { if (hash) localStorage.setItem("lastDoc", hash); else localStorage.removeItem("lastDoc"); }
  $('#mainnav a[data-nav="doc"]').setAttribute("href", localStorage.getItem("lastDoc") || "#/");
}
function renderBack() {
  const prev = nav.stack[nav.stack.length - 2];
  const b = $("#back");
  b.classList.toggle("hidden", !prev);
  if (prev) { $("span", b).textContent = prev.label || "Retour"; b.title = `Revenir à : ${prev.label || prev.hash}`; }
}
$("#back").onclick = () => {
  if (nav.stack.length < 2) return;
  nav.going = nav.stack.pop();
  location.hash = nav.stack[nav.stack.length - 1].hash;
};
/** Fil d'Ariane : espace › parents › page courante (tous cliquables sauf le dernier). */
function crumbsHtml(page) {
  const sp = state.spaces.find((x) => x.id === page.space_id);
  const items = [sp ? `<a href="#/space/${sp.id}">🏠 ${esc(sp.name)}</a>` : `<a href="#/">🏠 Accueil</a>`]
    .concat((page.breadcrumb || []).map((c) => `<a href="#/page/${c.id}">${esc(c.title)}</a>`))
    .concat([`<b>${esc(page.title)}</b>`]);
  return `<nav class="ariane">${items.join('<span class="sep">›</span>')}</nav>`;
}

// ---------- Utilisateur et réglages ----------
async function askUser(force = false) {
  if (currentUser() && !force) return;
  return new Promise((res) => {
    const m = modal({ title: "Qui êtes-vous ?", body: `<p style="margin-top:0">Votre nom apparaît dans l'historique des pages et dans les cartouches d'export (« modifié par… »). Il est mémorisé sur ce poste.</p><label class="lbl">Nom</label><input class="input" data-n value="${esc(currentUser())}" placeholder="ex. Nicolas P.">`, footer: `<button class="btn primary" data-ok>Valider</button>`, onClose: res });
    const inp = $("[data-n]", m.el); setTimeout(() => inp.focus(), 50);
    const ok = () => { if (!inp.value.trim()) return toast("Saisissez votre nom", true); setCurrentUser(inp.value); renderUser(); m.close(); };
    $("[data-ok]", m.el).onclick = ok;
    inp.onkeydown = (e) => { if (e.key === "Enter") ok(); };
  });
}
function renderUser() { $("#user-chip").innerHTML = `<span class="avatar">${esc((currentUser() || "?").slice(0, 1).toUpperCase())}</span><span class="name">${esc(currentUser() || "Anonyme")}</span>`; }
$("#user-chip").onclick = () => askUser(true);

/** Logo de la société dans la barre du haut (réglage du cartouche). */
async function renderBrand(conf) {
  conf = conf || (await api("/api/settings/cartouche").catch(() => null))?.conf;
  const logo = $("#brand");
  logo.innerHTML = conf?.logo_id ? `<img src="/api/images/${conf.logo_id}" alt=""><span>SilverDoc</span>` : `📘 <span>SilverDoc</span>`;
}

async function settingsDialog() {
  const { conf } = await api("/api/settings/cartouche");
  const tplName = (await api("/api/settings/template").catch(() => null))?.template?.name || "Cahier des charges";
  let logoId = conf.logo_id || null;
  const m = modal({
    title: "Réglages", wide: true,
    body: `<label class="lbl" style="margin-top:0">Thème de l'application</label>
      <div class="app-th-row">
        <button type="button" class="app-th" data-th="verre"><span class="ath-mini ath-verre"><i></i><b></b><em></em></span><b>Verre lumineux</b><small>Le thème d'origine : barre du haut et arborescence</small></button>
        <button type="button" class="app-th" data-th="doux"><span class="ath-mini ath-doux"><i></i><b></b><em></em></span><b>Doux</b><small>Blanc cassé en relief, un seul menu latéral repliable</small></button>
        <label class="app-th-nuit"><input type="checkbox" data-nuit> Mode nuit <small>(thème Doux)</small></label>
      </div>
      <p class="app-th-note">Propre à ce poste, appliqué tout de suite.</p>
      <div class="set-grid">
        <div><label class="lbl">Template des exports Word et PDF</label>
          <p style="margin:0 0 10px;color:var(--muted)">Un seul modèle, « ${esc(tplName)} » (renommable dans l'éditeur) : couverture, historique, sommaire, cartouche processus et pied de page. Couleurs, logos, textes et position de chaque élément se règlent dans l'éditeur, avec aperçu.</p>
          <button class="btn primary" data-tpl>🎨 Ouvrir l'éditeur du template</button></div>
        <div><label class="lbl">Logo de l'application (barre du haut)</label><label class="logo-box" data-logo-wrap title="Cliquez pour choisir ou changer le logo"><span data-logo></span><input type="file" accept="image/png,image/jpeg" data-lf hidden></label>
          <div class="row" style="margin-top:6px"><button class="btn sm" data-lch>📁 Changer le logo</button><button class="btn sm ghost danger" data-lrm>Retirer le logo</button></div></div>
      </div>`,
    footer: `<button class="btn" data-menu>🧭 Menu</button><button class="btn" data-upd>🔄 Mises à jour</button><span class="grow"></span><button class="btn primary" data-ok>Enregistrer</button>`,
  });
  const renderLogo = () => { $("[data-logo]", m.el).innerHTML = logoId ? `<img src="/api/images/${logoId}" alt=""><small class="logo-hint">Cliquer pour changer</small>` : `<span class="empty-hint">＋ Cliquez pour ajouter un logo (PNG ou JPEG)</span>`; $("[data-lrm]", m.el).disabled = !logoId; };
  $("[data-lch]", m.el).onclick = () => $("[data-lf]", m.el).click();
  $("[data-lf]", m.el).onchange = async (e) => {
    const f = e.target.files[0]; if (!f) return;
    try { logoId = (await uploadImage(f)).id; renderLogo(); } catch (err) { toast(err.message, true); }
  };
  $("[data-lrm]", m.el).onclick = () => { logoId = null; renderLogo(); };
  $("[data-ok]", m.el).onclick = async () => { const c = { ...conf, logo_id: logoId }; await api("/api/settings/cartouche", { method: "PUT", json: c }); m.close(); renderBrand(c); toast("Réglages enregistrés"); };
  $("[data-tpl]", m.el).onclick = () => { m.close(); location.hash = "#/modele"; };
  $("[data-upd]", m.el).onclick = () => { m.close(); updateDialog(); };
  $("[data-menu]", m.el).onclick = () => { m.close(); menuDialog(); };
  renderLogo();
  const renderTh = () => {
    $$("[data-th]", m.el).forEach((b) => b.classList.toggle("on", b.dataset.th === appTheme()));
    const n = $("[data-nuit]", m.el); n.checked = localStorage.getItem("nuit") === "1"; n.disabled = appTheme() !== "doux";
  };
  $$("[data-th]", m.el).forEach((b) => (b.onclick = () => { localStorage.setItem("theme", b.dataset.th); applyTheme(); renderTh(); }));
  $("[data-nuit]", m.el).onchange = (e) => { localStorage.setItem("nuit", e.target.checked ? "1" : "0"); applyTheme(); };
  renderTh();
}
$("#settings").onclick = settingsDialog;

function menuDialog() {
  const m0 = menuPrefs();
  const opt = (k, v, label) => `<label class="mp-opt"><input type="radio" name="${k}" value="${v}" ${String(m0[k]) === v ? "checked" : ""}> ${label}</label>`;
  const chk = (k, label) => `<label class="mp-opt"><input type="checkbox" data-k="${k}" ${m0[k] ? "checked" : ""}> ${label}</label>`;
  const m = modal({
    title: "Réglages : menu de la documentation",
    body: `<p style="margin-top:0;color:var(--muted)">Ces réglages sont propres à ce poste et s'appliquent tout de suite.</p>
      <label class="lbl">Nom du programme (code)</label><div class="mp-row">${opt("code", "below", "En petit sous le titre")}${opt("code", "side", "À droite du titre")}${opt("code", "hide", "Masqué")}</div>
      <label class="lbl">Titres longs</label><div class="mp-row">${opt("wrap", "false", "Coupés avec « … »")}${opt("wrap", "true", "Sur plusieurs lignes")}</div>
      <label class="lbl">Taille du texte</label><div class="mp-row">${opt("size", "compact", "Compacte")}${opt("size", "normal", "Normale")}${opt("size", "large", "Grande")}</div>
      <label class="lbl">Affichage</label><div class="mp-row">${chk("dot", "Pastille de couleur du type de page")}${chk("add", "Bouton « + » de sous-page au survol")}</div>
      <label class="lbl">Largeur du menu</label><div class="mp-row"><span style="color:var(--muted);font-size:13px">Glissez le bord droit du menu pour l'élargir ou le rétrécir.</span><button class="btn sm" data-w>Largeur d'origine</button></div>`,
    footer: `<button class="btn ghost" data-def>Valeurs par défaut</button><span class="grow"></span><button class="btn primary" data-ok>Fermer</button>`,
  });
  const save = () => {
    const v = { code: $("input[name=code]:checked", m.el).value, wrap: $("input[name=wrap]:checked", m.el).value === "true", size: $("input[name=size]:checked", m.el).value };
    $$("[data-k]", m.el).forEach((c) => (v[c.dataset.k] = c.checked));
    localStorage.setItem("menuPrefs", JSON.stringify(v)); applyMenuPrefs(); renderTree();
  };
  $$("input", m.el).forEach((i) => (i.onchange = save));
  $("[data-w]", m.el).onclick = resetSideWidth;
  $("[data-def]", m.el).onclick = () => { localStorage.setItem("menuPrefs", "{}"); resetSideWidth(); renderTree(); m.close(); menuDialog(); };
  $("[data-ok]", m.el).onclick = () => m.close();
}

// ---------- Vie de l'application : signe de vie et fermeture ----------
let closedEl = null;
function showClosed(msg) {
  if (closedEl) return;
  closedEl = h(`<div class="app-closed"><div><div class="ac-ico">📘</div><h2>SilverDoc est fermé</h2><p>${esc(msg)}</p><p class="muted">Pour le rouvrir, lancez SilverDoc depuis ${navigator.platform.startsWith("Mac") ? "le Launchpad ou le dossier Applications" : "le menu Démarrer ou le bureau"}.</p></div></div>`);
  document.body.appendChild(closedEl);
}
let pingFails = 0, quitting = false;
const WIN_ID = Math.random().toString(36).slice(2);
addEventListener("pagehide", () => navigator.sendBeacon("/api/bye", JSON.stringify({ id: WIN_ID })));
async function heartbeat() {
  try {
    const r = await fetch("/api/ping", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ id: WIN_ID }) });
    if (!r.ok) throw new Error();
    pingFails = 0;
    if (closedEl && !quitting) { closedEl.remove(); closedEl = null; } // de nouveau joignable (redémarrage après mise à jour…)
  } catch {
    // Pas de réponse : on réessaie vite avant de conclure (réveil de l'ordinateur, réseau local lent…)
    if (++pingFails >= 4) showClosed("Le programme ne répond plus.");
    else setTimeout(heartbeat, 3000);
  }
}
heartbeat(); setInterval(heartbeat, 20000);
document.addEventListener("visibilitychange", () => document.visibilityState === "visible" && heartbeat());
addEventListener("focus", heartbeat);
$("#quit").onclick = async () => {
  if (!(await confirmBox("Quitter SilverDoc ? Vos modifications enregistrées sont conservées.", "Quitter"))) return;
  quitting = true;
  try { await fetch("/api/quit", { method: "POST" }); } catch { /* déjà arrêté */ }
  showClosed("Vous pouvez fermer cette fenêtre.");
  setTimeout(() => window.close(), 300);
};

// ---------- Mises à jour ----------
const buildLabel = (v) => v ? `${v.version} · compilation ${v.build || "locale"}${v.sha ? ` (${v.sha})` : ""}` : "?";
function setUpdateBadge(on) { $("#settings").classList.toggle("has-update", !!on); $("#settings").title = on ? "Une mise à jour de SilverDoc est disponible" : "Logo, thème, cartouche et mises à jour"; }
async function autoCheckUpdate() {
  try {
    const c = await api("/api/update/config");
    if (!c.has_token || !c.current.platform) return;
    const last = +localStorage.getItem("updCheck") || 0;
    if (Date.now() - last < 6 * 3600e3 && localStorage.getItem("updAvail") !== "1") return;
    localStorage.setItem("updCheck", Date.now());
    const r = await api("/api/update/check");
    localStorage.setItem("updAvail", r.available ? "1" : "0");
    setUpdateBadge(r.available);
    if (r.available) toast("Une nouvelle version de SilverDoc est disponible : ⚙ Réglages › Mises à jour");
  } catch { /* hors ligne : on réessaiera */ }
}
async function updateDialog() {
  const c = await api("/api/update/config");
  const m = modal({
    title: "Mises à jour de SilverDoc",
    body: `<div class="upd-cur"><div><small>Version installée</small><b>${esc(buildLabel(c.current))}</b></div><div data-st class="upd-st"></div></div>
      <p style="margin:14px 0 6px">SilverDoc récupère la dernière version publiée sur GitHub, fait une <b>sauvegarde de la base</b>, remplace le programme et redémarre. Vos données ne sont pas modifiées.</p>
      <details ${c.has_token ? "" : "open"} class="upd-conf"><summary>Connexion au dépôt GitHub ${c.has_token ? "<span class='ok-pill'>jeton enregistré</span>" : "<span class='warn-pill'>jeton à saisir</span>"}</summary>
        <label class="lbl">Dépôt</label><input class="input" data-repo value="${esc(c.repo)}">
        <label class="lbl">Jeton GitHub (lecture seule)</label><input class="input" type="password" data-tok placeholder="${c.has_token ? "•••••••• (laisser vide pour garder le jeton actuel)" : "github_pat_…"}" autocomplete="off">
        <p class="hint">Le dépôt est privé : créez un jeton sur <b>github.com › Settings › Developer settings › Fine-grained tokens</b>, limité au dépôt ${esc(c.repo)}, avec la seule permission <b>Contents : Read-only</b>. Il reste sur ce poste.</p>
        <div class="row"><button class="btn sm" data-save>Enregistrer</button>${c.has_token ? `<button class="btn sm ghost danger" data-rm>Supprimer le jeton</button>` : ""}</div>
      </details>`,
    footer: `<span class="grow"></span><button class="btn" data-chk>Vérifier</button><button class="btn primary" data-inst disabled>Installer et redémarrer</button>`,
  });
  const st = $("[data-st]", m.el), inst = $("[data-inst]", m.el);
  const show = (html, cls = "") => { st.className = `upd-st ${cls}`; st.innerHTML = html; };
  if (!c.current.platform) show("Mise à jour automatique disponible sur Mac et Windows uniquement.", "warn");
  const save = async (token) => { await api("/api/update/config", { method: "PUT", json: { repo: $("[data-repo]", m.el).value, ...(token !== undefined ? { token } : {}) } }); };
  $("[data-save]", m.el).onclick = async () => { try { const t = $("[data-tok]", m.el).value.trim(); await save(t || undefined); toast("Réglages enregistrés"); m.close(); updateDialog(); } catch (e) { toast(e.message, true); } };
  const rm = $("[data-rm]", m.el); if (rm) rm.onclick = async () => { await save(""); m.close(); updateDialog(); };
  const check = async () => {
    show("Recherche de la dernière version…"); inst.disabled = true;
    try {
      const t = $("[data-tok]", m.el).value.trim(); if (t) await save(t);
      const r = await api("/api/update/check");
      localStorage.setItem("updAvail", r.available ? "1" : "0"); setUpdateBadge(r.available);
      const when = r.latest.date ? ` du ${frDate(r.latest.date, true)}` : "";
      if (r.available) { show(`Nouvelle version disponible : <b>compilation ${r.latest.build}</b>${when}`, "new"); inst.disabled = false; }
      else show(`SilverDoc est à jour (dernière publiée : compilation ${r.latest.build || "?"}${when}).`, "ok");
    } catch (e) { show(esc(e.message), "warn"); }
  };
  $("[data-chk]", m.el).onclick = check;
  inst.onclick = async () => {
    inst.disabled = true; show("Téléchargement et installation… (ne fermez pas SilverDoc)");
    try {
      const r = await api("/api/update/install", { method: "POST" });
      if (r.dry_run) return show(`Essai réussi : ${Math.round(r.bytes / 1e6)} Mo prêts, sauvegarde ${esc(r.backup)}`, "ok");
      show("Redémarrage de SilverDoc…");
      const target = r.latest.build;
      for (let i = 0; i < 60; i++) {
        await new Promise((res) => setTimeout(res, 1000));
        try { const v = await api("/api/version"); if (String(v.build) === String(target) || i > 20) { localStorage.setItem("updAvail", "0"); location.reload(); return; } } catch { /* redémarrage en cours */ }
      }
      show("SilverDoc ne répond pas : relancez-le.", "warn");
    } catch (e) { show(esc(e.message), "warn"); inst.disabled = false; }
  };
  if (c.has_token && c.current.platform) check();
}
// Clic droit (ou Alt+clic) sur le logo de la barre : ouvre directement les réglages
$("#brand").addEventListener("contextmenu", (e) => { e.preventDefault(); settingsDialog(); });
$("#brand").addEventListener("click", (e) => { if (e.altKey) { e.preventDefault(); settingsDialog(); } });

async function viewHome() {
  setNav("doc"); showSidebar(true); setLabel("Accueil");
  const sp = state.spaces.find((s) => s.id === state.space);
  const recent = state.tree.slice(0, 0);
  main.innerHTML = `<div class="wrap"><div class="home-hero"><h1>Documentation SilverCS</h1><p style="color:var(--muted);font-size:17px;margin:0">Pages fonctionnelles, programmes, variables d'environnement, paramétrage et schéma de la base, au même endroit.</p></div>
    <div class="cards" style="margin-top:20px">
      ${state.spaces.map((s) => `<a class="card" data-sp="${s.id}" href="#/space/${s.id}" style="border-top:5px solid ${esc(s.color)};color:inherit;text-decoration:none"><h3>${s.meta?.root ? "☁ " : ""}${esc(s.name)}</h3><p>${esc(s.description || (s.meta?.type === "projet" ? `Projet${s.meta.site ? " · " + s.meta.site : ""}` : ""))}</p><small style="color:var(--muted)">${s.pages} élément(s)</small><div class="sp-badges"></div></a>`).join("")}
      <a class="card" href="#/db" style="border-top:5px solid #be185d;color:inherit;text-decoration:none"><h3>🗄️ Bases de données</h3><p>Schéma des tables, relations et chemins de jointure pour Crystal Reports.</p></a>
      <a class="card" href="#/import" style="border-top:5px solid #0f766e;color:inherit;text-decoration:none"><h3>⬆ Import</h3><p>Pages de documentation ou schéma de base de données, à partir d'un fichier produit par Copilot.</p></a>
    </div></div>`;
  void sp; void recent;
  // Projets sur OneDrive : ce qui demande votre attention
  if (state.spaces.some((x) => x.meta?.root)) {
    const ov = await api("/api/files/overview").catch(() => []);
    for (const o of ov) {
      const el = $(`[data-sp="${o.space}"] .sp-badges`, main); if (!el) continue;
      el.innerHTML = [o.root_ok ? "" : `<span class="tag bad">dossier introuvable</span>`, `<span class="tag">${o.docs} document(s)</span>`, o.changed ? `<span class="tag chg">${o.changed} modifié(s)</span>` : "",
        o.locked ? `<span class="tag lock">${o.locked} ouvert(s)</span>` : "", o.statuts["En relecture"] ? `<span class="tag st-enrelecture">${o.statuts["En relecture"]} en relecture</span>` : "", o.to_adopt ? `<span class="tag info">${o.to_adopt} à rattacher</span>` : ""].join("");
    }
  }
}

async function viewSpace(id) {
  setNav("doc"); showSidebar(true);
  if (state.space !== id && spaceOf(id)) { state.space = id; localStorage.setItem("space", id); $("#space-select").value = id; state.ready = loadTree(); }
  await current(state.ready.catch(loadTree));
  markPage(null);
  const sp = state.spaces.find((s) => s.id === id);
  if (!sp) return viewHome();
  docLink(`#/space/${id}`);
  setLabel(sp.name);
  if (sp.meta?.type === "projet") return viewProject(sp);
  const counts = {};
  state.tree.filter((p) => p.kind !== "dossier").forEach((p) => (counts[p.kind] = (counts[p.kind] || 0) + 1));
  main.innerHTML = `<div class="wrap"><div class="home-hero"><h1>${esc(sp.name)}</h1><p style="color:var(--muted)">${esc(sp.description || "")}</p></div>
    <div class="page-actions"><button class="btn primary" data-new>+ Nouvelle page</button>
      <button class="btn" data-x="docx">⬇ Word (tout l'espace)</button><button class="btn" data-x="pdf">⬇ PDF</button><button class="btn" data-x="xlsx">⬇ Excel</button></div>
    <div class="cards" style="margin-top:20px">${Object.entries(counts).map(([k, n]) => `<div class="card"><span class="kind k-${k}">${esc(KINDS[k] || k)}</span><h3>${n}</h3></div>`).join("") || `<p class="empty-hint">Espace vide.</p>`}</div></div>`;
  $("[data-new]", main).onclick = () => newPageDialog();
  $$("[data-x]", main).forEach((b) => (b.onclick = () => exportDoc("space", id, b.dataset.x)));
}

// ---------- Pilotage d'un projet (documents dans OneDrive / Teams) ----------
const fmtTime = (sec) => (sec ? new Date(sec * 1000).toLocaleString("fr-FR", { dateStyle: "short", timeStyle: "short" }) : "—");
const statutClass = (x) => "st-" + fold(x || "Brouillon").replace(/[^a-z]/g, "");
async function viewProject(sp) {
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
      ${STATUTS.slice(0, 4).map((x) => `<div class="kpi ${statutClass(x)}"><b>${n((d) => (d.statut || "Brouillon") === x)}</b><span>${x.toLowerCase()}</span></div>`).join("")}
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
async function viewFile(page) {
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
      try { const x = await api(`/api/pages/${page.id}/file/pdf`, { method: "POST", json: { dir: dir || "" } }); savedToast(x.path); } catch (e) { toast(e.message, true); }
    },
    del: async () => {
      if (!(await confirmBox(`Retirer « ${page.title} » de SilverDoc ? Le fichier reste dans OneDrive / Teams, mais SilverDoc ne le suivra plus.`, "Retirer"))) return;
      await api(`/api/pages/${page.id}`, { method: "DELETE" }); await loadTree();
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

// ---------- Fiche document (cartouche des exports) ----------

/** Bandeau résumé de la fiche, sous le titre de la page. */
async function docStrip(page, host) {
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

function docSheetDialog(page, r) {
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

function newVersionDialog(page, d) {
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

async function viewPage(id) {
  setNav("doc"); showSidebar(true);
  const page = await current(api(`/api/pages/${id}`).catch((e) => { if (/introuvable/i.test(e.message)) return null; throw e; }));
  if (!page) { if (localStorage.getItem("lastDoc") === `#/page/${id}`) docLink(""); main.innerHTML = `<div class="wrap"><h2>Page introuvable</h2></div>`; return; }
  if (page.is_template) { setNav("templates"); if (localStorage.getItem("lastDoc") === `#/page/${id}`) docLink(""); } else docLink(`#/page/${id}`);
  setLabel(page.title);
  if (page.space_id && page.space_id !== state.space) { state.space = page.space_id; localStorage.setItem("space", page.space_id); $("#space-select").value = page.space_id; state.ready = loadTree(); }
  state.pageId = id;
  state.ready.then(() => state.pageId === id && markPage(id)); // le menu suit, sans retarder la page
  main.scrollTop = 0;
  if (page.kind === "dossier" || page.kind === "fichier") await current(state.ready.catch(loadTree)); // ces écrans lisent le menu
  if (page.kind === "dossier") return viewFolder(page);
  if (page.kind === "fichier" && !page.is_template) return viewFile(page);
  state.cleanup = renderPage(main, page, { scroller: main });
  setTimeout(() => showSearchHits(id), 0);
  const doc = $(".doc", main);
  if (!page.is_template) doc.prepend(h(crumbsHtml(page)));
  const actions = h(`<div class="page-actions">
    <button class="btn primary" data-edit>✏️ Modifier</button>
    ${page.is_template ? "" : `<button class="btn" data-sub>+ Sous-page</button>`}
    <button class="btn" data-x="docx">⬇ Word</button><button class="btn" data-x="pdf">⬇ PDF</button><button class="btn" data-x="xlsx">⬇ Excel</button>
    <button class="btn ghost" data-hist>🕘 Historique</button><button class="btn ghost danger" data-del>🗑 Supprimer</button></div>`);
  $(".page-head", doc).appendChild(actions);
  if (!page.is_template) docStrip(page, actions);
  else if (page.kind === "fichier") modelStrip(page, actions);
  $("[data-edit]", actions).onclick = () => (location.hash = `#/page/${id}/edit`);
  const sub = $("[data-sub]", actions); if (sub) sub.onclick = () => newPageDialog({ parent_id: id });
  $$("[data-x]", actions).forEach((b) => (b.onclick = () => exportDoc("page", id, b.dataset.x)));
  $("[data-hist]", actions).onclick = () => historyDialog(page);
  $("[data-del]", actions).onclick = async () => {
    if (!(await confirmBox(`Supprimer « ${page.title} » et ses sous-pages ?`, "Supprimer"))) return;
    await api(`/api/pages/${id}`, { method: "DELETE" }); await loadTree();
    location.hash = page.is_template ? "#/templates" : page.parent_id ? `#/page/${page.parent_id}` : `#/space/${state.space}`;
  };
}

/** Réglages d'un modèle de document Word : type de document, dossier proposé, icône. */
async function modelStrip(page, host) {
  const r = await api(`/api/pages/${page.id}/doc`).catch(() => null); if (!r) return;
  const d = r.doc || {};
  const el = h(`<div class="doc-strip"><span>Modèle de document Word :</span><span class="ds-type">${esc(d.type_doc || "Documentation")}</span>${d.dossier_cible ? `<span>dossier proposé : <b>${esc(d.dossier_cible)}</b></span>` : ""}<span class="grow"></span><button class="btn sm" data-set>⚙ Réglages du modèle</button></div>`);
  host.after(el);
  $("[data-set]", el).onclick = () => {
    const m = modal({ title: `Modèle « ${page.title} »`, body: `<datalist id="dl-types2">${r.types.map((t) => `<option value="${esc(t)}">`).join("")}</datalist>
      <label class="lbl">Type de document (cartouche)</label><input class="input" data-k="type_doc" list="dl-types2" value="${esc(d.type_doc || "")}">
      <label class="lbl">Dossier proposé à la création <small style="font-weight:400;color:var(--muted)">(nom du dossier du projet, ex. Copil)</small></label><input class="input" data-k="dossier_cible" value="${esc(d.dossier_cible || "")}">
      <label class="lbl">Classification par défaut</label><select class="input" data-k="classification"><option value="">C2 - Restreint (défaut)</option>${CLASSES.map(([c, l]) => `<option value="${c}" ${d.classification === c ? "selected" : ""}>${c} - ${l}</option>`).join("")}</select>
      <p style="color:var(--muted);font-size:13px">Les sections se modifient avec « ✏️ Modifier ». Les consignes grisées des sections vides sont écrites en italique dans le document Word, pour guider le rédacteur.</p>`, footer: `<button class="btn primary" data-ok>Enregistrer</button>` });
    $("[data-ok]", m.el).onclick = async () => { const b = {}; $$("[data-k]", m.el).forEach((x) => (b[x.dataset.k] = x.value)); await api(`/api/pages/${page.id}/doc`, { method: "PUT", json: b }); m.close(); route(); };
  };
}

async function viewEdit(id) {
  $("#hl-bar")?.remove(); state.hl = null;
  const page = await current(api(`/api/pages/${id}`));
  if (page.kind === "dossier" || (page.kind === "fichier" && !page.is_template)) return viewPage(id);
  setNav(page.is_template ? "templates" : "doc"); showSidebar(!page.is_template); setLabel(`${page.title} (édition)`);
  await current(state.ready.catch(loadTree)); markPage(id);
  main.scrollTop = 0;
  state.editorHash = location.hash;
  state.editor = openEditor(main, page, {
    onSaved: async () => { state.editor = null; await loadTree(); location.hash = `#/page/${id}`; },
    onCancel: () => { state.editor = null; location.hash = `#/page/${id}`; },
  });
}

async function historyDialog(page) {
  const revs = await api(`/api/pages/${page.id}/revisions`);
  const m = modal({
    title: `Historique — ${page.title}`, wide: true,
    body: `<div class="hist-current">Version actuelle : ${esc(frDate(page.updated_at))}${page.updated_by ? ` par <b>${esc(page.updated_by)}</b>` : ""}</div>` + (revs.length ? `<div class="row" style="align-items:flex-start"><div style="width:300px" data-list>${revs.map((r) => `<div class="tree-item hist-item" data-r="${r.id}"><span class="t">${esc(frDate(r.version_at || r.created_at))}</span><small>${r.author ? esc(r.author) : "auteur inconnu"}</small></div>`).join("")}</div><div class="grow" data-prev style="border-left:1px solid var(--line);padding-left:16px;min-height:300px"><p class="empty-hint">Choisissez une version.</p></div></div>` : `<p class="empty-hint">Aucune version précédente.</p>`),
  });
  $$("[data-r]", m.el).forEach((el) => (el.onclick = async () => {
    $$("[data-r]", m.el).forEach((x) => x.classList.toggle("active", x === el));
    const rev = await api(`/api/revisions/${el.dataset.r}`);
    const { pageHtml } = await import("./viewer.js");
    const prev = $("[data-prev]", m.el);
    prev.innerHTML = `<div class="row" style="margin-bottom:8px"><b class="grow">Version du ${esc(frDate(rev.version_at || rev.created_at))}${rev.author ? ` par ${esc(rev.author)}` : ""}</b><button class="btn primary sm" data-restore>Restaurer cette version</button></div>` + pageHtml({ ...page, title: rev.title, content: rev.content, breadcrumb: [] }, "print");
    $("[data-restore]", prev).onclick = async () => {
      if (!(await confirmBox("Restaurer cette version ? La version actuelle restera dans l'historique.", "Restaurer"))) return;
      await api(`/api/pages/${page.id}`, { method: "PUT", json: { title: rev.title, content: rev.content } });
      m.close(); toast("Version restaurée"); await loadTree(); route();
    };
  }));
}

async function viewTemplates() {
  setNav("templates"); showSidebar(false); setLabel("Templates");
  const list = await current(api("/api/templates"));
  const card = (t) => `<div class="card"><span class="kind k-${esc(t.kind)}">${esc(KINDS[t.kind] || t.kind)}</span><h3>${esc(t.title)}</h3><p>${esc(t.summary || "")}</p>
      <div class="row"><a class="btn sm" href="#/page/${t.id}">Voir</a><a class="btn sm" href="#/page/${t.id}/edit">Modifier</a></div></div>`;
  main.innerHTML = `<div class="wrap"><div class="home-hero"><h1>Templates</h1><p style="color:var(--muted)">Les <b>modèles de documents Word</b> servent à créer les documents des projets (compte-rendu, cahier des charges…) ; les <b>templates de pages</b> donnent la structure des pages de la documentation Silver.</p></div>
    <div class="page-actions"><button class="btn primary" data-new>+ Nouveau template</button></div>
    <h2 class="tpl-sec">📄 Modèles de documents Word (projets)</h2><div class="cards">${list.filter((t) => t.kind === "fichier").map(card).join("") || `<p class="empty-hint">Aucun modèle.</p>`}</div>
    <h2 class="tpl-sec">📘 Templates de pages (documentation Silver)</h2>
    <div class="cards" style="margin-top:18px">${list.filter((t) => t.kind !== "fichier").map((t) => `<div class="card"><span class="kind k-${esc(t.kind)}">${esc(KINDS[t.kind] || t.kind)}</span><h3>${esc(t.title)}</h3><p>${esc(t.summary || "")}</p>
      <div class="row"><a class="btn sm" href="#/page/${t.id}">Voir</a><a class="btn sm" href="#/page/${t.id}/edit">Modifier</a></div></div>`).join("")}</div></div>`;
  $("[data-new]", main).onclick = async () => {
    const m = modal({ title: "Nouveau template", body: `<label class="lbl">Nom</label><input class="input" data-t placeholder="ex. Traitement batch"><label class="lbl">Type des pages créées</label><select class="input" data-k>${Object.entries(KINDS).map(([k, l]) => `<option value="${k}">${esc(l)}</option>`).join("")}</select>`, footer: `<button class="btn primary" data-ok>Créer</button>` });
    $("[data-ok]", m.el).onclick = async () => {
      const t = $("[data-t]", m.el).value.trim(); if (!t) return;
      const r = await api("/api/pages", { method: "POST", json: { title: t, kind: $("[data-k]", m.el).value, is_template: true } });
      m.close(); location.hash = `#/page/${r.id}/edit`;
    };
  };
}

async function viewImport(kind) {
  setNav("import"); showSidebar(false); setLabel(kind === "db" ? "Import de schéma" : "Import de pages");
  main.innerHTML = `<div class="wrap"><div class="home-hero"><h1>⬆ Import</h1><p style="color:var(--muted);margin:0">Que voulez-vous importer ?</p></div>
    <div class="seg-tabs"><a href="#/import/pages" class="${kind === "db" ? "" : "on"}"><b>📄 Pages de documentation</b><small>Menus, programmes, VE, procédures…</small></a><a href="#/import/db" class="${kind === "db" ? "on" : ""}"><b>🗄️ Schéma de base de données</b><small>Tables, colonnes, relations</small></a></div>
    <div data-box></div></div>`;
  const box = $("[data-box]", main);
  if (kind === "db") return renderDbImport(box);
  box.innerHTML = `<p style="color:var(--muted);margin-top:0">1. Donnez la notice à Copilot avec vos sources (code, écrans, explications). 2. Il produit un fichier JSON. 3. Déposez-le ici : les pages sont créées ou mises à jour. Une page existante n'est mise à jour que si c'est <b>la même page</b> (même type, même code <b>et même titre</b>) : un code partagé, comme les onglets d'un écran, crée une nouvelle page sans rien écraser. Toute mise à jour est signalée et demandée avant l'import, et une sauvegarde de la base est faite à chaque import.</p>
    <div class="page-actions"><a class="btn" href="/docs/notice-copilot-pages.md" download>📄 Télécharger la notice Copilot (pages)</a><a class="btn ghost" href="/docs/exemple-pages.json" download>Exemple de fichier</a></div>
    <div class="ed-section">
      <div class="step"><i>1</i>Choisissez le fichier JSON produit par Copilot</div><div data-drop></div>
      <div class="step"><i>1b</i>Images des captures (facultatif) : les fichiers PNG ou JPG cités dans le JSON (<span class="mono">"image": "01-menu.png"</span>)</div><div data-imgs></div><div data-imgcheck class="muted-s"></div>
      <details style="margin-top:8px"><summary style="cursor:pointer;font-size:13px;color:var(--muted)">…ou coller le contenu JSON à la main</summary><textarea class="input mono" rows="10" data-json placeholder='{"format": "silverdoc-pages/1", "pages": [...]}' style="margin-top:6px"></textarea></details>
      <div class="step"><i>2</i>Espace de destination</div>
      <select class="input" style="width:auto" data-space><option value="">Celui indiqué dans le fichier</option>${state.spaces.map((s) => `<option value="${s.id}">${esc(s.name)}</option>`).join("")}</select>
      <div class="step"><i>3</i>Vérifier puis importer</div>
      <div class="row"><button class="btn" data-preview style="font-size:15px;padding:8px 16px">👁 Prévisualiser</button><button class="btn primary" data-run style="font-size:15px;padding:8px 18px">⬆ Importer les pages</button></div>
      <div data-report class="report" style="margin-top:12px"></div></div>`;
  const ta = $("[data-json]", box);
  $("[data-drop]", box).appendChild(fileDrop(".json,application/json", "Fichier de pages (.json)", (text) => { ta.value = text; checkImages(); run(true); }));
  // Images jointes : associées aux captures du JSON par leur nom de fichier
  const imgs = new Map();
  const keyOf = (n) => String(n).split(/[\\/]/).pop().trim().toLowerCase();
  const stem = (n) => keyOf(n).replace(/\.[a-z0-9]+$/, "");
  const findImg = (name) => imgs.get(keyOf(name)) || [...imgs.values()].find((f) => stem(f.name) === stem(name));
  const imageRefs = () => {
    let d; try { d = JSON.parse(ta.value.replace(/^\uFEFF/, "")); } catch { return null; }
    const refs = [];
    for (const p of d.pages || []) {
      if (typeof p.screenshot === "string" && p.screenshot && !p.screenshot.startsWith("data:")) refs.push({ o: p, k: "screenshot", name: p.screenshot, page: p.title });
      for (const sc of p.screenshots || []) if (typeof sc.image === "string" && sc.image && !sc.image.startsWith("data:")) refs.push({ o: sc, k: "image", name: sc.image, page: p.title, id: sc.id });
    }
    return { d, refs };
  };
  const checkImages = () => {
    const r = imageRefs(), out = $("[data-imgcheck]", box);
    if (!r || !r.refs.length) { out.innerHTML = imgs.size ? `${imgs.size} image(s) choisie(s), mais le JSON ne cite aucun nom de fichier d'image.` : ""; return; }
    const ok = r.refs.filter((x) => findImg(x.name)), miss = r.refs.filter((x) => !findImg(x.name));
    const used = new Set(ok.map((x) => findImg(x.name).name));
    const unused = [...imgs.values()].filter((f) => !used.has(f.name));
    out.innerHTML = `🖼 ${r.refs.length} image(s) citée(s) dans le JSON : <b>${ok.length} trouvée(s)</b>${miss.length ? `, <b class="warn-inline">${miss.length} manquante(s)</b> : ${miss.map((x) => `<span class="mono">${esc(x.name)}</span>`).join(", ")} (la capture sera créée vide, à coller ensuite)` : ""}${unused.length ? `<br>Non utilisée(s) : ${unused.map((f) => `<span class="mono">${esc(f.name)}</span>`).join(", ")}` : ""}`;
  };
  const imgDrop = h(`<div class="file-drop" tabindex="0"><div class="fd-icon">🖼</div><div class="fd-main"><b>Images des captures (.png, .jpg)</b><span>Glissez-les ici (plusieurs à la fois) ou <u>cliquez pour les choisir</u></span></div><div class="fd-file hidden"></div><input type="file" accept=".png,.jpg,.jpeg,image/png,image/jpeg" multiple hidden></div>`);
  const addImgs = (files) => {
    for (const f of files) if (/\.(png|jpe?g)$/i.test(f.name)) imgs.set(keyOf(f.name), f);
    const info = $(".fd-file", imgDrop);
    info.classList.toggle("hidden", !imgs.size); imgDrop.classList.toggle("has-file", imgs.size > 0);
    info.innerHTML = `✅ <b>${imgs.size} image(s)</b> <a href="#" data-clear>vider</a>`;
    const clr = $("[data-clear]", info); if (clr) clr.onclick = (e) => { e.preventDefault(); e.stopPropagation(); imgs.clear(); addImgs([]); };
    checkImages();
  };
  const imgInput = $("input", imgDrop);
  imgDrop.onclick = (e) => { if (!e.target.closest("[data-clear]")) imgInput.click(); };
  imgInput.onchange = () => { addImgs(imgInput.files); imgInput.value = ""; };
  imgDrop.ondragover = (e) => { e.preventDefault(); imgDrop.classList.add("over"); };
  imgDrop.ondragleave = () => imgDrop.classList.remove("over");
  imgDrop.ondrop = (e) => { e.preventDefault(); imgDrop.classList.remove("over"); addImgs(e.dataTransfer.files); };
  $("[data-imgs]", box).appendChild(imgDrop);
  ta.addEventListener("input", checkImages);
  const asDataUrl = (f) => new Promise((res, rej) => { const r = new FileReader(); r.onload = () => res(r.result); r.onerror = rej; r.readAsDataURL(f); });
  /** Corps envoyé : le JSON où chaque nom d'image joint est remplacé par l'image elle-même. */
  const body = async () => {
    const r = imageRefs();
    if (!r || !r.refs.some((x) => findImg(x.name))) return ta.value;
    for (const x of r.refs) { const f = findImg(x.name); if (f) x.o[x.k] = await asDataUrl(f); }
    return JSON.stringify(r.d);
  };
  const actionLi = (a) => {
    const upd = a.action === "mise à jour";
    return `<li class="${upd ? "act-upd" : a.action === "création" ? "act-new" : ""}">${upd ? "✏️ <b>Mise à jour de la page existante</b>" : a.action === "création" ? (a.kind === "dossier" ? "📁 Nouveau dossier" : "➕ Nouvelle page") : esc(a.action)} : <b>${esc(a.title)}</b> ${a.kind ? `<span class="kind k-${esc(a.kind)}">${esc(SHORT[a.kind] || a.kind)}</span>` : ""} ${a.code ? `<span class="mono">${esc(a.code)}</span>` : ""}${upd && a.old_title && a.old_title !== a.title ? ` <span class="warn-inline">(renommée, titre actuel : « ${esc(a.old_title)} »)</span>` : ""}${upd && a.page_id ? ` <a href="#/page/${a.page_id}" target="_blank">voir</a>` : ""}</li>`;
  };
  const report = (r, dry) => {
    const upd = r.actions.filter((a) => a.action === "mise à jour").length;
    $("[data-report]", box).innerHTML = `<b>${dry ? "Aperçu (rien n'est encore enregistré)" : "Import terminé"}</b> — ${r.actions.length} action(s)${upd ? ` dont <b class="warn-inline">${upd} mise(s) à jour de pages existantes</b>` : ""}
      <ul class="act-list">${r.actions.map(actionLi).join("")}</ul>
      ${r.warnings.length ? `<ul class="warn-list">${r.warnings.map((w) => `<li>⚠ ${esc(w)}</li>`).join("")}</ul>` : ""}
      ${!dry && r.backup ? `<p class="muted-s">Sauvegarde de la base faite juste avant l'import : <span class="mono">${esc(r.backup)}</span>. L'ancienne version de chaque page mise à jour est aussi dans son historique.</p>` : ""}`;
  };
  const call = async (dry) => {
    const sp = $("[data-space]", box).value;
    return api(`/api/import/pages?dry_run=${dry}${sp ? "&space_id=" + sp : ""}`, { method: "POST", body: await body(), headers: { "Content-Type": "application/json" } });
  };
  const run = async (dry) => {
    if (!ta.value.trim()) return toast("Choisissez d'abord un fichier", true);
    try {
      // Toujours un aperçu d'abord ; une mise à jour de page existante doit être confirmée
      const pre = await call(true);
      report(pre, true);
      if (dry) return;
      const upd = pre.actions.filter((a) => a.action === "mise à jour");
      if (upd.length && !(await confirmBox(`Cet import va MODIFIER ${upd.length} page(s) existante(s) : ${upd.map((a) => `« ${a.old_title || a.title} »`).join(", ")}. Leur version actuelle restera dans l'historique. Continuer ?`, "Mettre à jour ces pages"))) return;
      const r = await call(false);
      report(r, false);
      await loadSpaces(); await loadTree(); toast("Import terminé");
    } catch (e) { $("[data-report]", box).innerHTML = `<p style="color:#b91c1c">❌ ${esc(e.message)}</p>`; }
  };
  $("[data-preview]", box).onclick = () => run(true);
  $("[data-run]", box).onclick = () => run(false);
}

// ---------- Routeur ----------
let lastHash = location.hash, routeNo = 0;
const LEFT = Symbol("écran quitté");
/** Attend une réponse pour l'écran en cours ; si l'on a changé d'écran entre-temps, l'affichage s'arrête là. */
function current(promise) {
  const n = routeNo;
  return promise.then((v) => { if (n !== routeNo) throw LEFT; return v; }, (e) => { throw n === routeNo ? e : LEFT; });
}
async function route() {
  if (state.editor?.isDirty()) {
    if (location.hash === state.editorHash) return; // rien à recharger : on garde la saisie en cours
    if (!confirm("Des modifications ne sont pas enregistrées. Quitter quand même ?")) {
      if (nav.going) { nav.stack.push(nav.going); nav.going = null; }
      history.replaceState(null, "", lastHash); return;
    }
  }
  const n = ++routeNo;
  if (state.editor) { state.editor.cleanup(); state.editor = null; }
  lastHash = location.hash;
  state.cleanup && state.cleanup(); state.cleanup = null;
  $("#hl-bar")?.remove(); if (!/^#\/page\/\d+$/.test(location.hash)) state.hl = null;
  const [path, qs] = location.hash.replace(/^#/, "").split("?");
  const params = new URLSearchParams(qs || "");
  const parts = path.split("/").filter(Boolean);
  if (parts[0] !== "page") state.pageId = null;
  pushNav(); nav.label = "";
  try {
    if (parts[0] === "page" && parts[2] === "edit") await viewEdit(+parts[1]);
    else if (parts[0] === "page") await viewPage(+parts[1]);
    else if (parts[0] === "space") await viewSpace(+parts[1]);
    else if (parts[0] === "templates") await viewTemplates();
    else if (parts[0] === "modele") { setNav(""); showSidebar(false, true); setLabel("Template d'export"); state.cleanup = await renderTemplateEditor(main, current); }
    else if (parts[0] === "import") await viewImport(parts[1]);
    else if (parts[0] === "db" && parts[1]) { setNav("db"); showSidebar(false, true); setLabel("Schéma de la base"); state.cleanup = await renderSchema(main, +parts[1], params, current); }
    else if (parts[0] === "db") { setNav("db"); showSidebar(false); setLabel("Bases de données"); await renderDbList(main, current); }
    else { markPage(null); await viewHome(); }
  } catch (e) {
    if (e === LEFT || n !== routeNo) return;
    console.error(e); main.innerHTML = `<div class="wrap"><h2>Erreur</h2><p>${esc(e.message)}</p></div>`;
  }
  if (n === routeNo) renderBack();
}
window.addEventListener("hashchange", route);
// Filet de sécurité : une action refusée par le serveur est toujours signalée
window.addEventListener("unhandledrejection", (e) => { if (e.reason === LEFT) e.preventDefault(); else if (e.reason?.message) toast(e.reason.message, true); });
window.addEventListener("beforeunload", (e) => { if (state.editor?.isDirty()) { e.preventDefault(); e.returnValue = ""; } });

// Ancienne version : « Documentation » pouvait pointer sur un template ou une page supprimée
async function checkLastDoc() {
  const m = /^#\/page\/(\d+)$/.exec(localStorage.getItem("lastDoc") || "");
  if (!m) return;
  const p = await api(`/api/pages/${m[1]}`).catch(() => null);
  if (!p || p.is_template) docLink("");
}
(async () => { renderUser(); renderBrand(); await loadSpaces(); state.ready = loadTree(); await route(); checkLastDoc(); askUser(); setUpdateBadge(localStorage.getItem("updAvail") === "1"); autoCheckUpdate(); })();
void download;
