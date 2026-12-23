// Bases de données : import, schéma visuel (cartes colorées, liens courbes), chemin de jointure.
import { moveToTrash } from "./corbeille.js";
import { pushInner, state } from "./etat.js";
import { api, esc, h, $, $$, toast, modal, confirmBox, download, KINDS, fileDrop } from "./util.js";

function askName(title, value = "") {
  return new Promise((res) => {
    const m = modal({ title, body: `<input class="input" data-n value="${esc(value)}" placeholder="ex. Commande client → facture">`, footer: `<button class="btn" data-c>Annuler</button><button class="btn primary" data-ok>Valider</button>`, onClose: () => res(null) });
    const inp = $("[data-n]", m.el); inp.focus(); inp.select();
    const ok = () => { const v = inp.value.trim(); if (!v) return; res(v); m.el.remove(); };
    $("[data-c]", m.el).onclick = () => m.close(); $("[data-ok]", m.el).onclick = ok;
    inp.onkeydown = (e) => { if (e.key === "Enter") ok(); };
  });
}

const CARD_W = 230, HEAD = 41, ROW = 21.6, MAX_ROWS = 18;
const ICON = {
  pk: `<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4"><circle cx="7.5" cy="15.5" r="4.5"/><path d="M10.5 12.5 20 3m-4 4 3 3m-6 0 2 2"/></svg>`,
  fk: `<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4"><path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/></svg>`,
  idx: `<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4"><path d="M4 6h16M4 12h10M4 18h6"/></svg>`,
};

