// Application : navigation, arborescence, recherche, pages, templates, import.
import { KINDS, SHORT, KIND_COLORS, api, esc, h, $, $$, toast, modal, confirmBox, exportDoc, download, fileDrop } from "./util.js";
import { renderPage } from "./viewer.js";
import { openEditor } from "./editor.js";
import { renderSchema, renderDbList } from "./schema.js";

const main = $("#main");
const state = { spaces: [], space: null, tree: [], pageId: null, editor: null, cleanup: null, collapsed: new Set(JSON.parse(localStorage.getItem("collapsed") || "[]")) };

// ---------- Espaces et arborescence ----------
async function loadSpaces() {
  state.spaces = await api("/api/spaces");
  const saved = +localStorage.getItem("space");
  if (!state.space || !state.spaces.some((s) => s.id === state.space)) state.space = (state.spaces.find((s) => s.id === saved) || state.spaces[0])?.id || null;
  $("#space-select").innerHTML = state.spaces.map((s) => `<option value="${s.id}">${esc(s.name)}</option>`).join("");
  if (state.space) $("#space-select").value = state.space;
}
async function loadTree() {
  state.tree = state.space ? await api(`/api/spaces/${state.space}/tree`) : [];
  renderTree();
}
function renderTree() {
  const filter = $("#tree-filter").value.trim().toLowerCase();
  const byParent = {};
  state.tree.forEach((p) => (byParent[p.parent_id ?? 0] ||= []).push(p));
  const matches = (p) => !filter || p.title.toLowerCase().includes(filter) || p.code.toLowerCase().includes(filter) || (byParent[p.id] || []).some(matches);
  const build = (parent) => {
    const frag = document.createDocumentFragment();
    for (const p of (byParent[parent] || []).filter(matches)) {
      const kids = byParent[p.id] || [];
      const open = filter || !state.collapsed.has(p.id);
      const it = h(`<div class="tree-item ${p.id === state.pageId ? "active" : ""}" draggable="true" data-id="${p.id}" title="${esc(KINDS[p.kind] || "")}${p.code ? " " + esc(p.code) : ""}">
        <span class="tw">${kids.length ? (open ? "▼" : "▶") : ""}</span><span class="kdot" style="background:${KIND_COLORS[p.kind] || "#94a3b8"}"></span>
        <span class="t">${esc(p.title)}</span>${p.code ? `<small class="mono" style="color:var(--muted);font-size:11px">${esc(p.code)}</small>` : ""}
        <button class="btn sm ghost add" title="Ajouter une sous-page">+</button></div>`);
      $(".tw", it).onclick = (e) => { e.stopPropagation(); state.collapsed.has(p.id) ? state.collapsed.delete(p.id) : state.collapsed.add(p.id); localStorage.setItem("collapsed", JSON.stringify([...state.collapsed])); renderTree(); };
      $(".add", it).onclick = (e) => { e.stopPropagation(); newPageDialog({ parent_id: p.id }); };
      it.onclick = () => (location.hash = `#/page/${p.id}`);
      dragAndDrop(it, p);
      frag.appendChild(it);
      if (kids.length && open) { const c = h(`<div class="tree-children"></div>`); c.appendChild(build(p.id)); frag.appendChild(c); }
    }
    return frag;
  };
  const tree = $("#tree");
  tree.innerHTML = "";
  tree.appendChild(build(0));
  if (!state.tree.length) tree.innerHTML = `<p class="empty-hint" style="padding:10px">Aucune page. Créez-en une avec « + Page » ou importez un fichier Copilot.</p>`;
}

