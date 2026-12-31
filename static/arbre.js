// Menu des pages : affichage, clics, glisser-déposer.
import { $, $$, KINDS, KIND_COLORS, api, esc, fold, toast } from "./util.js";
import { kidsOf, saveCollapsed, showDisk, state } from "./etat.js";
import { menuPrefs } from "./theme.js";
import { counts, folderHtml } from "./dossiers.js";
import { spaceDialog } from "./espaces.js";
import { newPageDialog } from "./pages.js";

// ---------- Espaces et arborescence ----------
export async function loadSpaces() {
  state.spaces = await api("/api/spaces");
  const saved = +localStorage.getItem("space");
  if (!state.space || !state.spaces.some((s) => s.id === state.space)) state.space = (state.spaces.find((s) => s.id === saved) || state.spaces[0])?.id || null;
  $("#space-select").innerHTML = state.spaces.map((s) => `<option value="${s.id}">${esc(s.name)}</option>`).join("");
  if (state.space) $("#space-select").value = state.space;
}
export async function loadTree() {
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

/** Accès permanent à la vue d'ensemble de l'espace, avec le nombre de documents à valider. */
export function spaceLink() {
  const a = $("#space-home"), sp = state.spaces.find((s) => s.id === state.space);
  a.classList.toggle("hidden", !sp); if (!sp) return;
  const projet = sp.meta?.type === "projet", n = state.tree.filter((p) => p.statut === "En relecture").length;
  const label = projet ? "Vue d'ensemble du projet" : "Accueil de l'espace";
  a.setAttribute("href", `#/space/${sp.id}`); a.dataset.tip = label;
  a.classList.toggle("active", location.hash === `#/space/${sp.id}`);
  $(".nl", a).textContent = label;
  const b = $(".cnt", a); b.textContent = n; b.title = `${n} document(s) à valider`; b.classList.toggle("hidden", !n);
}
/** Menu des pages : construit en une seule fois ; les clics et glissers sont suivis sur le menu entier (voir plus bas). */
export function renderTree() {
  spaceLink();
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
export function branchHtml(p, mp, shown = null) {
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
export function markPage(id) {
  state.pageId = id; spaceLink();
  let unfolded = false;
  for (let x = state.byId.get(state.byId.get(id)?.parent_id); x; x = state.byId.get(x.parent_id)) if (state.collapsed.delete(x.id)) unfolded = true;
  if (unfolded) { saveCollapsed(); return renderTree(); }
  $$(".tree-item.active", $("#tree")).forEach((el) => el.classList.remove("active"));
  if (id) $(`.tree-item[data-id="${id}"]`, $("#tree"))?.classList.add("active");
}

/** Extension du fichier d'une page « fichier » (docx, xlsx, pdf…), d'après l'arbre. */
function fileExt(p) { return String(p.file || "docx").split(".").pop().toLowerCase().replace(/^doc[xm]?$/, "w").replace(/^xls[xm]?$/, "x").replace(/^ppt[xm]?$/, "p"); }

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