// ---------- Liste des bases + import ----------
export async function renderDbList(main, current = (p) => p) {
  const dbs = await current(api("/api/dbs"));
  main.innerHTML = `<div class="wrap"><div class="home-hero"><h1>🗄️ Bases de données</h1><p style="color:var(--muted)">Schéma des tables et relations, pour comprendre la base et construire vos états Crystal Reports.</p></div>
    <div class="cards">${dbs.map((d) => `<div class="card"><h3>${esc(d.name)}</h3><p>${esc(d.description || d.engine || "")}</p><small style="color:var(--muted)">${d.tables} tables · ${d.relations} relations · importée le ${esc(d.imported_at)}</small>
      <div class="row" style="margin-top:10px"><a class="btn sm primary" href="#/db/${d.id}">Ouvrir le schéma</a><button class="btn sm" data-x="${d.id}">⬇ Excel</button><button class="btn sm ghost danger" data-del="${d.id}" data-name="${esc(d.name)}">🗑</button></div></div>`).join("") || `<p class="empty-hint">Aucune base importée pour l'instant.</p>`}</div>
    <div class="page-actions" style="margin-top:20px"><a class="btn primary" href="#/import/db">⬆ Importer ou mettre à jour un schéma</a></div></div>`;
  $$("[data-x]", main).forEach((b) => (b.onclick = () => download(`/api/export/db/${b.dataset.x}/xlsx`)));
  $$("[data-del]", main).forEach((b) => (b.onclick = async () => {
    if (!(await confirmBox(`Supprimer la base « ${b.dataset.name} » de la documentation (descriptions comprises) ? Elle reste 30 jours dans la corbeille.`, "Supprimer"))) return;
    await moveToTrash(`/api/dbs/${b.dataset.del}`, `Base « ${b.dataset.name} »`); renderDbList(main);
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

/** Tables et relations sous forme de graphe (à réutiliser d'une recherche à l'autre). */
function joinGraph(tables, relations) {
  const byName = new Map(tables.map((t) => [t.name.toUpperCase(), t])), adj = new Map([...byName.keys()].map((n) => [n, []]));
  relations.forEach((r, i) => {
    const f = r.from_table.toUpperCase(), t = r.to_table.toUpperCase();
    if (!adj.has(f) || !adj.has(t) || f === t) return;
    adj.get(f).push({ to: t, rel: i }); adj.get(t).push({ to: f, rel: i });
  });
  return { byName, adj };
}
/** Nombre de jointures entre `src` et chaque table atteignable. */
function distances(adj, src) {
  const d = new Map([[src, 0]]), q = [src];
  for (const n of q) for (const e of adj.get(n)) if (!d.has(e.to)) { d.set(e.to, d.get(n) + 1); q.push(e.to); }
  return d;
}

/**
 * Chemins de jointure entre a et b, du plus pertinent au moins pertinent.
 * Coût = nombre de jointures + pénalité quand le chemin « pivote » sur une table parente commune
 * (A → X ← B : on rapproche A et B par une valeur partagée), plus forte si X est une table de paramétrage.
 */
export function findPaths(tables, relations, a, b, maxPaths = 8, graph = joinGraph(tables, relations)) {
  const { byName, adj } = graph;
  const A = a.toUpperCase(), B = b.toUpperCase();
  if (A === B || !adj.has(A) || !adj.has(B)) return [];
  const distA = distances(adj, A);
  if (!distA.has(B)) return [];
  const distB = distances(adj, B);
  const limit = Math.min(distA.get(B) + 2, 8);
  const out = [];
  // Par longueur croissante : les chemins les plus courts sont toujours trouvés avant la limite de 400
  let L = 0;
  const walk = (node, path, rels, seen) => {
    if (out.length >= 400) return;
    if (node === B) { if (rels.length === L) out.push({ nodes: [...path], rels: [...rels] }); return; }
    if (rels.length >= L) return;
    for (const e of adj.get(node)) {
      if (seen.has(e.to) || rels.length + 1 + (distB.get(e.to) ?? 99) > L) continue;
      seen.add(e.to); path.push(e.to); rels.push(e.rel);
      walk(e.to, path, rels, seen);
      seen.delete(e.to); path.pop(); rels.pop();
    }
  };
  for (L = distA.get(B); L <= limit && out.length < 400; L++) walk(A, [A], [], new Set([A]));
  for (const p of out) {
    p.pivots = [];
    for (let i = 1; i < p.nodes.length - 1; i++) {
      const x = p.nodes[i], r1 = relations[p.rels[i - 1]], r2 = relations[p.rels[i]];
      if (r1.to_table.toUpperCase() === x && r2.to_table.toUpperCase() === x) p.pivots.push(x);
    }
    p.cost = p.rels.length + p.pivots.reduce((c, x) => c + (isLookup(byName.get(x)) ? 4 : 1), 0) + 0.1 * p.rels.filter((i) => relations[i].kind === "logique").length; // à longueur égale, on préfère les clés déclarées
  }
  out.sort((x, y) => x.cost - y.cost || x.rels.length - y.rels.length);
  return out.slice(0, maxPaths);
}

// ---------- Schéma ----------
export async function renderSchema(main, dbId, params, current = (p) => p) {
  let S = await current(api(`/api/dbs/${dbId}`));
  const byName = () => new Map(S.tables.map((t) => [t.name.toUpperCase(), t]));
  let T = byName();
  const UP = (n) => String(n || "").toUpperCase();
  // Domaines d'utilisation (modules) : chacun a sa propre vue (tables ajoutées + positions)
  const normView = (v) => ({ pins: Array.isArray(v?.pins) ? v.pins.map(UP) : [], via: Array.isArray(v?.via) ? v.via.map(UP) : [], pos: v?.pos && typeof v.pos === "object" ? v.pos : {} });
  const views = new Map();
  let MODS = [], CUSTOMS = [], adj = new Map(), relsOf = new Map(), graph = null;
  function buildMods() {
    const cnt = new Map();
    S.tables.forEach((t) => cnt.set(t.module || "", (cnt.get(t.module || "") || 0) + 1));
    (S.modules || []).forEach((m) => { if (!views.has(m.name)) views.set(m.name, normView(m.view)); });
    CUSTOMS = (S.modules || []).filter((m) => m.custom).map((m) => m.name);
    MODS = (S.modules || []).filter((m) => !m.custom && cnt.has(m.name)).map((m) => ({ name: m.name, color: m.color || S.tables.find((t) => t.module === m.name)?.color || "#94a3b8", count: cnt.get(m.name) }));
    if (cnt.has("")) MODS.push({ name: "", color: "#94a3b8", count: cnt.get("") });
    MODS.forEach((m) => { if (!views.has(m.name)) views.set(m.name, normView(null)); });
    adj = new Map(S.tables.map((t) => [UP(t.name), new Set()]));
    // Relations de chaque table (numéros dans S.relations) : évite de toutes les relire à chaque geste
    relsOf = new Map(S.tables.map((t) => [UP(t.name), []])); graph = null;
    S.relations.forEach((r, i) => {
      const a = UP(r.from_table), b = UP(r.to_table);
      relsOf.get(a)?.push(i); if (a !== b) relsOf.get(b)?.push(i);
      if (a !== b) { adj.get(a)?.add(b); adj.get(b)?.add(a); }
    });
  }
  buildMods();
  S.tables.forEach((t) => { t.gx = t.x; t.gy = t.y; });
  const BIG = S.tables.length > 120 && MODS.length > 1;
  let focus = localStorage.getItem(`focus-${dbId}`);
  const wantFocus = params.get("focus");
  if (wantFocus && (wantFocus === "*" || MODS.some((m) => m.name === wantFocus) || CUSTOMS.includes(wantFocus))) focus = wantFocus;
  if (focus == null || (focus !== "#home" && focus !== "*" && !MODS.some((m) => m.name === focus) && !CUSTOMS.includes(focus))) focus = BIG ? "#home" : "*";
  const viewKey = () => `view-${dbId}-${focus}`;
  const loadView = () => JSON.parse(localStorage.getItem(viewKey()) || "null");
  const view = loadView() || { tx: 40, ty: 40, k: 0.9 };
  let viewSave = null; // cadrage à mémoriser : écrit une fois le geste terminé
  const flushView = () => { if (!viewSave) return; clearTimeout(viewSave.timer); localStorage.setItem(viewSave.key, JSON.stringify(viewSave.view)); viewSave = null; };
  let vis = new Set();
  const tmp = new Set(); // tables affichées le temps d'un chemin
  let showLabels = localStorage.getItem("showLabels") === "1";
  let sel = null, pathMode = false, pathStart = null, paths = [], pathIdx = 0, hlCol = null;
  const expanded = new Set();

  main.innerHTML = `<div class="schema">
    <aside class="schema-side"><div class="ss-head">
      <div class="row"><a class="btn sm ghost" href="#/db">←</a><b class="grow">${esc(S.db.name)}</b><button class="btn sm" data-xl title="Export Excel">⬇ Excel</button></div>
      <input class="input" data-q type="search" placeholder="🔎 Table, libellé ou champ…">
      <details><summary style="cursor:pointer;font-size:13px;font-weight:600">🔀 Chemin entre deux tables</summary>
        <div style="display:flex;flex-direction:column;gap:6px;margin-top:6px"><input class="input mono" list="tbl-list" data-pa placeholder="Table de départ"><input class="input mono" list="tbl-list" data-pb placeholder="Table d'arrivée">
        <button class="btn primary sm" data-pgo>Trouver les jointures</button></div></details>
      <datalist id="tbl-list">${S.tables.map((t) => `<option value="${esc(t.name)}">${esc(t.label)}</option>`).join("")}</datalist>
    </div><div class="ss-body" data-side></div></aside>
    <div class="canvas" data-canvas><div class="overview hidden" data-ov></div><div class="world" data-world><svg class="links" data-svg width="1" height="1"></svg><svg class="links live" data-live width="1" height="1"></svg></div>
      <div class="zoombar">
        <div class="grp"><button data-fit title="Tout afficher">⛶</button><button data-layout title="Réorganiser automatiquement (par module)">✣</button></div>
        <div class="grp"><button data-labels title="Afficher les libellés des champs à la place des noms techniques">Aa Libellés</button></div>
        <div class="grp"><button data-path title="Mode chemin : cliquez 2 tables pour voir comment les joindre">🔀 Chemin</button></div>
        <div class="grp"><button data-zo title="Dézoomer">−</button><span data-zl></span><button data-zi title="Zoomer">+</button></div>
      </div>
      <div class="hint-bar hidden" data-hint></div>
    </div></div>`;
  const canvas = $("[data-canvas]", main), world = $("[data-world]", main), svg = $("[data-svg]", main), live = $("[data-live]", main), side = $("[data-side]", main);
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
  // Colonnes affichées d'une carte et leur rang, gardés tant que rien ne change
  const shown = new WeakMap();
  const cardRows = (t) => {
    const hl = hlCol?.startsWith(`${UP(t.name)}.`) ? hlCol : null, all = expanded.has(t.id), old = shown.get(t);
    if (old && old.fk === FK && old.hl === hl && old.all === all) return old;
    const cols = pickCols(t, all, hl);
    const r = { fk: FK, hl, all, cols, rank: new Map(cols.map((c, i) => [UP(c.name), i])), height: HEAD + cols.length * ROW + 8 + (cols.length < t.columns.length ? 20 : 0) };
    shown.set(t, r);
    return r;
  };
  const visibleCols = (t) => cardRows(t).cols, cardHeight = (t) => cardRows(t).height;
  const pickCols = (t, all, hl) => {
    if (t.columns.length <= MAX_ROWS + 2 || all) return t.columns;
    const key = (c) => c.pk || FK.has(`${t.name.toUpperCase()}.${c.name.toUpperCase()}`) || hl === `${t.name}.${c.name}`.toUpperCase();
    const keys = t.columns.filter(key), others = t.columns.filter((c) => !key(c));
    const keep = new Set([...keys, ...others.slice(0, Math.max(0, MAX_ROWS - keys.length))]);
    return t.columns.filter((c) => keep.has(c));
  };
  const isHidden = (t) => !vis.has(UP(t.name));
  const inModule = () => focus !== "*" && focus !== "#home";
  const isCustom = () => CUSTOMS.includes(focus);
  const isExt = (t) => inModule() && !isCustom() && (t.module || "") !== focus;
  function computeVis() {
    vis = new Set();
    if (focus === "#home") return;
    if (focus === "*") { S.tables.forEach((t) => vis.add(UP(t.name))); return; }
    S.tables.forEach((t) => { if ((t.module || "") === focus) vis.add(UP(t.name)); });
    views.get(focus).pins.forEach((n) => T.has(n) && vis.add(n));
    tmp.forEach((n) => vis.add(n));
  }
  // Tables liées à t mais absentes de la vue (pour les ajouter d'un clic)
  const hiddenLinks = (t) => [...(adj.get(UP(t.name)) || [])].filter((n) => !vis.has(n));

  // ---------- Mise en page automatique ----------
  function autoLayout() {
    const mods = MODS.map((m) => m.name);
    let x0 = 0, y0 = 0, rowH = 0;
    // Blocs par module à peu près carrés, rangés en lignes : le plan reste lisible même avec des centaines de tables
    const area = (ts) => ts.reduce((a, t) => a + (CARD_W + 70) * (cardHeight(t) + 50), 0);
    const MAX_W = Math.max(2000, Math.sqrt(area(S.tables)) * 1.5);
    for (const m of mods) {
      // Ordre : parcours en largeur depuis la table la plus connectée, pour garder les tables liées côte à côte
      const order = bfsOrder(S.tables.filter((t) => (t.module || "") === m));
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
    S.tables.forEach((t) => { t.gx = t.x; t.gy = t.y; });
    saveLayout();
  }
  // Ordre de parcours en largeur depuis la table la plus connectée : les tables liées restent côte à côte
  function bfsOrder(ts) {
    const left = new Set(ts.map((t) => UP(t.name))), order = [];
    for (const start of [...left].sort((a, b) => adj.get(b).size - adj.get(a).size)) {
      if (!left.has(start)) continue;
      const q = [start]; left.delete(start);
      while (q.length) { const n = q.shift(); order.push(T.get(n)); for (const nb of adj.get(n)) if (left.has(nb)) { left.delete(nb); q.push(nb); } }
    }
    return order;
  }
  // Plan d'un domaine : ses tables en grille (plus large que haute), les tables ajoutées à droite, en face de leur table liée
  function layoutModule(reset) {
    const v = views.get(focus);
    if (reset) v.pos = {};
    const own = S.tables.filter((t) => (t.module || "") === focus);
    const placed = [], missing = [], done = new Set();
    if (!own.some((t) => v.pos[UP(t.name)])) {
      const order = bfsOrder(own);
      const area = order.reduce((a, t) => a + (CARD_W + 70) * (cardHeight(t) + 50), 0);
      const ncol = Math.max(1, Math.min(order.length, Math.round(Math.sqrt(area * 2) / (CARD_W + 70))));
      const colH = new Array(ncol).fill(0);
      order.forEach((t) => { const c = colH.indexOf(Math.min(...colH)); t.x = c * (CARD_W + 70); t.y = colH[c]; colH[c] += cardHeight(t) + 50; placed.push(t); done.add(t); });
    }
    for (const n of vis) {
      const t = T.get(n);
      if (done.has(t)) continue;
      const p = v.pos[n];
      if (p) { t.x = p[0]; t.y = p[1]; placed.push(t); } else missing.push(t);
    }
    placeNear(missing, placed);
  }
  function placeNear(missing, placed) {
    if (!missing.length) return;
    const x = placed.length ? Math.max(...placed.map((t) => t.x)) + CARD_W + 140 : 0;
    const busy = [];
    missing.sort((a, b) => cardHeight(b) - cardHeight(a));
    for (const t of missing) {
      const nb = placed.find((p) => adj.get(UP(p.name))?.has(UP(t.name)));
      let y = nb ? nb.y : 0, col = 0;
      const hgt = cardHeight(t) + 40;
      for (;;) {
        const hit = busy.find((b) => b.col === col && y < b.y1 && y + hgt > b.y0);
        if (!hit) break;
        if (hit.y1 - (nb ? nb.y : 0) > 1400) { col++; y = nb ? nb.y : 0; } else y = hit.y1;
      }
      t.x = x + col * (CARD_W + 70); t.y = y;
      busy.push({ col, y0: y, y1: y + hgt });
    }
  }
  function applyPositions(reset) {
    if (focus === "#home") return;
    if (focus === "*") {
      S.tables.forEach((t) => { t.x = t.gx; t.y = t.gy; });
      if (reset || S.tables.some((t) => t.x == null)) autoLayout();
      return;
    }
    layoutModule(reset);
  }
  // Positions à enregistrer : une attente par vue, pour ne rien perdre en changeant de domaine ou d'écran
  const saves = new Map();
  function saveSoon(key, path, json) {
    clearTimeout(saves.get(key)?.timer);
    const run = () => { saves.delete(key); return api(path, { method: "PUT", json: json() }).catch((e) => toast(`Positions non enregistrées : ${e.message}`, true)); };
    saves.set(key, { run, timer: setTimeout(run, 400) });
  }
  const flushSaves = () => Promise.all([...saves.values()].map((s) => { clearTimeout(s.timer); return s.run(); }));
  function saveLayout() {
    if (inModule()) {
      const v = views.get(focus), m = focus;
      v.pos = {};
      vis.forEach((n) => { if (!tmp.has(n)) { const t = T.get(n); v.pos[n] = [Math.round(t.x), Math.round(t.y)]; } });
      saveSoon(`m:${m}`, `/api/dbs/${dbId}/module-view`, () => ({ module: m, view: v }));
      return;
    }
    if (focus !== "*") return;
    S.tables.forEach((t) => { t.gx = t.x; t.gy = t.y; });
    saveSoon("*", `/api/dbs/${dbId}/layout`, () => ({ positions: S.tables.map((t) => [t.id, t.gx, t.gy]) }));
  }

  // ---------- Dessin ----------
  const headHtml = (t) => {
    const main = showLabels && t.label ? t.label : t.name, sub = showLabels && t.label ? t.name : t.label;
    return `<span class="tt ${sub ? "two" : ""}" title="${esc([t.name, t.label].filter(Boolean).join(" — "))}"><b class="${showLabels && t.label ? "" : "mono-n"}">${esc(main)}</b>${sub ? `<small>${esc(sub)}</small>` : ""}</span>`;
  };
  function cardHtml(t) {
    const cols = visibleCols(t), hidden = t.columns.length - cols.length;
    const hl = inModule() ? hiddenLinks(t).length : 0;
    const isVia = isCustom() && views.get(focus).via.includes(UP(t.name));
    const ext = isExt(t) || isCustom() ? `<div class="ext-tag ${isVia ? "via" : ""}" title="${isVia ? "Table de liaison ajoutée automatiquement" : "Domaine de la table"}">${isVia ? "🔗 liaison · " : isCustom() ? "" : "↗ "}${esc(t.module || "(sans module)")}${tmp.has(UP(t.name)) ? "" : ` <b data-unpin title="Retirer de ce schéma">✕</b>`}</div>` : "";
    return `${ext}<div class="th" data-drag>${headHtml(t)}${hl ? `<span class="lk" data-lk title="${hl} table(s) liée(s) hors de cette vue : cliquez pour les ajouter">＋${hl}</span>` : ""}<span class="menu" title="Détails">⋮</span></div><div class="cols" style="--ch:${(cols.length * ROW + (hidden > 0 ? 22 : 0)).toFixed(1)}px">${cols.map((c) => {
      const k = FK.get(`${t.name.toUpperCase()}.${c.name.toUpperCase()}`);
      const icon = c.pk ? ICON.pk : k === "fk" ? ICON.fk : k === "ref" ? ICON.idx : "";
      const lbl = showLabels && c.label;
      return `<div class="c ${c.pk ? "pk" : ""}" data-col="${esc(c.name.toUpperCase())}" title="${esc([lbl ? c.name : c.label, c.description].filter(Boolean).join(" — ") || "Cliquez pour la fiche du champ")}"><span class="ic">${icon}</span><span class="n ${lbl ? "lbl" : ""}">${esc(lbl ? c.label : c.name)}</span><span class="ty ${k === "fk" ? "fk" : ""}">${esc(c.type)}${c.nullable ? "?" : ""}</span></div>`;
    }).join("")}${hidden > 0 ? `<div class="more" data-more>+ ${hidden} colonne(s)…</div>` : ""}</div>`;
  }
  const cards = new Map();
  function drawCards() {
    $$(".tcard", world).forEach((c) => c.remove()); cards.clear();
    const box = document.createElement("template");
    box.innerHTML = S.tables.filter((t) => !isHidden(t)).map((t) => `<div class="tcard${isExt(t) ? " ext" : ""}" data-t="${esc(UP(t.name))}" style="left:${t.x}px;top:${t.y}px;border-top-color:${esc(t.color || "#94a3b8")}">${cardHtml(t)}</div>`).join("");
    for (const el of box.content.children) cards.set(el.dataset.t, el);
    world.appendChild(box.content);
    drawModuleTitles(); drawLinks(); applyHighlight();
    $("[data-hidden-note]", main)?.remove();
  }
  // Titre de chaque module au-dessus de son groupe de tables (repère sur les grands schémas)
  function drawModuleTitles() {
    $$(".mod-title", world).forEach((e) => e.remove());
    if (focus !== "*") return;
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
    const i = cardRows(t).rank.get(UP(colName));
    return i === undefined ? t.y + 20 : t.y + HEAD + i * ROW + ROW / 2;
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
  /** Tracés d'une relation : [lien, extrémités], ou null si une des tables n'est pas affichée. */
  function linkPaths(r) {
    const g = linkGeom(r);
    if (!g) return null;
    // Patte d'oie côté « plusieurs » (clé étrangère), barre côté « un »
    const fx = g.x1 + g.d1 * 11;
    const crow = r.cardinality === "1-1" ? `M${g.x1 + g.d1 * 7},${g.y1 - 6} L${g.x1 + g.d1 * 7},${g.y1 + 6}` : `M${fx},${g.y1} L${g.x1},${g.y1 - 6} M${fx},${g.y1} L${g.x1},${g.y1} M${fx},${g.y1} L${g.x1},${g.y1 + 6}`;
    const bar = `M${g.x2 + g.d2 * 7},${g.y2 - 6} L${g.x2 + g.d2 * 7},${g.y2 + 6}`;
    return [g.path, `${crow} ${bar}`];
  }
  function drawLinks() {
    let out = "";
    S.relations.forEach((r, i) => {
      const d = linkPaths(r);
      if (d) out += `<path data-r="${i}" class="${r.kind === "logique" ? "logique" : ""}" d="${d[0]}"/><path data-r="${i}" class="crow" d="${d[1]}"/>`;
    });
    svg.innerHTML = out;
    linkEls = new Map();
    svg.querySelectorAll("path").forEach((el) => { const i = +el.dataset.r; if (!linkEls.has(i)) linkEls.set(i, []); linkEls.get(i).push(el); });
    world.classList.toggle("big", vis.size > 200);
  }
  let linkEls = new Map();
  /** Table déplacée : seuls ses propres liens sont redessinés. */
  function moveLinks(name) {
    for (const i of relsOf.get(name) || []) {
      const els = linkEls.get(i), d = els && linkPaths(S.relations[i]);
      if (d) els.forEach((el, j) => el.setAttribute("d", d[j]));
    }
  }
  function applyView() {
    world.classList.toggle("far", view.k < 0.2); // champs illisibles à cette échelle : inutile de les dessiner
    world.style.transform = `translate(${view.tx}px,${view.ty}px) scale(${view.k})`;
    $("[data-zl]", main).textContent = `${Math.round(view.k * 100)} %`;
    if (viewSave && viewSave.key !== viewKey()) flushView();
    clearTimeout(viewSave?.timer);
    viewSave = { key: viewKey(), view: { ...view }, timer: setTimeout(flushView, 250) };
  }
  // Mise en évidence : on ne touche qu'aux éléments qui changent (indispensable avec des centaines de tables)
  let hlCards = [], hlColEls = [], hlLinkEls = [];
  function applyHighlight() {
    const p = paths[pathIdx];
    const pathTables = new Set(p ? p.nodes : []), pathRels = new Set(p ? p.rels : []);
    const neighRels = new Set();
    if (!p && sel) (relsOf.get(sel) || []).forEach((i) => neighRels.add(i));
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
  // Une seule écoute pour toutes les cartes
  const cardAt = (e) => { const el = e.target.closest(".tcard"); return el && { el, name: el.dataset.t, t: T.get(el.dataset.t) }; };
  world.addEventListener("mousedown", (e) => {
    const c = cardAt(e); if (!c) return;
    e.stopPropagation();
    if (e.button !== 0 || !e.target.closest("[data-drag]") || e.target.closest(".menu, [data-lk]")) return;
    const { el, name, t } = c, sx = e.clientX, sy = e.clientY, ox = t.x, oy = t.y;
    let moved = false, raf = 0;
    const paint = () => { raf = 0; el.style.left = t.x + "px"; el.style.top = t.y + "px"; moveLinks(name); };
    const move = (ev) => {
      const dx = (ev.clientX - sx) / view.k, dy = (ev.clientY - sy) / view.k;
      if (!moved && Math.abs(dx) + Math.abs(dy) <= 3) return; // simple clic un peu tremblé : la table ne bouge pas
      if (!moved) {
        // Le temps du geste, la table et ses liens passent sur leur propre calque : le reste du plan n'est pas redessiné
        moved = true; el.classList.add("moving");
        for (const i of relsOf.get(name) || []) live.append(...(linkEls.get(i) || []));
      }
      t.x = Math.round(ox + dx); t.y = Math.round(oy + dy);
      raf ||= requestAnimationFrame(paint);
    };
    const up = (ev) => {
      document.removeEventListener("mousemove", move); document.removeEventListener("mouseup", up);
      if (!moved) return clickTable(name, ev);
      cancelAnimationFrame(raf); paint(); el.classList.remove("moving"); svg.append(...live.children); saveLayout(); drawModuleTitles();
    };
    document.addEventListener("mousemove", move); document.addEventListener("mouseup", up);
  });
  world.addEventListener("click", (e) => {
    const c = cardAt(e); if (!c) return;
    const { el, name, t } = c, on = (q) => e.target.closest(q);
    if (on(".menu")) return selectTable(name);
    if (on("[data-lk]")) return openLinks(t);
    if (on("[data-unpin]")) return unpin(name);
    if (on("[data-more]")) { expanded.add(t.id); el.innerHTML = cardHtml(t); drawLinks(); applyHighlight(); return; }
    if (on("[data-drag], .ext-tag")) return;
    const row = on(".c");
    if (row && !pathMode && !e.shiftKey && !e.ctrlKey && !e.metaKey) return openColumn(t, row.dataset.col, row);
    clickTable(name, e);
  });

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
    if (e.button !== 0 || e.target.closest(".zoombar, .pathbox, .colpop, .overview")) return;
    const sx = e.clientX, sy = e.clientY, ox = view.tx, oy = view.ty;
    let moved = false;
    canvas.classList.add("panning");
    const move = (ev) => { view.tx = ox + ev.clientX - sx; view.ty = oy + ev.clientY - sy; if (Math.abs(ev.clientX - sx) + Math.abs(ev.clientY - sy) > 3) moved = true; applyView(); };
    const up = () => {
      document.removeEventListener("mousemove", move); document.removeEventListener("mouseup", up); canvas.classList.remove("panning");
      if (!moved) closeColumn();
      if (!moved && !pathMode) { sel = null; paths = []; hlCol = null; closePathBox(); clearTmp(); applyHighlight(); renderSide(); }
    };
    document.addEventListener("mousemove", move); document.addEventListener("mouseup", up);
  });
  canvas.addEventListener("wheel", (e) => {
    if (e.target.closest(".pathbox, .colpop, .overview")) return;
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
  // readable : à l'ouverture d'un domaine, pas en dessous de 40 % (on part du coin haut gauche, le reste se parcourt à la souris)
  function fit(names, readable) {
    const ts = (names ? names.map((n) => T.get(n)) : S.tables).filter((t) => t && !isHidden(t));
    if (!ts.length) return;
    const x0 = Math.min(...ts.map((t) => t.x)), y0 = Math.min(...ts.map((t) => t.y));
    const x1 = Math.max(...ts.map((t) => t.x + CARD_W)), y1 = Math.max(...ts.map((t) => t.y + cardHeight(t)));
    const r = canvas.getBoundingClientRect(), pad = 60;
    const reserve = paths.length && names ? 470 : 0;
    view.k = Math.min(1.3, Math.max(0.04, Math.min((r.width - reserve - pad * 2) / (x1 - x0), (r.height - pad * 2) / (y1 - y0))));
    view.tx = reserve + pad + ((r.width - reserve - pad * 2) - (x1 - x0) * view.k) / 2 - x0 * view.k;
    view.ty = pad + ((r.height - pad * 2) - (y1 - y0) * view.k) / 2 - y0 * view.k;
    if (readable && view.k < 0.4) { view.k = 0.4; view.tx = pad - x0 * view.k; view.ty = pad - y0 * view.k; }
    applyView();
  }
  function center(name) {
    const t = T.get(name); if (!t) return;
    const r = canvas.getBoundingClientRect();
    if (view.k < 0.6) view.k = 0.9;
    view.tx = r.width / 2 - (t.x + CARD_W / 2) * view.k; view.ty = r.height / 3 - (t.y + 40) * view.k; applyView();
  }
  $("[data-fit]", main).onclick = () => fit();
  $("[data-layout]", main).onclick = async () => {
    const msg = inModule() ? "Réorganiser automatiquement les tables de ce domaine ? Les positions actuelles de cette vue seront remplacées." : "Réorganiser toutes les tables automatiquement (par domaine) ? Les positions actuelles seront remplacées.";
    if (await confirmBox(msg, "Réorganiser")) { applyPositions(true); if (inModule()) saveLayout(); drawCards(); fit(); }
  };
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
    $$("[data-go]", pop).forEach((a) => (a.onclick = () => { closeColumn(); showTable(a.dataset.go); }));
    $$("[data-k]", pop).forEach((inp) => (inp.onchange = async () => {
      c[inp.dataset.k] = inp.value.trim();
      await api(`/api/columns/${c.id}`, { method: "PUT", json: { [inp.dataset.k]: c[inp.dataset.k] } });
      if (inp.dataset.k === "label") { $("[data-lbshow]", pop).textContent = c.label || "Libellé non renseigné"; if (showLabels) { cards.get(tn).innerHTML = cardHtml(t); applyHighlight(); } }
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
  // Les tables d'un chemin absentes de la vue sont affichées temporairement
  function showPathTables() {
    const p = paths[pathIdx], before = [...tmp].sort().join();
    tmp.clear(); computeVis();
    if (p && inModule()) p.nodes.forEach((n) => { if (!vis.has(n)) tmp.add(n); });
    if ([...tmp].sort().join() === before) { computeVis(); return; }
    computeVis();
    const fresh = [...tmp].map((n) => T.get(n));
    placeNear(fresh, [...vis].filter((n) => !tmp.has(n)).map((n) => T.get(n)));
    drawCards();
  }
  function showPaths(a, b) {
    if (focus === "#home") setFocus(T.get(a)?.module || "");
    else if (focus !== "*" && !vis.has(a) && !vis.has(b)) setFocus(T.get(a)?.module || "");
    paths = findPaths(S.tables, S.relations, a, b);
    pathIdx = 0; pathStart = null;
    closePathBox();
    showPathTables();
    const box = h(`<div class="pathbox"><header>🔀 ${esc(a)} → ${esc(b)}<span class="grow"></span><button class="btn sm ghost" data-close>✕</button></header><div class="pb"></div></div>`);
    canvas.appendChild(box);
    box.addEventListener("mousedown", (e) => e.stopPropagation());
    $("[data-close]", box).onclick = () => { paths = []; closePathBox(); clearTmp(); applyHighlight(); hint(pathMode ? "Mode chemin : cliquez sur la table de départ." : ""); };
    const draw = () => {
      const pb = $(".pb", box);
      if (!paths.length) { pb.innerHTML = `<p>Aucun lien trouvé entre ces deux tables (même indirect). Vous pouvez déclarer une relation logique depuis la fiche d'une table.</p>`; return; }
      pb.innerHTML = paths.map((p, i) => `<div class="pth ${i === pathIdx ? "on" : ""}" data-i="${i}">
        <div class="chain">${i === 0 ? "⭐ " : ""}${p.nodes.map((n) => `<span class="mono">${esc(n)}</span>`).join(" → ")} <small style="color:var(--muted);font-weight:400">(${p.rels.length} jointure${p.rels.length > 1 ? "s" : ""})</small></div>
        ${p.pivots.length ? `<div style="font-size:12px;color:#b45309;margin-top:3px">⚠ Rapprochement via une table commune (${p.pivots.map(esc).join(", ")}) : les lignes sont reliées par une valeur partagée, pas par un lien direct. Vérifiez que c'est bien ce que vous cherchez.</div>` : ""}
        ${i !== pathIdx ? (() => { const ref = new Set(joinLines(paths[pathIdx])), diff = joinLines(p).filter((l) => !ref.has(l)); return diff.length && diff.length < p.rels.length + 1 ? `<div class="via">via ${diff.map(esc).join(" · ")}</div>` : ""; })() : ""}
        ${i === pathIdx ? `<div class="joins">${joinLines(p).map(esc).join("<br>")}</div><pre>${esc(joinSql(p))}</pre>
          <div style="margin-top:6px;font-size:12.5px;color:var(--ink-2)">Crystal Reports : <i>Base de données › Expert base de données › Liens</i>, ajoutez ${p.nodes.map(esc).join(", ")} et reliez les champs ci-dessus (jointure interne par défaut, externe gauche si la ligne liée peut manquer).</div>
          <div class="row" style="margin-top:6px"><button class="btn sm" data-copy>Copier le SQL</button><button class="btn sm" data-fitp>Cadrer</button>${tmp.size ? `<button class="btn sm" data-keep title="Les tables d'autres domaines du chemin restent affichées dans cette vue">📌 Garder ces ${tmp.size} table(s)</button>` : ""}</div>` : ""}</div>`).join("");
      $$(".pth", pb).forEach((el) => (el.onclick = (e) => { if (e.target.closest("button")) return; pathIdx = +el.dataset.i; showPathTables(); draw(); applyHighlight(); fit(paths[pathIdx].nodes); }));
      const kp = $("[data-keep]", pb); if (kp) kp.onclick = () => { pin([...tmp]); draw(); };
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

  // ---------- Domaines : changer de vue, ajouter / retirer des tables ----------
  const focusLabel = (f) => (f === "#home" ? "Vue d'ensemble" : f === "*" ? "Toutes les tables" : f || "(sans module)");
  const knownFocus = (f) => f === "#home" || f === "*" || MODS.some((m) => m.name === f) || CUSTOMS.includes(f);
  function setFocus(f, keepSel, step = true) {
    if (f === focus && !keepSel) { renderSide(); return; }
    if (step && f !== focus) pushInner(focus, focusLabel(focus)); // le bouton Retour ramène au domaine précédent
    flushView();
    closeColumn(); closePathBox(); paths = []; tmp.clear();
    if (!keepSel) { sel = null; hlCol = null; }
    focus = f; localStorage.setItem(`focus-${dbId}`, f);
    computeVis(); applyPositions(); drawCards(); renderOverview();
    const v = loadView();
    if (v) { Object.assign(view, v); applyView(); } else if (focus !== "#home") fit(null, true);
    renderSide();
  }
  // Schéma personnalisé : tables à ajouter pour relier n au reste du schéma (chemin le plus court)
  function linkTables(n) {
    let others = [...vis].filter((x) => x !== n && !tmp.has(x));
    if (!others.length || others.some((o) => adj.get(n)?.has(o))) return [];
    let best = null;
    // De la plus proche à la plus éloignée : un chemin coûte au moins son nombre de jointures, inutile d'aller plus loin
    graph ||= joinGraph(S.tables, S.relations);
    const dist = distances(graph.adj, n);
    others = others.filter((o) => dist.has(o)).sort((a, b) => dist.get(a) - dist.get(b));
    for (const o of others) {
      if (best && dist.get(o) >= best.cost) break;
      const p = findPaths(S.tables, S.relations, n, o, 1, graph)[0];
      if (p && (!best || p.cost < best.cost)) best = p;
    }
    return best ? best.nodes.filter((x) => x !== n && !vis.has(x)) : null;
  }
  function pin(names) {
    if (!inModule()) return;
    const v = views.get(focus);
    let add = names.map(UP).filter((n) => T.has(n) && (isCustom() || (T.get(n).module || "") !== focus) && !v.pins.includes(n));
    names.forEach((n) => tmp.delete(UP(n)));
    let viaMsg = "";
    if (isCustom()) {
      const auto = [], none = [];
      for (const n of add) {
        v.pins.push(n); v.via = v.via.filter((x) => x !== n); computeVis();
        const l = linkTables(n);
        if (l === null) none.push(n);
        else l.forEach((x) => { if (!v.pins.includes(x)) { v.pins.push(x); v.via.push(x); auto.push(x); } });
        computeVis();
      }
      v.pins = v.pins.filter((x, i, a) => a.indexOf(x) === i);
      add = [...add, ...auto];
      if (auto.length) viaMsg = ` + ${auto.length} table(s) de liaison (${auto.join(", ")})`;
      if (none.length) viaMsg += ` · aucun lien trouvé pour ${none.join(", ")}`;
    } else v.pins.push(...add);
    computeVis();
    const fresh = add.filter((n) => !v.pos[n]).map((n) => T.get(n)).filter((t) => !cards.has(UP(t.name)) || t.x == null);
    placeNear(fresh, [...vis].filter((n) => !fresh.includes(T.get(n))).map((n) => T.get(n)));
    drawCards(); saveLayout(); renderSide();
    if (add.length) toast(isCustom() ? `${names.map(UP).join(", ")} ajoutée(s)${viaMsg}` : `${add.length} table(s) ajoutée(s) à la vue « ${focus || "(sans module)"} »`);
  }
  function unpin(name) {
    const v = views.get(focus);
    v.pins = v.pins.filter((n) => n !== name); v.via = v.via.filter((n) => n !== name); delete v.pos[name];
    if (sel === name) sel = null;
    computeVis(); drawCards(); saveLayout(); renderSide();
  }
  function clearTmp() { if (!tmp.size) return; tmp.clear(); computeVis(); drawCards(); }
  // Affiche une table : dans la vue courante si elle y est, sinon on l'ajoute (vue domaine) ou on ouvre son domaine
  function showTable(name, col, addHere) {
    name = UP(name);
    const t = T.get(name); if (!t) return;
    if (col) hlCol = `${name}.${UP(col)}`;
    if (!vis.has(name)) {
      if ((addHere || isCustom()) && inModule()) pin([name]);
      else setFocus(t.module || "", true);
    }
    selectTable(name); requestAnimationFrame(() => center(name));
  }
  // Fenêtre « tables liées hors de la vue » d'une carte
  function openLinks(t) {
    closeColumn();
    const tn = UP(t.name), names = hiddenLinks(t);
    if (!names.length) return;
    const via = (n) => S.relations.filter((r) => (UP(r.from_table) === tn && UP(r.to_table) === n) || (UP(r.to_table) === tn && UP(r.from_table) === n))
      .map((r) => (UP(r.from_table) === tn ? r.from_columns : r.to_columns).join("+")).filter((v, i, a) => a.indexOf(v) === i).join(", ");
    const groups = new Map();
    names.forEach((n) => { const m = T.get(n).module || ""; if (!groups.has(m)) groups.set(m, []); groups.get(m).push(n); });
    const pop = h(`<div class="colpop linkpop"><header><div class="lb">Tables liées à ${esc(t.name)}</div><button class="btn sm ghost" data-x>✕</button></header>
      <div class="cpb"><p class="muted-s">Hors de cette vue. Cliquez sur ＋ pour les ajouter et voir les liens.</p>
      ${[...groups].map(([m, ns]) => `<div class="lp-mod"><i style="background:${esc(T.get(ns[0]).color || "#94a3b8")}"></i>${esc(m || "(sans module)")}</div>` +
        ns.map((n) => `<div class="lp-row"><span class="grow"><span class="mono">${esc(n)}</span> <small>${esc(T.get(n).label)}</small><br><small class="via">via ${esc(via(n))}</small></span><button class="btn sm" data-add="${esc(n)}" title="Ajouter à la vue">＋</button></div>`).join("")).join("")}
      </div><div class="row" style="padding:8px 12px;border-top:1px solid var(--line)"><button class="btn sm primary" data-all>＋ Ajouter les ${names.length}</button></div></div>`);
    canvas.appendChild(pop);
    const el = cards.get(tn), cr = canvas.getBoundingClientRect(), rr = el.getBoundingClientRect();
    let x = rr.right - cr.left + 10;
    if (x + 350 > cr.width) x = Math.max(8, rr.left - cr.left - 360);
    pop.style.left = x + "px"; pop.style.top = Math.max(8, Math.min(rr.top - cr.top, cr.height - pop.offsetHeight - 8)) + "px";
    pop.addEventListener("mousedown", (e) => e.stopPropagation());
    pop.addEventListener("wheel", (e) => e.stopPropagation());
    $("[data-x]", pop).onclick = closeColumn;
    $$("[data-add]", pop).forEach((b) => (b.onclick = () => { pin([b.dataset.add]); if (hiddenLinks(t).length) openLinks(t); else closeColumn(); }));
    $("[data-all]", pop).onclick = () => { closeColumn(); pin(names); };
  }

  // ---------- Vue d'ensemble des domaines ----------
  function renderOverview() {
    const ov = $("[data-ov]", main), home = focus === "#home";
    ov.classList.toggle("hidden", !home); world.classList.toggle("hidden", home); $(".zoombar", main).classList.toggle("hidden", home);
    if (!home) return;
    const cross = new Map();
    S.relations.forEach((r) => {
      const a = T.get(UP(r.from_table))?.module || "", b = T.get(UP(r.to_table))?.module || "";
      if (a === b || !T.has(UP(r.to_table))) return;
      [[a, b], [b, a]].forEach(([x, y]) => { if (!cross.has(x)) cross.set(x, new Map()); cross.get(x).set(y, (cross.get(x).get(y) || 0) + 1); });
    });
    ov.innerHTML = `<div class="ov-head"><h2>${esc(S.db.name)}</h2><p>${S.tables.length} tables réparties en ${MODS.length} domaines d'utilisation. Ouvrez un domaine pour voir ses tables et leurs liens, ou cherchez une table ou un champ à gauche.</p></div>
      <div class="ov-grid">${CUSTOMS.map((c) => `<button class="ov-tile custom" data-m="${esc(c)}" style="--c:#6366f1"><span class="ov-n">${views.get(c).pins.length}</span><b>✏️ ${esc(c)}</b><small class="ov-t">${views.get(c).pins.slice(0, 6).map(esc).join(" · ")}</small></button>`).join("")}<button class="ov-tile newc" data-newc style="--c:#94a3b8"><b>＋ Nouveau schéma personnalisé</b><small class="ov-t">Choisissez vos tables : les liaisons s'affichent en direct, et les tables de liaison manquantes sont ajoutées automatiquement.</small></button>${MODS.map((m) => {
        const top = S.tables.filter((t) => (t.module || "") === m.name).sort((a, b) => adj.get(UP(b.name)).size - adj.get(UP(a.name)).size).slice(0, 4);
        const links = [...(cross.get(m.name) || new Map())].sort((a, b) => b[1] - a[1]).slice(0, 3);
        return `<button class="ov-tile" data-m="${esc(m.name)}" style="--c:${esc(m.color)}"><span class="ov-n">${m.count}</span><b>${esc(m.name || "(sans module)")}</b>
          <small class="ov-t">${top.map((t) => esc(t.label || t.name)).join(" · ")}</small>
          ${links.length ? `<small class="ov-l">Liée à : ${links.map(([x]) => esc(x || "(sans module)")).join(", ")}</small>` : ""}</button>`;
      }).join("")}</div>`;
    $$("[data-m]", ov).forEach((b) => (b.onclick = () => setFocus(b.dataset.m)));
    $("[data-newc]", ov).onclick = newCustom;
  }

  // ---------- Panneau latéral : arborescence des domaines, recherche ----------
  const norm = (x) => String(x || "").normalize("NFD").replace(/[̀-ͯ]/g, "").toUpperCase();
  // Nom et libellé d'une table ou d'un champ sous forme de recherche, recalculés seulement si l'un des deux change
  const texts = new WeakMap();
  const searchText = (x) => {
    const raw = `${x.name} ${x.label || ""}`, old = texts.get(x);
    if (old?.raw === raw) return old.text;
    const text = norm(raw); texts.set(x, { raw, text });
    return text;
  };
  const tl = (t, extra = "") => `<div class="tl ${sel === UP(t.name) ? "sel" : ""}" data-t="${esc(UP(t.name))}"><span class="kdot" style="background:${esc(t.color || "#94a3b8")}"></span><span class="mono">${esc(t.name)}</span><small>${esc(t.label)}</small>${extra}</div>`;
  function renderSide() {
    if (sel && T.get(sel)) return renderDetail(T.get(sel));
    const q = norm($("[data-q]", main).value.trim());
    if (q) return renderSearch(q);
    if (MODS.length < 2) {
      side.innerHTML = `<div class="mtree">${customTree()}${CUSTOMS.length ? `<div class="mt ${focus === "*" ? "on" : ""}" data-f="*"><span class="ico">🗺</span><span class="grow">Toutes les tables</span><small>${S.tables.length}</small></div>` : ""}</div><div class="side-note">${S.tables.length} table(s) · Maj+clic sur 2 tables pour voir leur jointure</div>` + (isCustom() ? "" : S.tables.map((t) => tl(t)).join(""));
    } else {
      const open = (m) => focus === m || (focus === "*" && S.tables.length <= 200);
      side.innerHTML = `<div class="mtree">${customTree()}
        <div class="mt-sub">Domaines d'utilisation</div>
        <div class="mt ${focus === "#home" ? "on" : ""}" data-f="#home"><span class="ico">🏠</span><span class="grow">Vue d'ensemble</span></div>
        ${MODS.map((m) => {
          let body = "";
          if (open(m.name)) {
            const own = S.tables.filter((t) => (t.module || "") === m.name);
            const pins = focus === m.name ? views.get(m.name).pins.filter((n) => T.has(n)).map((n) => T.get(n)) : [];
            body = `<div class="mt-body">${own.map((t) => tl(t)).join("")}${pins.length ? `<div class="mt-sub">Ajoutées depuis d'autres domaines</div>${pins.map((t) => tl(t, `<b class="unpin" data-unpin="${esc(UP(t.name))}" title="Retirer de cette vue">✕</b>`)).join("")}` : ""}</div>`;
          }
          return `<div class="mt ${focus === m.name ? "on" : ""}" data-f="${esc(m.name)}"><span class="kdot" style="background:${esc(m.color)}"></span><span class="grow">${esc(m.name || "(sans module)")}</span><small>${m.count}</small></div>${body}`;
        }).join("")}
        <div class="mt ${focus === "*" ? "on" : ""}" data-f="*" title="${S.tables.length > 200 ? "Affiche toutes les tables sur un seul plan : plus lent" : ""}"><span class="ico">🗺</span><span class="grow">Toutes les tables${S.tables.length > 200 ? " <small>(plan complet, plus lent)</small>" : ""}</span><small>${S.tables.length}</small></div>
      </div><div class="side-note">Maj+clic sur 2 tables pour voir leur jointure. Le ＋ d'une carte ajoute ses tables liées d'autres domaines.</div>`;
    }
    $$("[data-f]", side).forEach((el) => (el.onclick = () => setFocus(el.dataset.f)));
    bindCustomTree();
    $$(".tl", side).forEach((el) => (el.onclick = (e) => { if (e.target.closest("[data-unpin]")) return; showTable(el.dataset.t); }));
    $$("[data-unpin]", side).forEach((b) => (b.onclick = () => unpin(b.dataset.unpin)));
  }
  // ---------- Schémas personnalisés ----------
  function customTree() {
    return `<div class="mt-sub">Mes schémas</div>${CUSTOMS.map((c) => {
      const on = focus === c, v = views.get(c);
      const body = on ? `<div class="mt-body"><div class="addt"><input class="input mono" list="tbl-list" data-addt placeholder="Ajouter une table…"><button class="btn sm primary" data-addgo>＋</button></div>
        ${v.pins.filter((n) => T.has(n)).map((n) => tl(T.get(n), `${v.via.includes(n) ? `<em class="via-b" title="Ajoutée automatiquement pour relier les tables">liaison</em>` : ""}<b class="unpin" data-unpin="${esc(n)}" title="Retirer">✕</b>`)).join("") || `<div class="side-note">Ajoutez des tables : les liaisons s'affichent tout de suite, et les tables nécessaires pour relier deux tables sans lien direct sont ajoutées automatiquement.</div>`}
        <div class="row" style="margin-top:6px"><button class="btn sm ghost" data-ren>✎ Renommer</button><button class="btn sm ghost danger" data-del>Supprimer</button></div></div>` : "";
      return `<div class="mt ${on ? "on" : ""}" data-f="${esc(c)}"><span class="ico">✏️</span><span class="grow">${esc(c)}</span><small>${v.pins.length}</small></div>${body}`;
    }).join("")}<div class="mt newc" data-newc><span class="ico">＋</span><span class="grow">Nouveau schéma</span></div>`;
  }
  state.goInner = (f) => setFocus(knownFocus(f) ? f : BIG ? "#home" : "*", false, false);
  async function newCustom() {
    const name = await askName("Nouveau schéma personnalisé");
    if (!name) return;
    try { await api(`/api/dbs/${dbId}/custom-view`, { method: "POST", json: { name } }); } catch (e) { return toast(e.message, true); }
    views.set(name, normView(null)); CUSTOMS.push(name); S.modules = [...(S.modules || []), { name, custom: true, view: {} }];
    setFocus(name);
    setTimeout(() => $("[data-addt]", side)?.focus(), 50);
  }
  function bindCustomTree() {
    const nc = $("[data-newc]", side); if (nc) nc.onclick = newCustom;
    const inp = $("[data-addt]", side);
    if (inp) {
      const go = () => { const n = UP(inp.value.trim()); if (!T.has(n)) return toast("Table inconnue", true); inp.value = ""; pin([n]); fit(); setTimeout(() => $("[data-addt]", side)?.focus(), 30); };
      $("[data-addgo]", side).onclick = go;
      inp.onkeydown = (e) => { if (e.key === "Enter") go(); };
      inp.onchange = () => { if (T.has(UP(inp.value.trim()))) go(); };
    }
    const ren = $("[data-ren]", side);
    if (ren) ren.onclick = async () => {
      const old = focus, to = await askName("Renommer le schéma", old);
      if (!to || to === old) return;
      flushView(); await flushSaves();
      try { await api(`/api/dbs/${dbId}/custom-view`, { method: "PUT", json: { name: old, to } }); } catch (e) { return toast(e.message, true); }
      views.set(to, views.get(old)); views.delete(old); CUSTOMS[CUSTOMS.indexOf(old)] = to;
      const sm = (S.modules || []).find((m) => m.name === old); if (sm) sm.name = to;
      const v = localStorage.getItem(`view-${dbId}-${old}`); if (v) localStorage.setItem(`view-${dbId}-${to}`, v);
      focus = to; localStorage.setItem(`focus-${dbId}`, to); renderSide();
    };
    const del = $("[data-del]", side);
    if (del) del.onclick = async () => {
      if (!(await confirmBox(`Supprimer le schéma « ${focus} » ? Les tables elles-mêmes ne sont pas touchées.`, "Supprimer"))) return;
      const old = focus;
      clearTimeout(saves.get(`m:${old}`)?.timer); saves.delete(`m:${old}`);
      await api(`/api/dbs/${dbId}/custom-view`, { method: "DELETE", json: { name: old } });
      CUSTOMS = CUSTOMS.filter((c) => c !== old); views.delete(old); S.modules = (S.modules || []).filter((m) => m.name !== old);
      setFocus(BIG ? "#home" : "*", false, false);
    };
  }
  function renderSearch(q) {
    const words = q.split(/\s+/).filter(Boolean);
    const hit = (x) => { const s = searchText(x); return words.every((w) => s.includes(w)); };
    const tabs = S.tables.filter(hit).sort((a, b) => (norm(b.name).startsWith(words[0]) - norm(a.name).startsWith(words[0])) || a.name.localeCompare(b.name));
    const cols = [];
    search: for (const t of S.tables) for (const c of t.columns) if (hit(c)) { cols.push([t, c]); if (cols.length > 150) break search; }
    const canAdd = (t) => inModule() && !vis.has(UP(t.name));
    const mod = (t) => `<em class="mchip" style="--c:${esc(t.color || "#94a3b8")}">${esc(t.module || "(sans module)")}</em>`;
    const add = (t) => canAdd(t) ? `<button class="btn sm ghost addbtn" data-add="${esc(UP(t.name))}" title="Ajouter à la vue « ${esc(focus || "(sans module)")} »">＋</button>` : "";
    side.innerHTML = `<div class="side-note">${tabs.length} table(s), ${cols.length > 150 ? "150+" : cols.length} champ(s). Cliquez pour ouvrir dans son domaine${inModule() ? ", ＋ pour l'ajouter à la vue actuelle" : ""}.</div>
      ${tabs.length ? `<div class="mt-sub">Tables</div>` : ""}${tabs.slice(0, 80).map((t) => `<div class="sr" data-t="${esc(UP(t.name))}"><div class="row1"><span class="kdot" style="background:${esc(t.color || "#94a3b8")}"></span><span class="mono">${esc(t.name)}</span><small class="grow">${esc(t.label)}</small>${add(t)}</div>${mod(t)}</div>`).join("")}
      ${cols.length ? `<div class="mt-sub">Champs</div>` : ""}${cols.slice(0, 150).map(([t, c]) => `<div class="sr" data-t="${esc(UP(t.name))}" data-c="${esc(UP(c.name))}"><div class="row1"><span class="mono">${esc(t.name)}.<b>${esc(c.name)}</b></span><small class="grow">${esc(c.label)}</small>${add(t)}</div>${mod(t)}</div>`).join("")}`;
    $$(".sr", side).forEach((el) => (el.onclick = (e) => {
      const a = e.target.closest("[data-add]");
      $("[data-q]", main).value = "";
      showTable(el.dataset.t, el.dataset.c, !!a);
    }));
  }
  async function renderDetail(t) {
    const rels = S.relations.map((r, i) => ({ ...r, i })).filter((r) => r.from_table.toUpperCase() === t.name.toUpperCase() || r.to_table.toUpperCase() === t.name.toUpperCase());
    side.innerHTML = `<div class="tdetail"><div class="row"><button class="btn sm ghost" data-back>← Liste</button><span class="grow"></span><button class="btn sm" data-center>Centrer</button></div>
      <h3 class="mono">${esc(t.name)}</h3>
      <label class="lbl">Libellé</label><input class="input" data-f="label" value="${esc(t.label)}">
      <div class="row"><div class="grow"><label class="lbl">Module</label><input class="input" data-f="module" value="${esc(t.module)}"></div><div><label class="lbl">Couleur</label><input type="color" data-f="color" value="${esc(t.color || "#94a3b8")}" style="width:44px;height:34px;border:0"></div></div>
      <label class="lbl">Description</label><textarea class="input" rows="3" data-f="description">${esc(t.description)}</textarea>
      <label class="lbl">Utilisée par</label><div data-usages class="chips"><span class="empty-hint">…</span></div>
      <label class="lbl">Relations (${rels.length})</label>${inModule() && hiddenLinks(t).length ? `<button class="btn sm" data-addall style="margin-bottom:6px">＋ Afficher les ${hiddenLinks(t).length} table(s) liée(s) d'autres domaines</button>` : ""}${rels.map((r) => { const other = UP(r.from_table) === UP(t.name) ? r.to_table : r.from_table, ot = T.get(UP(other)), hid = ot && !vis.has(UP(other));
        return `<div class="cl" style="font-size:12.5px"><span class="mono">${esc(r.from_table)}.${esc(r.from_columns.join(","))} → ${esc(r.to_table)}.${esc(r.to_columns.join(","))}</span> ${ot ? `<a class="rgo" data-go="${esc(UP(other))}" title="${esc(ot.label)} — ${esc(ot.module || "")}">${hid ? (inModule() ? "＋ afficher " : "↗ ") : "◎ "}${esc(other)}</a>` : ""} ${r.kind === "logique" ? `<span class="tag">logique</span> <button class="btn sm ghost danger" data-delrel="${r.id}">✕</button>` : ""}${r.description ? `<div style="color:var(--muted)">${esc(r.description)}</div>` : ""}</div>`; }).join("") || `<span class="empty-hint">aucune</span>`}
      <details style="margin-top:6px"><summary style="cursor:pointer;font-size:13px">+ Déclarer une relation logique (non déclarée en base)</summary>
        <div style="display:flex;flex-direction:column;gap:6px;margin-top:6px"><select class="input" data-rc>${t.columns.map((c) => `<option>${esc(c.name)}</option>`).join("")}</select>
        <input class="input mono" list="tbl-list" data-rt placeholder="Table cible"><input class="input mono" data-rtc placeholder="Colonne cible"><input class="input" data-rd placeholder="Description (facultatif)">
        <button class="btn sm primary" data-addrel>Ajouter</button></div></details>
      <label class="lbl">Colonnes (${t.columns.length})</label>${t.columns.map((c) => `<div class="cl ${hlCol === `${t.name}.${c.name}`.toUpperCase() ? "sel" : ""}" ${hlCol === `${t.name}.${c.name}`.toUpperCase() ? 'style="background:#fef3c7"' : ""}><span class="cn">${c.pk ? "🔑 " : ""}${esc(c.name)}</span> <span class="ct">${esc(c.type)}${c.nullable ? " null" : ""}</span>
        <input class="input" style="margin-top:3px" data-cl="${c.id}" data-k="label" value="${esc(c.label)}" placeholder="Libellé"><textarea class="input" rows="1" style="margin-top:3px" data-cl="${c.id}" data-k="description" placeholder="Description">${esc(c.description)}</textarea></div>`).join("")}</div>`;
    $("[data-back]", side).onclick = () => { sel = null; applyHighlight(); renderSide(); };
    $$("[data-go]", side).forEach((a) => (a.onclick = () => showTable(a.dataset.go, null, true)));
    const aa = $("[data-addall]", side); if (aa) aa.onclick = () => { pin(hiddenLinks(t)); };
    $("[data-center]", side).onclick = () => center(t.name.toUpperCase());
    $$("[data-f]", side).forEach((inp) => (inp.onchange = async () => {
      t[inp.dataset.f] = inp.value;
      await api(`/api/tables/${t.id}`, { method: "PUT", json: { [inp.dataset.f]: inp.value } });
      if (inp.dataset.f === "module") { buildMods(); computeVis(); applyPositions(); }
      if (inp.dataset.f === "color" || inp.dataset.f === "module" || inp.dataset.f === "label") { drawCards(); applyHighlight(); }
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
    const box = sel === UP(t.name) && $("[data-usages]", side); // une autre table a pu être choisie entre-temps
    if (box) box.innerHTML = us.length ? us.map((u) => `<a class="ref r-${esc(u.kind === "libre" ? "page" : u.kind)}" href="#/page/${u.id}" title="${esc(KINDS[u.kind] || "")}${u.columns ? " · colonnes : " + esc(u.columns) : ""}">${esc(u.title)}${u.usage ? ` <small>(${esc(u.usage)})</small>` : ""}</a>`).join("") : `<span class="empty-hint">aucune page ne cite cette table</span>`;
  }
  function selectTable(name) { sel = name; paths = []; closePathBox(); applyHighlight(); renderSide(); }
  async function reload() {
    await flushSaves();
    const keep = new Map(S.tables.map((t) => [UP(t.name), t]));
    S = await api(`/api/dbs/${dbId}`); T = byName(); FK = fkCols();
    S.tables.forEach((t) => { const o = keep.get(UP(t.name)); t.gx = t.x; t.gy = t.y; if (o) { t.x = o.x; t.y = o.y; } });
    buildMods(); computeVis(); drawCards(); renderSide();
  }
  $("[data-q]", main).oninput = () => { sel = null; renderSide(); };

  computeVis(); applyPositions(); applyView(); drawCards(); renderOverview(); renderSide();
  const want = params.get("table");
  if (want && T.has(want.toUpperCase())) showTable(want, params.get("col"));
  else if (focus !== "#home" && (!loadView() || S.tables.length < 40)) requestAnimationFrame(() => fit(null, inModule()));
  return () => { flushView(); flushSaves(); };
}