// Glisser-déposer : au-dessus / dedans / en dessous
let dragId = null;
function dragAndDrop(el, p) {
  el.addEventListener("dragstart", (e) => { dragId = p.id; e.dataTransfer.effectAllowed = "move"; });
  el.addEventListener("dragover", (e) => {
    if (!dragId || dragId === p.id) return;
    e.preventDefault();
    const r = el.getBoundingClientRect(), y = (e.clientY - r.top) / r.height;
    el.classList.remove("drop-before", "drop-after", "drop-inside");
    el.classList.add(y < 0.28 ? "drop-before" : y > 0.72 ? "drop-after" : "drop-inside");
  });
  el.addEventListener("dragleave", () => el.classList.remove("drop-before", "drop-after", "drop-inside"));
  el.addEventListener("drop", async (e) => {
    e.preventDefault();
    const mode = el.classList.contains("drop-before") ? "before" : el.classList.contains("drop-after") ? "after" : "inside";
    el.classList.remove("drop-before", "drop-after", "drop-inside");
    const siblings = state.tree.filter((x) => (x.parent_id ?? null) === (p.parent_id ?? null) && x.id !== dragId);
    const body = mode === "inside" ? { space_id: state.space, parent_id: p.id, position: 9999 }
      : { space_id: state.space, parent_id: p.parent_id ?? null, position: siblings.findIndex((x) => x.id === p.id) + (mode === "after" ? 1 : 0) };
    try { await api(`/api/pages/${dragId}/move`, { method: "POST", json: body }); if (mode === "inside") state.collapsed.delete(p.id); await loadTree(); }
    catch (err) { toast(err.message, true); }
    dragId = null;
  });
}

$("#space-select").onchange = async (e) => { state.space = +e.target.value; localStorage.setItem("space", state.space); await loadTree(); location.hash = `#/space/${state.space}`; };
$("#tree-filter").oninput = renderTree;
$("#new-page").onclick = () => newPageDialog({ parent_id: state.pageId && state.tree.some((p) => p.id === state.pageId) ? null : null });
$("#space-menu").onclick = () => spaceDialog();

function spaceDialog() {
  const sp = state.spaces.find((s) => s.id === state.space);
  const m = modal({
    title: "Espaces de documentation",
    body: `<p style="margin-top:0;color:var(--muted)">Un espace regroupe une arborescence de pages (ex. « SilverCS — Ventes », « Procédures internes »).</p>
      ${sp ? `<label class="lbl">Espace actuel</label><div class="row"><input class="input" data-n value="${esc(sp.name)}"><input type="color" data-c value="${esc(sp.color)}" style="width:44px;height:36px;border:0"><button class="btn" data-ren>Renommer</button><button class="btn danger" data-del>Supprimer</button></div>` : ""}
      <label class="lbl">Nouvel espace</label><div class="row"><input class="input" data-new placeholder="Nom"><button class="btn primary" data-add>Créer</button></div>`,
  });
  $("[data-add]", m.el).onclick = async () => {
    const name = $("[data-new]", m.el).value.trim(); if (!name) return;
    const r = await api("/api/spaces", { method: "POST", json: { name } });
    state.space = r.id; localStorage.setItem("space", r.id); m.close(); await loadSpaces(); await loadTree(); location.hash = `#/space/${r.id}`;
  };
  if (sp) {
    $("[data-ren]", m.el).onclick = async () => { await api(`/api/spaces/${sp.id}`, { method: "PUT", json: { name: $("[data-n]", m.el).value, description: sp.description, color: $("[data-c]", m.el).value } }); m.close(); await loadSpaces(); };
    $("[data-del]", m.el).onclick = async () => {
      if (!(await confirmBox(`Supprimer l'espace « ${sp.name} » et toutes ses pages (${sp.pages}) ?`, "Supprimer"))) return;
      await api(`/api/spaces/${sp.id}`, { method: "DELETE" }); state.space = null; m.close(); await loadSpaces(); await loadTree(); location.hash = "#/";
    };
  }
}

