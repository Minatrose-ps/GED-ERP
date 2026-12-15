// Bases de données : import, schéma visuel (cartes colorées, liens courbes), chemin de jointure.
import { api, esc, h, $, $$, toast, modal, confirmBox, download, KINDS, fileDrop } from "./util.js";

const CARD_W = 230, HEAD = 41, ROW = 21.6, MAX_ROWS = 18;
const ICON = {
  pk: `<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4"><circle cx="7.5" cy="15.5" r="4.5"/><path d="M10.5 12.5 20 3m-4 4 3 3m-6 0 2 2"/></svg>`,
  fk: `<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4"><path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/></svg>`,
  idx: `<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4"><path d="M4 6h16M4 12h10M4 18h6"/></svg>`,
};

// ---------- Liste des bases + import ----------
export async function renderDbList(main) {
  const dbs = await api("/api/dbs");
  main.innerHTML = `<div class="wrap"><div class="home-hero"><h1>🗄️ Bases de données</h1><p style="color:var(--muted)">Schéma des tables et relations, pour comprendre la base et construire vos états Crystal Reports.</p></div>
    <div class="cards">${dbs.map((d) => `<div class="card"><h3>${esc(d.name)}</h3><p>${esc(d.description || d.engine || "")}</p><small style="color:var(--muted)">${d.tables} tables · ${d.relations} relations · importée le ${esc(d.imported_at)}</small>
      <div class="row" style="margin-top:10px"><a class="btn sm primary" href="#/db/${d.id}">Ouvrir le schéma</a><button class="btn sm" data-x="${d.id}">⬇ Excel</button><button class="btn sm ghost danger" data-del="${d.id}" data-name="${esc(d.name)}">🗑</button></div></div>`).join("") || `<p class="empty-hint">Aucune base importée pour l'instant.</p>`}</div>
    <div class="page-actions" style="margin-top:20px"><a class="btn primary" href="#/import/db">⬆ Importer ou mettre à jour un schéma</a></div></div>`;
  $$("[data-x]", main).forEach((b) => (b.onclick = () => download(`/api/export/db/${b.dataset.x}/xlsx`)));
  $$("[data-del]", main).forEach((b) => (b.onclick = async () => {
    if (!(await confirmBox(`Supprimer la base « ${b.dataset.name} » de la documentation (descriptions comprises) ?`, "Supprimer"))) return;
    await api(`/api/dbs/${b.dataset.del}`, { method: "DELETE" }); renderDbList(main);
  }));

}

/** Formulaire d'import d'un schéma (affiché dans l'onglet Import). */
export function renderDbImport(main) {
  main.innerHTML = `<div class="ed-section">
      <p style="margin-top:0">Faites générer le fichier par Copilot avec la notice ci-dessous (elle contient la requête SQL à lui faire écrire). Un ré-import <b>conserve</b> vos descriptions, couleurs et positions.</p>
      <div class="page-actions" style="margin:0 0 10px"><a class="btn" href="/docs/notice-copilot-schema.md" download>📄 Télécharger la notice Copilot (schéma)</a><a class="btn ghost" href="/docs/exemple-schema.json" download>Exemple de fichier</a></div>
      <div class="step"><i>1</i>Choisissez le fichier JSON</div><div data-drop></div>
      <details style="margin-top:8px"><summary style="cursor:pointer;font-size:13px;color:var(--muted)">…ou coller le contenu JSON à la main</summary><textarea class="input mono" rows="8" data-json placeholder='{"format": "silverdoc-schema/1", "database": {...}, "tables": [...]}' style="margin-top:6px"></textarea></details>
      <div class="step"><i>2</i>Mode d'import</div>
      <div class="row"><label style="font-size:14px"><input type="radio" name="mode" value="merge" checked> <b>Fusionner</b> (garde vos descriptions, libellés et positions)</label><label style="font-size:14px"><input type="radio" name="mode" value="replace"> Remplacer entièrement</label></div>
      <div class="step"><i>3</i>Lancer</div>
      <div class="row"><button class="btn primary" data-run style="font-size:15px;padding:8px 18px">⬆ Importer le schéma</button></div><div data-report class="report"></div></div>`;
  const ta = $("[data-json]", main);
  $("[data-drop]", main).appendChild(fileDrop(".json,application/json", "Fichier de schéma (.json)", (text) => {
    ta.value = text;
    try { const d = JSON.parse(text); $("[data-report]", main).innerHTML = `<p>Fichier lu : base <b>${esc(d.database?.name || "?")}</b>, ${(d.tables || []).length} tables. Cliquez sur « Importer le schéma ».</p>`; }
    catch (e) { $("[data-report]", main).innerHTML = `<p style="color:#b91c1c">❌ Ce fichier n'est pas un JSON valide : ${esc(e.message)}</p>`; }
  }));
  $("[data-run]", main).onclick = async () => {
    if (!ta.value.trim()) return toast("Choisissez d'abord un fichier", true);
    const mode = $("input[name=mode]:checked", main).value;
    try {
      const r = await api(`/api/dbs/import?mode=${mode}`, { method: "POST", body: ta.value, headers: { "Content-Type": "application/json" } });
      $("[data-report]", main).innerHTML = `<p>✅ ${r.tables} tables, ${r.columns} colonnes, ${r.relations} relations importées. <a href="#/db/${r.db_id}">Ouvrir le schéma</a></p>${r.warnings.length ? `<ul class="warn-list">${r.warnings.map((w) => `<li>⚠ ${esc(w)}</li>`).join("")}</ul>` : ""}`;
    } catch (e) { $("[data-report]", main).innerHTML = `<p style="color:#b91c1c">❌ ${esc(e.message)}</p>`; }
  };
}

// ---------- Recherche de chemins ----------
/** Une table « de référence » (paramétrage, petite table de codes) : la traverser rapproche des lignes sans vrai lien métier. */
export function isLookup(t) {
  return /param/i.test(t.module || "") || /^PARAM/i.test(t.name);
}

/**
 * Chemins de jointure entre a et b, du plus pertinent au moins pertinent.
 * Coût = nombre de jointures + pénalité quand le chemin « pivote » sur une table parente commune
 * (A → X ← B : on rapproche A et B par une valeur partagée), plus forte si X est une table de paramétrage.
 */
export function findPaths(tables, relations, a, b, maxPaths = 8) {
  const byName = new Map(tables.map((t) => [t.name.toUpperCase(), t]));
  const adj = new Map(tables.map((t) => [t.name.toUpperCase(), []]));
  relations.forEach((r, i) => {
    const f = r.from_table.toUpperCase(), t = r.to_table.toUpperCase();
    if (!adj.has(f) || !adj.has(t) || f === t) return;
    adj.get(f).push({ to: t, rel: i }); adj.get(t).push({ to: f, rel: i });
  });
  const A = a.toUpperCase(), B = b.toUpperCase();
  if (A === B || !adj.has(A) || !adj.has(B)) return [];
  const bfs = (src) => { const d = new Map([[src, 0]]), q = [src]; while (q.length) { const n = q.shift(); for (const e of adj.get(n)) if (!d.has(e.to)) { d.set(e.to, d.get(n) + 1); q.push(e.to); } } return d; };
  const distA = bfs(A);
  if (!distA.has(B)) return [];
  const distB = bfs(B);
  const limit = Math.min(distA.get(B) + 2, 8);
  const out = [];
  const walk = (node, path, rels, seen) => {
    if (out.length >= 400) return;
    if (node === B) { out.push({ nodes: [...path], rels: [...rels] }); return; }
    if (rels.length >= limit) return;
    for (const e of adj.get(node)) {
      if (seen.has(e.to) || rels.length + 1 + (distB.get(e.to) ?? 99) > limit) continue;
      seen.add(e.to); path.push(e.to); rels.push(e.rel);
      walk(e.to, path, rels, seen);
      seen.delete(e.to); path.pop(); rels.pop();
    }
  };
  walk(A, [A], [], new Set([A]));
  for (const p of out) {
    p.pivots = [];
    for (let i = 1; i < p.nodes.length - 1; i++) {
      const x = p.nodes[i], r1 = relations[p.rels[i - 1]], r2 = relations[p.rels[i]];
      if (r1.to_table.toUpperCase() === x && r2.to_table.toUpperCase() === x) p.pivots.push(x);
    }
    p.cost = p.rels.length + p.pivots.reduce((c, x) => c + (isLookup(byName.get(x)) ? 4 : 1), 0);
  }
  out.sort((x, y) => x.cost - y.cost || x.rels.length - y.rels.length);
  return out.slice(0, maxPaths);
}