// ---------- Nouvelle page ----------
async function newPageDialog({ parent_id = null, kind = "", code = "", title = "" } = {}) {
  if (!state.space) return toast("Créez d'abord un espace", true);
  const templates = await api("/api/templates");
  const parents = state.tree.map((p) => `<option value="${p.id}" ${p.id === parent_id ? "selected" : ""}>${esc(p.title)}</option>`).join("");
  const m = modal({
    title: "Nouvelle page",
    body: `<label class="lbl">Titre</label><input class="input" data-t value="${esc(title)}" placeholder="ex. Saisie des commandes">
      <div class="row"><div class="grow"><label class="lbl">Type</label><select class="input" data-k>${Object.entries(KINDS).map(([k, l]) => `<option value="${k}">${esc(l)}</option>`).join("")}</select></div>
      <div class="grow"><label class="lbl">Code</label><input class="input mono" data-c value="${esc(code)}" placeholder="ex. VTE010"></div></div>
      <label class="lbl">Partir d'un template</label><select class="input" data-tpl><option value="">Page vierge</option>${templates.map((t) => `<option value="${t.id}" data-kind="${t.kind}">${esc(t.title)}</option>`).join("")}</select>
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
    const r = await api("/api/pages", { method: "POST", json: { title: t, kind: k.value, code: $("[data-c]", m.el).value.trim(), space_id: state.space, parent_id: +$("[data-p]", m.el).value || null, template_id: +tpl.value || null } });
    m.close(); await loadTree(); location.hash = `#/page/${r.id}/edit`;
  };
  $("[data-ok]", m.el).onclick = ok;
  $("[data-t]", m.el).onkeydown = (e) => { if (e.key === "Enter") ok(); };
}

// Clic sur une référence non documentée → proposer la création
document.addEventListener("click", (e) => {
  const a = e.target.closest("a.ref.missing");
  if (!a || a.closest(".editor")) return;
  e.preventDefault();
  if (a.dataset.kind === "table") return toast("Cette table n'est pas dans le schéma importé (menu Bases de données).", true);
  newPageDialog({ kind: a.dataset.kind === "page" ? "libre" : a.dataset.kind, code: a.dataset.kind === "page" ? "" : a.dataset.target, title: a.dataset.target });
});

// ---------- Recherche ----------
const search = $("#search"), results = $("#search-results");
let sTimer = null, sSel = 0;
search.oninput = () => {
  clearTimeout(sTimer);
  sTimer = setTimeout(async () => {
    const q = search.value.trim();
    if (q.length < 2) return results.classList.add("hidden");
    const rows = await api(`/api/search?q=${encodeURIComponent(q)}`);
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
  if (e.key === "Enter" && links[sSel]) { location.hash = links[sSel].getAttribute("href"); results.classList.add("hidden"); search.blur(); }
  if (e.key === "Escape") { results.classList.add("hidden"); search.blur(); }
};
search.onblur = () => setTimeout(() => results.classList.add("hidden"), 200);
document.addEventListener("keydown", (e) => { if ((e.ctrlKey || e.metaKey) && e.key === "k" && !e.target.closest("textarea, .editor input")) { e.preventDefault(); search.focus(); search.select(); } });

// ---------- Vues ----------
function setNav(name) { $$("#topbar nav a").forEach((a) => a.classList.toggle("active", a.dataset.nav === name)); }
function showSidebar(on) { $("#sidebar").classList.toggle("hidden", !on); main.classList.toggle("full", !on); }

async function viewHome() {
  setNav("doc"); showSidebar(true);
  const sp = state.spaces.find((s) => s.id === state.space);
  const recent = state.tree.slice(0, 0);
  main.innerHTML = `<div class="wrap"><div class="home-hero"><h1>Documentation SilverCS</h1><p style="color:var(--muted);font-size:17px;margin:0">Pages fonctionnelles, programmes, variables d'environnement, paramétrage et schéma de la base, au même endroit.</p></div>
    <div class="cards" style="margin-top:20px">
      ${state.spaces.map((s) => `<a class="card" href="#/space/${s.id}" style="border-top:5px solid ${esc(s.color)};color:inherit;text-decoration:none"><h3>${esc(s.name)}</h3><p>${esc(s.description || "")}</p><small style="color:var(--muted)">${s.pages} page(s)</small></a>`).join("")}
      <a class="card" href="#/db" style="border-top:5px solid #be185d;color:inherit;text-decoration:none"><h3>🗄️ Bases de données</h3><p>Schéma des tables, relations et chemins de jointure pour Crystal Reports.</p></a>
      <a class="card" href="#/import" style="border-top:5px solid #0f766e;color:inherit;text-decoration:none"><h3>🤖 Import Copilot</h3><p>Générer automatiquement des pages à partir d'un fichier produit par Copilot.</p></a>
    </div></div>`;
  void sp; void recent;
}

async function viewSpace(id) {
  setNav("doc"); showSidebar(true);
  if (state.space !== id) { state.space = id; localStorage.setItem("space", id); $("#space-select").value = id; await loadTree(); }
  const sp = state.spaces.find((s) => s.id === id);
  if (!sp) return viewHome();
  const counts = {};
  state.tree.forEach((p) => (counts[p.kind] = (counts[p.kind] || 0) + 1));
  main.innerHTML = `<div class="wrap"><div class="home-hero"><h1>${esc(sp.name)}</h1><p style="color:var(--muted)">${esc(sp.description || "")}</p></div>
    <div class="page-actions"><button class="btn primary" data-new>+ Nouvelle page</button>
      <button class="btn" data-x="docx">⬇ Word (tout l'espace)</button><button class="btn" data-x="pdf">⬇ PDF</button><button class="btn" data-x="xlsx">⬇ Excel</button></div>
    <div class="cards" style="margin-top:20px">${Object.entries(counts).map(([k, n]) => `<div class="card"><span class="kind k-${k}">${esc(KINDS[k] || k)}</span><h3>${n}</h3></div>`).join("") || `<p class="empty-hint">Espace vide.</p>`}</div></div>`;
  $("[data-new]", main).onclick = () => newPageDialog();
  $$("[data-x]", main).forEach((b) => (b.onclick = () => exportDoc("space", id, b.dataset.x)));
}

async function viewPage(id) {
  setNav("doc"); showSidebar(true);
  const page = await api(`/api/pages/${id}`).catch(() => null);
  if (!page) { main.innerHTML = `<div class="wrap"><h2>Page introuvable</h2></div>`; return; }
  if (page.is_template) setNav("templates");
  if (page.space_id && page.space_id !== state.space) { state.space = page.space_id; localStorage.setItem("space", page.space_id); $("#space-select").value = page.space_id; await loadTree(); }
  state.pageId = id; renderTree();
  // Déplie les parents dans l'arbre
  (page.breadcrumb || []).forEach((c) => state.collapsed.delete(c.id));
  main.scrollTop = 0;
  state.cleanup = renderPage(main, page, { scroller: main });
  const doc = $(".doc", main);
  const actions = h(`<div class="page-actions">
    <button class="btn primary" data-edit>✏️ Modifier</button>
    ${page.is_template ? "" : `<button class="btn" data-sub>+ Sous-page</button>`}
    <button class="btn" data-x="docx">⬇ Word</button><button class="btn" data-x="pdf">⬇ PDF</button><button class="btn" data-x="xlsx">⬇ Excel</button>
    <button class="btn ghost" data-hist>🕘 Historique</button><button class="btn ghost danger" data-del>🗑 Supprimer</button></div>`);
  $(".page-head", doc).appendChild(actions);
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

async function viewEdit(id) {
  const page = await api(`/api/pages/${id}`);
  setNav(page.is_template ? "templates" : "doc"); showSidebar(!page.is_template);
  state.pageId = id; renderTree();
  main.scrollTop = 0;
  state.editor = openEditor(main, page, {
    onSaved: async () => { state.editor = null; await loadTree(); location.hash = `#/page/${id}`; },
    onCancel: () => { state.editor = null; location.hash = `#/page/${id}`; },
  });
}

async function historyDialog(page) {
  const revs = await api(`/api/pages/${page.id}/revisions`);
  const m = modal({
    title: `Historique — ${page.title}`, wide: true,
    body: revs.length ? `<div class="row" style="align-items:flex-start"><div style="width:260px" data-list>${revs.map((r) => `<div class="tree-item" data-r="${r.id}"><span class="t">${esc(r.created_at)} UTC</span></div>`).join("")}</div><div class="grow" data-prev style="border-left:1px solid var(--line);padding-left:16px;min-height:300px"><p class="empty-hint">Choisissez une version.</p></div></div>` : `<p class="empty-hint">Aucune version précédente.</p>`,
  });
  $$("[data-r]", m.el).forEach((el) => (el.onclick = async () => {
    $$("[data-r]", m.el).forEach((x) => x.classList.toggle("active", x === el));
    const rev = await api(`/api/revisions/${el.dataset.r}`);
    const { pageHtml } = await import("./viewer.js");
    const prev = $("[data-prev]", m.el);
    prev.innerHTML = `<div class="row" style="margin-bottom:8px"><b class="grow">Version du ${esc(rev.created_at)} UTC</b><button class="btn primary sm" data-restore>Restaurer cette version</button></div>` + pageHtml({ ...page, title: rev.title, content: rev.content, breadcrumb: [] }, "print");
    $("[data-restore]", prev).onclick = async () => {
      if (!(await confirmBox("Restaurer cette version ? La version actuelle restera dans l'historique.", "Restaurer"))) return;
      await api(`/api/pages/${page.id}`, { method: "PUT", json: { title: rev.title, content: rev.content } });
      m.close(); toast("Version restaurée"); route();
    };
  }));
}

async function viewTemplates() {
  setNav("templates"); showSidebar(false);
  const list = await api("/api/templates");
  main.innerHTML = `<div class="wrap"><div class="home-hero"><h1>Templates de pages</h1><p style="color:var(--muted)">Une page type par sorte d'objet à documenter (menu, VE, programme…). Une nouvelle page peut partir d'un template : elle en copie la structure.</p></div>
    <div class="page-actions"><button class="btn primary" data-new>+ Nouveau template</button></div>
    <div class="cards" style="margin-top:18px">${list.map((t) => `<div class="card"><span class="kind k-${esc(t.kind)}">${esc(KINDS[t.kind] || t.kind)}</span><h3>${esc(t.title)}</h3><p>${esc(t.summary || "")}</p>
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

async function viewImport() {
  setNav("import"); showSidebar(false);
  main.innerHTML = `<div class="wrap"><div class="home-hero"><h1>🤖 Import de documentation générée par Copilot</h1>
    <p style="color:var(--muted)">1. Donnez la notice à Copilot avec vos sources (code, écrans, explications). 2. Il produit un fichier JSON. 3. Déposez-le ici : les pages sont créées ou mises à jour automatiquement. Une page déjà existante (même type + code) est mise à jour <b>sans perdre</b> ses captures ni les zones déjà dessinées.</p></div>
    <div class="page-actions"><a class="btn" href="/docs/notice-copilot-pages.md" download>📄 Télécharger la notice Copilot (pages)</a><a class="btn ghost" href="/docs/exemple-pages.json" download>Exemple de fichier</a></div>
    <div class="ed-section">
      <div class="step"><i>1</i>Choisissez le fichier JSON produit par Copilot</div><div data-drop></div>
      <details style="margin-top:8px"><summary style="cursor:pointer;font-size:13px;color:var(--muted)">…ou coller le contenu JSON à la main</summary><textarea class="input mono" rows="10" data-json placeholder='{"format": "silverdoc-pages/1", "pages": [...]}' style="margin-top:6px"></textarea></details>
      <div class="step"><i>2</i>Espace de destination</div>
      <select class="input" style="width:auto" data-space><option value="">Celui indiqué dans le fichier</option>${state.spaces.map((s) => `<option value="${s.id}">${esc(s.name)}</option>`).join("")}</select>
      <div class="step"><i>3</i>Vérifier puis importer</div>
      <div class="row"><button class="btn" data-preview style="font-size:15px;padding:8px 16px">👁 Prévisualiser</button><button class="btn primary" data-run style="font-size:15px;padding:8px 18px">⬆ Importer les pages</button></div>
      <div data-report class="report" style="margin-top:12px"></div></div></div>`;
  const ta = $("[data-json]", main);
  $("[data-drop]", main).appendChild(fileDrop(".json,application/json", "Fichier de pages (.json)", (text) => { ta.value = text; run(true); }));
  const run = async (dry) => {
    if (!ta.value.trim()) return toast("Choisissez d'abord un fichier", true);
    const sp = $("[data-space]", main).value;
    try {
      const r = await api(`/api/import/pages?dry_run=${dry}${sp ? "&space_id=" + sp : ""}`, { method: "POST", body: ta.value, headers: { "Content-Type": "application/json" } });
      $("[data-report]", main).innerHTML = `<b>${dry ? "Aperçu (rien n'est encore enregistré)" : "Import terminé"}</b> — ${r.actions.length} action(s)
        <ul>${r.actions.map((a) => `<li>${esc(a.action)} : <b>${esc(a.title)}</b> ${a.kind ? `<span class="kind k-${esc(a.kind)}">${esc(SHORT[a.kind] || a.kind)}</span>` : ""} ${a.code ? `<span class="mono">${esc(a.code)}</span>` : ""}</li>`).join("")}</ul>
        ${r.warnings.length ? `<ul class="warn-list">${r.warnings.map((w) => `<li>⚠ ${esc(w)}</li>`).join("")}</ul>` : ""}`;
      if (!dry) { await loadSpaces(); await loadTree(); toast("Import terminé"); }
    } catch (e) { $("[data-report]", main).innerHTML = `<p style="color:#b91c1c">❌ ${esc(e.message)}</p>`; }
  };
  $("[data-preview]", main).onclick = () => run(true);
  $("[data-run]", main).onclick = () => run(false);
}

// ---------- Routeur ----------
let lastHash = location.hash;
async function route() {
  if (state.editor?.isDirty() && !location.hash.endsWith("/edit")) {
    if (!confirm("Des modifications ne sont pas enregistrées. Quitter quand même ?")) { history.replaceState(null, "", lastHash); return; }
  }
  if (state.editor) { state.editor.cleanup(); state.editor = null; }
  lastHash = location.hash;
  state.cleanup && state.cleanup(); state.cleanup = null;
  const [path, qs] = location.hash.replace(/^#/, "").split("?");
  const params = new URLSearchParams(qs || "");
  const parts = path.split("/").filter(Boolean);
  state.pageId = null;
  try {
    if (parts[0] === "page" && parts[2] === "edit") await viewEdit(+parts[1]);
    else if (parts[0] === "page") await viewPage(+parts[1]);
    else if (parts[0] === "space") await viewSpace(+parts[1]);
    else if (parts[0] === "templates") await viewTemplates();
    else if (parts[0] === "import") await viewImport();
    else if (parts[0] === "db" && parts[1]) { setNav("db"); showSidebar(false); state.cleanup = await renderSchema(main, +parts[1], params); }
    else if (parts[0] === "db") { setNav("db"); showSidebar(false); await renderDbList(main); }
    else { renderTree(); await viewHome(); }
  } catch (e) { console.error(e); main.innerHTML = `<div class="wrap"><h2>Erreur</h2><p>${esc(e.message)}</p></div>`; }
}
window.addEventListener("hashchange", route);
window.addEventListener("beforeunload", (e) => { if (state.editor?.isDirty()) { e.preventDefault(); e.returnValue = ""; } });

(async () => { await loadSpaces(); await loadTree(); await route(); })();
void download;