// ---------- Schéma ----------
export async function renderSchema(main, dbId, params) {
  let S = await api(`/api/dbs/${dbId}`);
  const byName = () => new Map(S.tables.map((t) => [t.name.toUpperCase(), t]));
  let T = byName();
  const view = JSON.parse(localStorage.getItem(`view-${dbId}`) || "null") || { tx: 40, ty: 40, k: 0.9 };
  const hiddenMods = new Set(JSON.parse(localStorage.getItem(`mods-${dbId}`) || "[]"));
  let showLabels = localStorage.getItem("showLabels") === "1";
  let sel = null, pathMode = false, pathStart = null, paths = [], pathIdx = 0, hlCol = null;
  const expanded = new Set();

  main.innerHTML = `<div class="schema">
    <aside class="schema-side"><div class="ss-head">
      <div class="row"><a class="btn sm ghost" href="#/db">←</a><b class="grow">${esc(S.db.name)}</b><button class="btn sm" data-xl title="Export Excel">⬇ Excel</button></div>
      <input class="input" data-q placeholder="Chercher une table ou une colonne">
      <div class="mods" data-mods></div>
      <details><summary style="cursor:pointer;font-size:13px;font-weight:600">🔀 Chemin entre deux tables</summary>
        <div style="display:flex;flex-direction:column;gap:6px;margin-top:6px"><input class="input mono" list="tbl-list" data-pa placeholder="Table de départ"><input class="input mono" list="tbl-list" data-pb placeholder="Table d'arrivée">
        <button class="btn primary sm" data-pgo>Trouver les jointures</button></div></details>
      <datalist id="tbl-list">${S.tables.map((t) => `<option value="${esc(t.name)}">${esc(t.label)}</option>`).join("")}</datalist>
    </div><div class="ss-body" data-side></div></aside>
    <div class="canvas" data-canvas><div class="world" data-world><svg class="links" data-svg width="1" height="1"></svg></div>
      <div class="zoombar">
        <div class="grp"><button data-fit title="Tout afficher">⛶</button><button data-layout title="Réorganiser automatiquement (par module)">✣</button></div>
        <div class="grp"><button data-labels title="Afficher les libellés des champs à la place des noms techniques">Aa Libellés</button></div>
        <div class="grp"><button data-path title="Mode chemin : cliquez 2 tables pour voir comment les joindre">🔀 Chemin</button></div>
        <div class="grp"><button data-zo title="Dézoomer">−</button><span data-zl></span><button data-zi title="Zoomer">+</button></div>
      </div>
      <div class="hint-bar hidden" data-hint></div>
    </div></div>`;
  const canvas = $("[data-canvas]", main), world = $("[data-world]", main), svg = $("[data-svg]", main), side = $("[data-side]", main);
  $("[data-xl]", main).onclick = () => download(`/api/export/db/${dbId}/xlsx`);

  // Colonnes participant à une relation (affichées en priorité, icône lien)
  const fkCols = () => {
    const m = new Map();
    S.relations.forEach((r) => {
      r.from_columns.forEach((c) => m.set(`${r.from_table.toUpperCase()}.${c.toUpperCase()}`, "fk"));
      r.to_columns.forEach((c) => { const k = `${r.to_table.toUpperCase()}.${c.toUpperCase()}`; if (!m.has(k)) m.set(k, "ref"); });
    });
    return m;
  };
  let FK = fkCols();
  const visibleCols = (t) => {
    if (t.columns.length <= MAX_ROWS + 2 || expanded.has(t.id)) return t.columns;
    const key = (c) => c.pk || FK.has(`${t.name.toUpperCase()}.${c.name.toUpperCase()}`) || hlCol === `${t.name}.${c.name}`.toUpperCase();
    const keys = t.columns.filter(key), others = t.columns.filter((c) => !key(c));
    const keep = new Set([...keys, ...others.slice(0, Math.max(0, MAX_ROWS - keys.length))]);
    return t.columns.filter((c) => keep.has(c));
  };
  const cardHeight = (t) => HEAD + visibleCols(t).length * ROW + 8 + (visibleCols(t).length < t.columns.length ? 20 : 0);
  const isHidden = (t) => hiddenMods.has(t.module || "");

  // ---------- Mise en page automatique ----------
  function autoLayout() {
    const mods = [...new Set(S.tables.map((t) => t.module || ""))].sort();
    const adj = new Map(S.tables.map((t) => [t.name.toUpperCase(), new Set()]));
    S.relations.forEach((r) => { adj.get(r.from_table.toUpperCase())?.add(r.to_table.toUpperCase()); adj.get(r.to_table.toUpperCase())?.add(r.from_table.toUpperCase()); });
    let x0 = 0, y0 = 0, rowH = 0;
    // Blocs par module à peu près carrés, rangés en lignes : le plan reste lisible même avec des centaines de tables
    const area = (ts) => ts.reduce((a, t) => a + (CARD_W + 70) * (cardHeight(t) + 50), 0);
    const MAX_W = Math.max(2000, Math.sqrt(area(S.tables)) * 1.5);
    for (const m of mods) {
      // Ordre : parcours en largeur depuis la table la plus connectée, pour garder les tables liées côte à côte
      const ts = S.tables.filter((t) => (t.module || "") === m);
      const left = new Set(ts.map((t) => t.name.toUpperCase())), order = [];
      while (left.size) {
        const start = [...left].sort((a, b) => adj.get(b).size - adj.get(a).size)[0];
        const q = [start]; left.delete(start);
        while (q.length) { const n = q.shift(); order.push(T.get(n)); for (const nb of adj.get(n)) if (left.has(nb)) { left.delete(nb); q.push(nb); } }
      }
      const ncol = Math.max(1, Math.min(order.length, Math.round(Math.sqrt(area(order) * 1.3) / (CARD_W + 70))));
      const w = ncol * (CARD_W + 70);
      if (x0 > 0 && x0 + w > MAX_W) { x0 = 0; y0 += rowH + 150; rowH = 0; }
      const colH = new Array(ncol).fill(y0);
      order.forEach((t) => {
        const c = colH.indexOf(Math.min(...colH));
        t.x = x0 + c * (CARD_W + 70); t.y = colH[c];
        colH[c] += cardHeight(t) + 50;
      });
      rowH = Math.max(rowH, Math.max(...colH) - y0);
      x0 += w + 90;
    }
    saveLayout();
  }
  let saveTimer = null;
  function saveLayout() {
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => api(`/api/dbs/${dbId}/layout`, { method: "PUT", json: { positions: S.tables.map((t) => [t.id, t.x, t.y]) } }).catch(() => {}), 400);
  }
  if (S.tables.some((t) => t.x == null)) autoLayout();

  // ---------- Dessin ----------
  const headHtml = (t) => {
    const main = showLabels && t.label ? t.label : t.name, sub = showLabels && t.label ? t.name : t.label;
    return `<span class="tt ${sub ? "two" : ""}" title="${esc([t.name, t.label].filter(Boolean).join(" — "))}"><b class="${showLabels && t.label ? "" : "mono-n"}">${esc(main)}</b>${sub ? `<small>${esc(sub)}</small>` : ""}</span>`;
  };
  function cardHtml(t) {
    const cols = visibleCols(t), hidden = t.columns.length - cols.length;
    return `<div class="th" data-drag>${headHtml(t)}<span class="menu" title="Détails">⋮</span></div><div class="cols">${cols.map((c) => {
      const k = FK.get(`${t.name.toUpperCase()}.${c.name.toUpperCase()}`);
      const icon = c.pk ? ICON.pk : k === "fk" ? ICON.fk : k === "ref" ? ICON.idx : "";
      const lbl = showLabels && c.label;
      return `<div class="c ${c.pk ? "pk" : ""}" data-col="${esc(c.name.toUpperCase())}" title="${esc([lbl ? c.name : c.label, c.description].filter(Boolean).join(" — ") || "Cliquez pour la fiche du champ")}"><span class="ic">${icon}</span><span class="n ${lbl ? "lbl" : ""}">${esc(lbl ? c.label : c.name)}</span><span class="ty ${k === "fk" ? "fk" : ""}">${esc(c.type)}${c.nullable ? "?" : ""}</span></div>`;
    }).join("")}${hidden > 0 ? `<div class="more" data-more>+ ${hidden} colonne(s)…</div>` : ""}</div>`;
  }
  const cards = new Map();
  function drawCards() {
    $$(".tcard", world).forEach((c) => c.remove()); cards.clear();
    for (const t of S.tables) {
      if (isHidden(t)) continue;
      const el = h(`<div class="tcard" data-t="${esc(t.name.toUpperCase())}" style="left:${t.x}px;top:${t.y}px;border-top-color:${esc(t.color || "#94a3b8")}">${cardHtml(t)}</div>`);
      bindCard(el, t);
      world.appendChild(el); cards.set(t.name.toUpperCase(), el);
    }
    drawModuleTitles(); drawLinks(); applyHighlight();
  }
  // Titre de chaque module au-dessus de son groupe de tables (repère sur les grands schémas)
  function drawModuleTitles() {
    $$(".mod-title", world).forEach((e) => e.remove());
    const groups = new Map();
    for (const t of S.tables) {
      if (isHidden(t) || !t.module) continue;
      const g = groups.get(t.module) || { x: Infinity, y: Infinity, color: t.color, n: 0 };
      g.x = Math.min(g.x, t.x); g.y = Math.min(g.y, t.y); g.n++; groups.set(t.module, g);
    }
    if (groups.size < 2) return;
    groups.forEach((g, m) => world.appendChild(h(`<div class="mod-title" style="left:${g.x}px;top:${g.y - 74}px;color:${esc(g.color || "#475569")}">${esc(m)} <small>${g.n}</small></div>`)));
  }
  function colY(t, colName) {
    const cols = visibleCols(t), i = cols.findIndex((c) => c.name.toUpperCase() === colName.toUpperCase());
    return i < 0 ? t.y + 20 : t.y + HEAD + i * ROW + ROW / 2;
  }
  function linkGeom(r) {
    const A = T.get(r.from_table.toUpperCase()), B = T.get(r.to_table.toUpperCase());
    if (!A || !B || isHidden(A) || isHidden(B)) return null;
    const y1 = colY(A, r.from_columns[0] || ""), y2 = colY(B, r.to_columns[0] || "");
    let x1, x2, d1, d2;
    if (A === B) { x1 = A.x + CARD_W; x2 = x1; d1 = 1; d2 = 1; }
    else if (B.x > A.x + CARD_W + 30) { x1 = A.x + CARD_W; x2 = B.x; d1 = 1; d2 = -1; }
    else if (A.x > B.x + CARD_W + 30) { x1 = A.x; x2 = B.x + CARD_W; d1 = -1; d2 = 1; }
    else { x1 = A.x + CARD_W; x2 = B.x + CARD_W; d1 = 1; d2 = 1; }
    const off = Math.max(45, Math.abs(x2 - x1) / 2);
    return { x1, y1, x2, y2, d1, d2, path: `M${x1},${y1} C${x1 + d1 * off},${y1} ${x2 + d2 * off},${y2} ${x2},${y2}` };
  }
  function drawLinks() {
    let out = "";
    S.relations.forEach((r, i) => {
      const g = linkGeom(r);
      if (!g) return;
      // Patte d'oie côté « plusieurs » (clé étrangère), barre côté « un »
      const fx = g.x1 + g.d1 * 11;
      const crow = r.cardinality === "1-1" ? `M${g.x1 + g.d1 * 7},${g.y1 - 6} L${g.x1 + g.d1 * 7},${g.y1 + 6}` : `M${fx},${g.y1} L${g.x1},${g.y1 - 6} M${fx},${g.y1} L${g.x1},${g.y1} M${fx},${g.y1} L${g.x1},${g.y1 + 6}`;
      const bar = `M${g.x2 + g.d2 * 7},${g.y2 - 6} L${g.x2 + g.d2 * 7},${g.y2 + 6}`;
      out += `<path data-r="${i}" class="${r.kind === "logique" ? "logique" : ""}" d="${g.path}"/><path data-r="${i}" class="crow" d="${crow} ${bar}"/>`;
    });
    svg.innerHTML = out;
    linkEls = new Map();
    svg.querySelectorAll("path").forEach((el) => { const i = +el.dataset.r; if (!linkEls.has(i)) linkEls.set(i, []); linkEls.get(i).push(el); });
    world.classList.toggle("big", S.tables.length > 200);
  }
  let linkEls = new Map();
  function applyView() {
    world.style.transform = `translate(${view.tx}px,${view.ty}px) scale(${view.k})`;
    $("[data-zl]", main).textContent = `${Math.round(view.k * 100)} %`;
    localStorage.setItem(`view-${dbId}`, JSON.stringify(view));
  }
  // Mise en évidence : on ne touche qu'aux éléments qui changent (indispensable avec des centaines de tables)
  let hlCards = [], hlColEls = [], hlLinkEls = [];
  function applyHighlight() {
    const p = paths[pathIdx];
    const pathTables = new Set(p ? p.nodes : []), pathRels = new Set(p ? p.rels : []);
    const neighRels = new Set();
    if (!p && sel) S.relations.forEach((r, i) => { if (r.from_table.toUpperCase() === sel || r.to_table.toUpperCase() === sel) neighRels.add(i); });
    const relsOn = p ? pathRels : neighRels;
    hlCards.forEach((el) => el.classList.remove("sel", "path")); hlColEls.forEach((el) => el.classList.remove("hl")); hlLinkEls.forEach((el) => el.classList.remove("hl"));
    hlCards = []; hlColEls = []; hlLinkEls = [];
    world.classList.toggle("haspath", !!p);
    const mark = (name, cls) => { const el = cards.get(name); if (el) { el.classList.add(cls); hlCards.push(el); } };
    if (p) pathTables.forEach((n) => mark(n, "path")); else if (sel) mark(sel, "sel");
    const hlCols = new Map();
    const addCol = (t, c) => { const k = t.toUpperCase(); if (!hlCols.has(k)) hlCols.set(k, new Set()); hlCols.get(k).add(c.toUpperCase()); };
    relsOn.forEach((i) => { const r = S.relations[i]; r.from_columns.forEach((c) => addCol(r.from_table, c)); r.to_columns.forEach((c) => addCol(r.to_table, c)); (linkEls.get(i) || []).forEach((el) => { el.classList.add("hl"); hlLinkEls.push(el); }); });
    if (hlCol) { const [t, ...c] = hlCol.split("."); addCol(t, c.join(".")); }
    hlCols.forEach((cols, t) => { const el = cards.get(t); if (!el) return; $$(".c", el).forEach((c) => { if (cols.has(c.dataset.col)) { c.classList.add("hl"); hlColEls.push(c); } }); });
  }

  // ---------- Interactions ----------
  function bindCard(el, t) {
    const name = t.name.toUpperCase();
    $("[data-drag]", el).addEventListener("mousedown", (e) => {
      if (e.button !== 0 || e.target.closest(".menu")) return;
      e.stopPropagation();
      const sx = e.clientX, sy = e.clientY, ox = t.x, oy = t.y;
      let moved = false;
      const move = (ev) => {
        const dx = (ev.clientX - sx) / view.k, dy = (ev.clientY - sy) / view.k;
        if (Math.abs(dx) + Math.abs(dy) > 3) moved = true;
        t.x = Math.round(ox + dx); t.y = Math.round(oy + dy);
        el.style.left = t.x + "px"; el.style.top = t.y + "px";
        drawLinks(); applyHighlight();
      };
      const up = (ev) => { document.removeEventListener("mousemove", move); document.removeEventListener("mouseup", up); if (moved) { saveLayout(); drawModuleTitles(); } else clickTable(name, ev); };
      document.addEventListener("mousemove", move); document.addEventListener("mouseup", up);
    });
    el.addEventListener("mousedown", (e) => e.stopPropagation());
    el.addEventListener("click", (e) => {
      if (e.target.closest("[data-drag], [data-more]")) return;
      const row = e.target.closest(".c");
      if (row && !pathMode && !e.shiftKey && !e.ctrlKey && !e.metaKey) { openColumn(t, row.dataset.col, row); return; }
      clickTable(name, e);
    });
    $(".menu", el).onclick = (e) => { e.stopPropagation(); selectTable(name); };
    const more = $("[data-more]", el);
    if (more) more.onclick = (e) => { e.stopPropagation(); expanded.add(t.id); el.innerHTML = cardHtml(t); bindCard(el, t); drawLinks(); applyHighlight(); };
  }

  function clickTable(name, e) {
    if (pathMode || e.shiftKey || e.ctrlKey || e.metaKey) {
      const from = pathMode ? pathStart : sel;
      if (!from || from === name) { pathStart = name; sel = name; paths = []; applyHighlight(); hint(`Départ : ${name}. Cliquez maintenant sur la table d'arrivée.`); return; }
      showPaths(from, name);
      return;
    }
    selectTable(name);
  }
  function hint(msg) { const el = $("[data-hint]", main); el.textContent = msg || ""; el.classList.toggle("hidden", !msg); }

  canvas.addEventListener("mousedown", (e) => {
    if (e.button !== 0 || e.target.closest(".zoombar, .pathbox, .colpop")) return;
    const sx = e.clientX, sy = e.clientY, ox = view.tx, oy = view.ty;
    let moved = false;
    canvas.classList.add("panning");
    const move = (ev) => { view.tx = ox + ev.clientX - sx; view.ty = oy + ev.clientY - sy; if (Math.abs(ev.clientX - sx) + Math.abs(ev.clientY - sy) > 3) moved = true; applyView(); };
    const up = () => {
      document.removeEventListener("mousemove", move); document.removeEventListener("mouseup", up); canvas.classList.remove("panning");
      if (!moved) closeColumn();
      if (!moved && !pathMode) { sel = null; paths = []; hlCol = null; closePathBox(); applyHighlight(); renderSide(); }
    };
    document.addEventListener("mousemove", move); document.addEventListener("mouseup", up);
  });
  canvas.addEventListener("wheel", (e) => {
    if (e.target.closest(".pathbox, .colpop")) return;
    e.preventDefault();
    closeColumn();
    const r = canvas.getBoundingClientRect(), mx = e.clientX - r.left, my = e.clientY - r.top;
    const k = Math.min(2.5, Math.max(0.04, view.k * Math.exp(-e.deltaY * 0.0015)));
    view.tx = mx - ((mx - view.tx) * k) / view.k; view.ty = my - ((my - view.ty) * k) / view.k; view.k = k;
    applyView();
  }, { passive: false });
  const zoomBy = (f) => { const r = canvas.getBoundingClientRect(), mx = r.width / 2, my = r.height / 2, k = Math.min(2.5, Math.max(0.04, view.k * f)); view.tx = mx - ((mx - view.tx) * k) / view.k; view.ty = my - ((my - view.ty) * k) / view.k; view.k = k; applyView(); };
  $("[data-zi]", main).onclick = () => zoomBy(1.2);
  $("[data-zo]", main).onclick = () => zoomBy(1 / 1.2);
  function fit(names) {
    const ts = (names ? names.map((n) => T.get(n)) : S.tables).filter((t) => t && !isHidden(t));
    if (!ts.length) return;
    const x0 = Math.min(...ts.map((t) => t.x)), y0 = Math.min(...ts.map((t) => t.y));
    const x1 = Math.max(...ts.map((t) => t.x + CARD_W)), y1 = Math.max(...ts.map((t) => t.y + cardHeight(t)));
    const r = canvas.getBoundingClientRect(), pad = 60;
    const reserve = paths.length && names ? 470 : 0;
    view.k = Math.min(1.3, Math.max(0.04, Math.min((r.width - reserve - pad * 2) / (x1 - x0), (r.height - pad * 2) / (y1 - y0))));
    view.tx = reserve + pad + ((r.width - reserve - pad * 2) - (x1 - x0) * view.k) / 2 - x0 * view.k;
    view.ty = pad + ((r.height - pad * 2) - (y1 - y0) * view.k) / 2 - y0 * view.k;
    applyView();
  }
  function center(name) {
    const t = T.get(name); if (!t) return;
    const r = canvas.getBoundingClientRect();
    if (view.k < 0.6) view.k = 0.9;
    view.tx = r.width / 2 - (t.x + CARD_W / 2) * view.k; view.ty = r.height / 3 - (t.y + 40) * view.k; applyView();
  }
  $("[data-fit]", main).onclick = () => fit();
  $("[data-layout]", main).onclick = async () => { if (await confirmBox("Réorganiser toutes les tables automatiquement (par module) ? Les positions actuelles seront remplacées.", "Réorganiser")) { autoLayout(); drawCards(); fit(); } };
  $("[data-path]", main).onclick = (e) => {
    pathMode = !pathMode; e.currentTarget.classList.toggle("on", pathMode); pathStart = null;
    hint(pathMode ? "Mode chemin : cliquez sur la table de départ (Maj+clic fonctionne aussi hors de ce mode)." : "");
    if (!pathMode) { paths = []; closePathBox(); applyHighlight(); }
  };

  // ---------- Fiche d'un champ (clic sur une colonne) ----------
  function closeColumn() { $(".colpop", canvas)?.remove(); $$(".c.picked", world).forEach((r) => r.classList.remove("picked")); }
  function openColumn(t, colUpper, rowEl) {
    closeColumn();
    const c = t.columns.find((x) => x.name.toUpperCase() === colUpper);
    if (!c) return;
    rowEl.classList.add("picked");
    const tn = t.name.toUpperCase();
    const rels = S.relations.filter((r) =>
      (r.from_table.toUpperCase() === tn && r.from_columns.some((x) => x.toUpperCase() === colUpper)) ||
      (r.to_table.toUpperCase() === tn && r.to_columns.some((x) => x.toUpperCase() === colUpper)));
    const pop = h(`<div class="colpop"><header><div class="lb" data-lbshow>${esc(c.label || "Libellé non renseigné")}</div><button class="btn sm ghost" data-x>✕</button></header>
      <div class="tech">${esc(t.name)}.${esc(c.name)}</div>
      <div class="tags"><span class="tag">${esc(c.type)}</span>${c.pk ? `<span class="tag" style="background:#fef3c7;color:#92400e">🔑 Clé primaire</span>` : ""}${rels.length ? `<span class="tag" style="background:#fdf2f8;color:#be185d">🔗 ${rels.length} relation(s)</span>` : ""}<span class="tag">${c.nullable ? "Facultatif (NULL)" : "Obligatoire (NOT NULL)"}</span></div>
      <div class="cpb">
        ${rels.map((r) => { const out = r.from_table.toUpperCase() === tn; const other = out ? r.to_table : r.from_table; const oc = out ? r.to_columns.join(", ") : r.from_columns.join(", ");
          return `<div class="rel">${out ? "→" : "←"} <a data-go="${esc(other.toUpperCase())}">${esc(other)}.${esc(oc)}</a>${r.kind === "logique" ? " <small>(logique)</small>" : ""}</div>`; }).join("")}
        <label class="lbl">Libellé</label><input class="input" data-k="label" placeholder="ex. Code mouvement" value="${esc(c.label)}">
        <label class="lbl">Description</label><textarea class="input" rows="3" data-k="description" placeholder="Signification, valeurs possibles…">${esc(c.description)}</textarea>
      </div></div>`);
    canvas.appendChild(pop);
    const cr = canvas.getBoundingClientRect(), rr = rowEl.getBoundingClientRect();
    let x = rr.right - cr.left + 10, y = rr.top - cr.top - 12;
    if (x + 350 > cr.width) x = Math.max(8, rr.left - cr.left - 350);
    pop.style.left = x + "px"; pop.style.top = Math.max(8, Math.min(y, cr.height - pop.offsetHeight - 8)) + "px";
    pop.addEventListener("mousedown", (e) => e.stopPropagation());
    pop.addEventListener("wheel", (e) => e.stopPropagation());
    $("[data-x]", pop).onclick = closeColumn;
    $$("[data-go]", pop).forEach((a) => (a.onclick = () => { closeColumn(); selectTable(a.dataset.go); center(a.dataset.go); }));
    $$("[data-k]", pop).forEach((inp) => (inp.onchange = async () => {
      c[inp.dataset.k] = inp.value.trim();
      await api(`/api/columns/${c.id}`, { method: "PUT", json: { [inp.dataset.k]: c[inp.dataset.k] } });
      if (inp.dataset.k === "label") { $("[data-lbshow]", pop).textContent = c.label || "Libellé non renseigné"; if (showLabels) { const card = cards.get(tn); card.innerHTML = cardHtml(t); bindCard(card, t); applyHighlight(); } }
      if (sel === tn) renderSide();
      toast("Enregistré");
    }));
  }
  $("[data-labels]", main).classList.toggle("on", showLabels);
  $("[data-labels]", main).onclick = (e) => {
    showLabels = !showLabels; localStorage.setItem("showLabels", showLabels ? "1" : "0");
    e.currentTarget.classList.toggle("on", showLabels); closeColumn(); drawCards();
  };

  // ---------- Chemins ----------
  function closePathBox() { $(".pathbox", canvas)?.remove(); }
  function joinSql(p) {
    let sql = `SELECT *\nFROM ${p.nodes[0]}`;
    for (let i = 0; i < p.rels.length; i++) {
      const r = S.relations[p.rels[i]], cur = p.nodes[i + 1], prev = p.nodes[i];
      const fwd = r.from_table.toUpperCase() === prev;
      const conds = r.from_columns.map((fc, j) => fwd ? `${prev}.${fc} = ${cur}.${r.to_columns[j] || fc}` : `${prev}.${r.to_columns[j] || fc} = ${cur}.${fc}`);
      sql += `\n  INNER JOIN ${cur} ON ${conds.join(" AND ")}`;
    }
    return sql;
  }
  function joinLines(p) {
    return p.rels.map((ri) => { const r = S.relations[ri]; return r.from_columns.map((c, j) => `${r.from_table}.${c} → ${r.to_table}.${r.to_columns[j] || c}`).join(" + ") + (r.kind === "logique" ? " (logique)" : ""); });
  }
  function showPaths(a, b) {
    paths = findPaths(S.tables, S.relations, a, b);
    pathIdx = 0; pathStart = null;
    closePathBox();
    const box = h(`<div class="pathbox"><header>🔀 ${esc(a)} → ${esc(b)}<span class="grow"></span><button class="btn sm ghost" data-close>✕</button></header><div class="pb"></div></div>`);
    canvas.appendChild(box);
    box.addEventListener("mousedown", (e) => e.stopPropagation());
    $("[data-close]", box).onclick = () => { paths = []; closePathBox(); applyHighlight(); hint(pathMode ? "Mode chemin : cliquez sur la table de départ." : ""); };
    const draw = () => {
      const pb = $(".pb", box);
      if (!paths.length) { pb.innerHTML = `<p>Aucun lien trouvé entre ces deux tables (même indirect). Vous pouvez déclarer une relation logique depuis la fiche d'une table.</p>`; return; }
      pb.innerHTML = paths.map((p, i) => `<div class="pth ${i === pathIdx ? "on" : ""}" data-i="${i}">
        <div class="chain">${i === 0 ? "⭐ " : ""}${p.nodes.map((n) => `<span class="mono">${esc(n)}</span>`).join(" → ")} <small style="color:var(--muted);font-weight:400">(${p.rels.length} jointure${p.rels.length > 1 ? "s" : ""})</small></div>
        ${p.pivots.length ? `<div style="font-size:12px;color:#b45309;margin-top:3px">⚠ Rapprochement via une table commune (${p.pivots.map(esc).join(", ")}) : les lignes sont reliées par une valeur partagée, pas par un lien direct. Vérifiez que c'est bien ce que vous cherchez.</div>` : ""}
        ${i !== pathIdx ? (() => { const ref = new Set(joinLines(paths[pathIdx])), diff = joinLines(p).filter((l) => !ref.has(l)); return diff.length && diff.length < p.rels.length + 1 ? `<div class="via">via ${diff.map(esc).join(" · ")}</div>` : ""; })() : ""}
        ${i === pathIdx ? `<div class="joins">${joinLines(p).map(esc).join("<br>")}</div><pre>${esc(joinSql(p))}</pre>
          <div style="margin-top:6px;font-size:12.5px;color:var(--ink-2)">Crystal Reports : <i>Base de données › Expert base de données › Liens</i>, ajoutez ${p.nodes.map(esc).join(", ")} et reliez les champs ci-dessus (jointure interne par défaut, externe gauche si la ligne liée peut manquer).</div>
          <div class="row" style="margin-top:6px"><button class="btn sm" data-copy>Copier le SQL</button><button class="btn sm" data-fitp>Cadrer</button></div>` : ""}</div>`).join("");
      $$(".pth", pb).forEach((el) => (el.onclick = (e) => { if (e.target.closest("button")) return; pathIdx = +el.dataset.i; draw(); applyHighlight(); fit(paths[pathIdx].nodes); }));
      const cp = $("[data-copy]", pb); if (cp) cp.onclick = () => { navigator.clipboard.writeText(joinSql(paths[pathIdx])); toast("SQL copié"); };
      const fp = $("[data-fitp]", pb); if (fp) fp.onclick = () => fit(paths[pathIdx].nodes);
    };
    draw();
    hint("");
    applyHighlight();
    if (paths.length) fit(paths[0].nodes);
  }
  $("[data-pgo]", main).onclick = () => {
    const a = $("[data-pa]", main).value.trim().toUpperCase(), b = $("[data-pb]", main).value.trim().toUpperCase();
    if (!T.has(a) || !T.has(b)) return toast("Tables inconnues", true);
    showPaths(a, b);
  };

  // ---------- Panneau latéral ----------
  function renderMods() {
    const mods = [...new Map(S.tables.map((t) => [t.module || "", t.color])).entries()].sort();
    if (mods.length < 2) { $("[data-mods]", main).innerHTML = ""; return; }
    $("[data-mods]", main).innerHTML = mods.map(([m, c]) => `<button data-m="${esc(m)}" class="${hiddenMods.has(m) ? "off" : ""}"><i style="background:${esc(c || "#94a3b8")}"></i>${esc(m || "(sans module)")}</button>`).join("");
    $$("[data-m]", main).forEach((b) => (b.onclick = () => {
      const m = b.dataset.m; hiddenMods.has(m) ? hiddenMods.delete(m) : hiddenMods.add(m);
      localStorage.setItem(`mods-${dbId}`, JSON.stringify([...hiddenMods])); renderMods(); drawCards(); renderSide();
    }));
  }
  function renderSide() {
    if (sel && T.get(sel)) return renderDetail(T.get(sel));
    const q = $("[data-q]", main).value.trim().toUpperCase();
    const list = S.tables.filter((t) => !isHidden(t) && (!q || t.name.toUpperCase().includes(q) || (t.label || "").toUpperCase().includes(q) || t.columns.some((c) => c.name.toUpperCase().includes(q))));
    side.innerHTML = `<div style="font-size:12px;color:var(--muted);margin:4px 0 6px">${list.length} table(s) · Maj+clic sur 2 tables pour voir leur jointure</div>` +
      list.map((t) => `<div class="tl" data-t="${esc(t.name.toUpperCase())}"><span class="kdot" style="background:${esc(t.color || "#94a3b8")}"></span><span class="mono">${esc(t.name)}</span><small>${esc(t.label)}</small></div>`).join("");
    $$(".tl", side).forEach((el) => (el.onclick = () => { selectTable(el.dataset.t); center(el.dataset.t); }));
  }
  async function renderDetail(t) {
    const rels = S.relations.map((r, i) => ({ ...r, i })).filter((r) => r.from_table.toUpperCase() === t.name.toUpperCase() || r.to_table.toUpperCase() === t.name.toUpperCase());
    side.innerHTML = `<div class="tdetail"><div class="row"><button class="btn sm ghost" data-back>← Liste</button><span class="grow"></span><button class="btn sm" data-center>Centrer</button></div>
      <h3 class="mono">${esc(t.name)}</h3>
      <label class="lbl">Libellé</label><input class="input" data-f="label" value="${esc(t.label)}">
      <div class="row"><div class="grow"><label class="lbl">Module</label><input class="input" data-f="module" value="${esc(t.module)}"></div><div><label class="lbl">Couleur</label><input type="color" data-f="color" value="${esc(t.color || "#94a3b8")}" style="width:44px;height:34px;border:0"></div></div>
      <label class="lbl">Description</label><textarea class="input" rows="3" data-f="description">${esc(t.description)}</textarea>
      <label class="lbl">Utilisée par</label><div data-usages class="chips"><span class="empty-hint">…</span></div>
      <label class="lbl">Relations (${rels.length})</label>${rels.map((r) => `<div class="cl" style="font-size:12.5px"><span class="mono">${esc(r.from_table)}.${esc(r.from_columns.join(","))} → ${esc(r.to_table)}.${esc(r.to_columns.join(","))}</span> ${r.kind === "logique" ? `<span class="tag">logique</span> <button class="btn sm ghost danger" data-delrel="${r.id}">✕</button>` : ""}${r.description ? `<div style="color:var(--muted)">${esc(r.description)}</div>` : ""}</div>`).join("") || `<span class="empty-hint">aucune</span>`}
      <details style="margin-top:6px"><summary style="cursor:pointer;font-size:13px">+ Déclarer une relation logique (non déclarée en base)</summary>
        <div style="display:flex;flex-direction:column;gap:6px;margin-top:6px"><select class="input" data-rc>${t.columns.map((c) => `<option>${esc(c.name)}</option>`).join("")}</select>
        <input class="input mono" list="tbl-list" data-rt placeholder="Table cible"><input class="input mono" data-rtc placeholder="Colonne cible"><input class="input" data-rd placeholder="Description (facultatif)">
        <button class="btn sm primary" data-addrel>Ajouter</button></div></details>
      <label class="lbl">Colonnes (${t.columns.length})</label>${t.columns.map((c) => `<div class="cl ${hlCol === `${t.name}.${c.name}`.toUpperCase() ? "sel" : ""}" ${hlCol === `${t.name}.${c.name}`.toUpperCase() ? 'style="background:#fef3c7"' : ""}><span class="cn">${c.pk ? "🔑 " : ""}${esc(c.name)}</span> <span class="ct">${esc(c.type)}${c.nullable ? " null" : ""}</span>
        <input class="input" style="margin-top:3px" data-cl="${c.id}" data-k="label" value="${esc(c.label)}" placeholder="Libellé"><textarea class="input" rows="1" style="margin-top:3px" data-cl="${c.id}" data-k="description" placeholder="Description">${esc(c.description)}</textarea></div>`).join("")}</div>`;
    $("[data-back]", side).onclick = () => { sel = null; applyHighlight(); renderSide(); };
    $("[data-center]", side).onclick = () => center(t.name.toUpperCase());
    $$("[data-f]", side).forEach((inp) => (inp.onchange = async () => {
      t[inp.dataset.f] = inp.value;
      await api(`/api/tables/${t.id}`, { method: "PUT", json: { [inp.dataset.f]: inp.value } });
      if (inp.dataset.f === "color" || inp.dataset.f === "module" || inp.dataset.f === "label") { drawCards(); renderMods(); applyHighlight(); }
      toast("Enregistré");
    }));
    $$("[data-cl]", side).forEach((inp) => (inp.onchange = async () => {
      const c = t.columns.find((x) => x.id === +inp.dataset.cl); c[inp.dataset.k] = inp.value;
      await api(`/api/columns/${c.id}`, { method: "PUT", json: { [inp.dataset.k]: inp.value } }); toast("Enregistré");
    }));
    $$("[data-delrel]", side).forEach((b) => (b.onclick = async () => { await api(`/api/relations/${b.dataset.delrel}`, { method: "DELETE" }); await reload(); }));
    $("[data-addrel]", side).onclick = async () => {
      const to = $("[data-rt]", side).value.trim(), toc = $("[data-rtc]", side).value.trim();
      if (!to || !toc) return toast("Table et colonne cibles obligatoires", true);
      try { await api(`/api/dbs/${dbId}/relations`, { method: "POST", json: { from_table: t.name, from_columns: [$("[data-rc]", side).value], to_table: to, to_columns: [toc], description: $("[data-rd]", side).value } }); await reload(); }
      catch (e) { toast(e.message, true); }
    };
    const us = await api(`/api/tables/${t.id}/usages`);
    const box = $("[data-usages]", side);
    if (box) box.innerHTML = us.length ? us.map((u) => `<a class="ref r-${esc(u.kind === "libre" ? "page" : u.kind)}" href="#/page/${u.id}" title="${esc(KINDS[u.kind] || "")}${u.columns ? " · colonnes : " + esc(u.columns) : ""}">${esc(u.title)}${u.usage ? ` <small>(${esc(u.usage)})</small>` : ""}</a>`).join("") : `<span class="empty-hint">aucune page ne cite cette table</span>`;
  }
  function selectTable(name) { sel = name; paths = []; closePathBox(); applyHighlight(); renderSide(); }
  async function reload() {
    S = await api(`/api/dbs/${dbId}`); T = byName(); FK = fkCols();
    drawCards(); renderSide();
  }
  $("[data-q]", main).oninput = () => { sel = null; renderSide(); };

  applyView(); renderMods(); drawCards(); renderSide();
  const want = params.get("table");
  if (want && T.has(want.toUpperCase())) {
    const n = want.toUpperCase();
    if (params.get("col")) hlCol = `${n}.${params.get("col")}`.toUpperCase();
    if (isHidden(T.get(n))) { hiddenMods.delete(T.get(n).module || ""); renderMods(); }
    drawCards(); selectTable(n); requestAnimationFrame(() => center(n));
  } else if (!localStorage.getItem(`view-${dbId}`) || S.tables.length < 40) requestAnimationFrame(() => fit());
  return () => {};
}
