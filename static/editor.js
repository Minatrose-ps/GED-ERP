// Éditeur de page par blocs.
import { attachSlash } from "./slash.js";
import { diagramSvg, diagramPng, openDiagramEditor, emptyDiagram } from "./diagram.js";
import { KINDS, api, esc, h, $, $$, toast, modal, autocomplete, lookup, pickRef, uploadImage, confirmBox, refHtml } from "./util.js";
import { draftNotice, editedData, resolveConflict, watchEditing } from "./brouillon.js";

const BLOCK_TYPES = [
  ["heading", "Titre de section", "H2 / H3"],
  ["text", "Texte", "Paragraphes, listes, références"],
  ["field", "Champ", "Description d'un champ, lié à une zone"],
  ["screenshot", "Capture annotée", "Image + zones numérotées"],
  ["callout", "Encadré", "Info, attention, astuce…"],
  ["table", "Tableau", "Lignes et colonnes"],
  ["diagram", "Schéma", "Formes et flèches, façon Draw.io"],
  ["image", "Image simple", "Sans zones"],
  ["code", "Code / SQL", "Texte à chasse fixe"],
  ["divider", "Séparateur", "Ligne horizontale"],
];
const TYPE_LABEL = Object.fromEntries(BLOCK_TYPES.map(([t, l]) => [t, l]));
const uid = () => "b" + Math.random().toString(36).slice(2, 9);

function newBlock(type) {
  const b = { id: uid(), type };
  if (type === "heading") Object.assign(b, { level: 2, text: "" });
  if (type === "text" || type === "code") b.text = "";
  if (type === "callout") Object.assign(b, { variant: "info", text: "" });
  if (type === "table") Object.assign(b, { header: true, rows: [["", ""], ["", ""]] });
  if (type === "image") Object.assign(b, { image_id: null, caption: "" });
  if (type === "diagram") Object.assign(b, { data: emptyDiagram(), image_id: null, caption: "" });
  if (type === "screenshot") Object.assign(b, { image_id: null, caption: "", zones: [] });
  if (type === "field") Object.assign(b, { name: "", shot: null, zone: null, column: "", mandatory: false, default: "", text: "" });
  return b;
}

function autosize(t) { t.style.height = "auto"; t.style.height = t.scrollHeight + 2 + "px"; }

/** Insère du texte autour de la sélection d'un textarea. */
function wrapSel(t, before, after = before, placeholder = "texte") {
  const { selectionStart: s, selectionEnd: e, value: v } = t;
  const sel = v.slice(s, e) || placeholder;
  t.value = v.slice(0, s) + before + sel + after + v.slice(e);
  t.selectionStart = s + before.length; t.selectionEnd = s + before.length + sel.length;
  t.focus(); t.dispatchEvent(new Event("input"));
}
function prefixLines(t, mk) {
  const { selectionStart: s, selectionEnd: e, value: v } = t;
  const ls = v.lastIndexOf("\n", s - 1) + 1;
  const lines = v.slice(ls, e).split("\n").map((l, i) => mk(i) + l);
  t.value = v.slice(0, ls) + lines.join("\n") + v.slice(e);
  t.focus(); t.dispatchEvent(new Event("input"));
}
async function insertRef(t) {
  const pos = t.selectionStart;
  const r = await pickRef();
  if (!r) return;
  t.value = t.value.slice(0, pos) + r + t.value.slice(t.selectionEnd);
  t.selectionStart = t.selectionEnd = pos + r.length;
  t.focus(); t.dispatchEvent(new Event("input"));
}

function richTextarea(value, placeholder, onInput, { rows = 2, toolbar = true } = {}) {
  const wrap = h(`<div></div>`);
  if (toolbar) {
    const tb = h(`<div class="mini-tb">
      <button title="Gras (Ctrl+B)" data-a="b"><b>G</b></button><button title="Italique (Ctrl+I)" data-a="i"><i>I</i></button>
      <button title="Code" data-a="c" class="mono">&lt;/&gt;</button><button title="Liste à puces" data-a="ul">• Liste</button>
      <button title="Liste numérotée" data-a="ol">1. Liste</button><button title="Lier une page, un programme, une VE, une table, un schéma BDD… (tapez / dans le texte, ou Ctrl+K)" data-a="ref">🔗 Lier <kbd>/</kbd></button></div>`);
    wrap.appendChild(tb);
  }
  const t = h(`<textarea class="input" rows="${rows}"></textarea>`);
  t.value = value || ""; t.placeholder = placeholder || "";
  attachSlash(t);
  t.addEventListener("input", () => { autosize(t); onInput(t.value); });
  t.addEventListener("keydown", (e) => {
    if (!(e.ctrlKey || e.metaKey)) return;
    if (e.key === "b") { e.preventDefault(); wrapSel(t, "**"); }
    if (e.key === "i") { e.preventDefault(); wrapSel(t, "*"); }
    if (e.key === "k") { e.preventDefault(); insertRef(t); }
  });
  wrap.appendChild(t);
  if (toolbar) $$(".mini-tb button", wrap).forEach((btn) => (btn.onclick = (e) => {
    e.preventDefault();
    const a = btn.dataset.a;
    if (a === "b") wrapSel(t, "**"); if (a === "i") wrapSel(t, "*"); if (a === "c") wrapSel(t, "`");
    if (a === "ul") prefixLines(t, () => "- "); if (a === "ol") prefixLines(t, (i) => `${i + 1}. `);
    if (a === "ref") insertRef(t);
  }));
  requestAnimationFrame(() => autosize(t));
  return wrap;
}

/**
 * Ouvre l'éditeur sur `page` (copie de travail) dans `root`.
 * Renvoie une fonction `isDirty()`.
 */
/** `draft` : brouillon à reprendre ; `onRestart` : repartir de la page enregistrée ; `onCopied(id)` : saisie gardée dans une nouvelle page. */
export function openEditor(root, original, { draft, onSaved, onCancel, onRestart, onCopied }) {
  const page = Object.assign(structuredClone(original), draft?.data);
  page.content = page.content || { blocks: [], meta: {} };
  page.content.blocks = page.content.blocks || [];
  page.content.meta = Object.assign({ deps: [], tables: [] }, page.content.meta || {});
  const blocks = page.content.blocks;
  let dirty = !!draft, activeId = null, editing = null;
  const touch = () => { dirty = true; editing?.touched(); };

  root.innerHTML = `<div class="editor">
    <div class="ed-bar">
      <button class="btn primary" data-save>💾 Enregistrer</button><button class="btn" data-cancel>Annuler</button><span class="ed-state" data-state aria-live="polite"></span>
      <span class="grow"></span>
      <button class="btn" data-md title="Convertir du Markdown (par ex. produit par Copilot) en blocs">📋 Coller du Markdown</button>
      ${page.is_template ? `<span class="kind k-libre">Template</span>` : ""}
    </div>
    <div data-notice></div>
    <div class="ed-ident">
      <div class="ed-step"><i>1</i>Identité de la page</div>
      <input class="ed-title" data-title placeholder="Titre de la page">
      <div class="ed-meta">
        <div><label class="lbl">Type</label><select class="input" data-kind>${Object.entries(KINDS).map(([k, l]) => `<option value="${k}">${esc(l)}</option>`).join("")}</select></div>
        <div><label class="lbl">Code (programme, VE…)</label><input class="input mono" data-code placeholder="ex. VTE010"></div>
        <div><label class="lbl">Module</label><input class="input" data-module placeholder="${esc(original.module_effectif || "ex. Ventes")}" title="Laissé vide : déduit de l'arborescence"></div>
      </div>
      <div style="margin-top:10px"><label class="lbl">Résumé</label><input class="input" data-summary placeholder="Une phrase qui dit à quoi sert cette page"></div>
    </div>
    <div class="ed-deps-wrap"><div class="ed-step"><i>2</i>Ce que la page utilise</div><div class="ed-section" data-deps></div></div>
    <div class="ed-step"><i>3</i>Contenu, section par section</div>
    <div data-blocks></div>
  </div>`;
  const $t = $("[data-title]", root), $k = $("[data-kind]", root), $c = $("[data-code]", root), $s = $("[data-summary]", root), $m = $("[data-module]", root);
  $t.value = page.title || ""; $k.value = page.kind || "libre"; $c.value = page.code || ""; $s.value = page.summary || ""; $m.value = page.module || "";
  $m.oninput = () => { page.module = $m.value; touch(); };
  $t.oninput = () => { page.title = $t.value; touch(); };
  $k.onchange = () => { page.kind = $k.value; touch(); loadSuggestions().then(() => renderBlocks()); };
  $c.oninput = () => { page.code = $c.value; touch(); };
  $s.oninput = () => { page.summary = $s.value; touch(); };
  if (!page.title) setTimeout(() => $t.focus(), 50);
  editing = watchEditing({ page, rev: draft ? draft.base_rev : original.rev, bar: $("[data-state]", root), notice: $("[data-notice]", root) });
  if (draft) draftNotice($(".ed-ident", root).parentElement, original, draft, async () => { dirty = false; await editing.discard(); cleanup(); onRestart(); });

  // ---------- Dépendances déclarées ----------
  const renderDeps = () => {
    const box = $("[data-deps]", root), meta = page.content.meta;
    box.innerHTML = `<h4>🔗 Variables d'environnement, tables de paramétrage, tables de la base, programmes…</h4>
      <div class="chips" data-list></div>
      <div class="row" style="margin-top:8px;flex-wrap:wrap">
        <select class="input" style="width:190px" data-dk><option value="ve">Variable d'env.</option><option value="param">Table de paramétrage</option><option value="table">Table BDD</option>
          <option value="menu">Menu</option><option value="prog">Programme</option><option value="ecran">Écran</option><option value="procedure">Procédure</option></select>
        <input class="input mono" style="width:240px" data-dc placeholder="Code ou nom (autocomplétion)">
        <select class="input" style="width:150px" data-du><option value="">Usage…</option><option value="lecture">lecture</option><option value="ecriture">écriture</option><option value="maj">mise à jour</option><option value="suppression">suppression</option></select>
        <input class="input" style="width:200px" data-dn placeholder="Note (facultatif)">
        <button class="btn" data-dadd>Ajouter</button>
      </div>
      <div style="font-size:12px;color:var(--muted);margin-top:6px">Les références écrites dans le texte (<code>[[ve:CODE]]</code>…) et les colonnes des champs sont ajoutées automatiquement à l'affichage.</div>`;
    const list = $("[data-list]", box);
    meta.deps.forEach((d, i) => {
      const c = h(`<span class="chip-x">${refHtml(d.kind, d.code, d.code)}${d.note ? `<small style="color:var(--muted)">${esc(d.note)}</small>` : ""}<button title="Retirer">✕</button></span>`);
      $("button", c).onclick = () => { meta.deps.splice(i, 1); touch(); renderDeps(); };
      $("a", c).removeAttribute("href");
      list.appendChild(c);
    });
    meta.tables.forEach((t, i) => {
      const c = h(`<span class="chip-x">${refHtml("table", t.table, t.table)}${t.usage ? `<small style="color:var(--muted)">${esc(t.usage)}</small>` : ""}<button title="Retirer">✕</button></span>`);
      $("button", c).onclick = () => { meta.tables.splice(i, 1); touch(); renderDeps(); };
      $("a", c).removeAttribute("href");
      list.appendChild(c);
    });
    if (!meta.deps.length && !meta.tables.length) list.innerHTML = `<span class="empty-hint">Aucune dépendance déclarée.</span>`;
    const dk = $("[data-dk]", box), dc = $("[data-dc]", box), du = $("[data-du]", box), dn = $("[data-dn]", box);
    du.style.display = dk.value === "table" ? "" : "none";
    dk.onchange = () => { du.style.display = dk.value === "table" ? "" : "none"; };
    autocomplete(dc, (q) => lookup(q, dk.value).then((r) => r.filter((x) => x.ref_kind === dk.value)), (it) => { dc.value = it.target; });
    const add = () => {
      const code = dc.value.trim();
      if (!code) return;
      if (dk.value === "table") meta.tables.push({ table: code, usage: du.value, note: dn.value.trim() });
      else meta.deps.push({ kind: dk.value, code, note: dn.value.trim() });
      touch(); renderDeps();
    };
    $("[data-dadd]", box).onclick = add;
    dc.onkeydown = (e) => { if (e.key === "Enter" && !$(".ac-list")) add(); };
  };
  renderDeps();

  // ---------- Blocs ----------
  const container = $("[data-blocks]", root);
  const insertAt = (idx, type) => {
    const b = newBlock(type);
    if (type === "field") {
      const prevShot = [...blocks.slice(0, idx)].reverse().find((x) => x.type === "screenshot");
      if (prevShot) b.shot = prevShot.id;
    }
    blocks.splice(idx, 0, b); touch(); renderBlocks(b.id);
    if (type === "diagram") setTimeout(() => $(`.eblk[data-id="${CSS.escape(b.id)}"] [data-open]`, container)?.click(), 50);
    return b;
  };
  const insertBar = (idx) => {
    const bar = h(`<div class="insert"><button title="Ajouter un bloc ici">+</button></div>`);
    $("button", bar).onclick = (e) => {
      e.stopPropagation();
      $$(".add-menu", root).forEach((m) => m.remove());
      const menu = h(`<div class="add-menu">${BLOCK_TYPES.map(([t, l, d]) => `<button data-t="${t}">${esc(l)}<small>${esc(d)}</small></button>`).join("")}</div>`);
      $$("button", menu).forEach((btn) => (btn.onclick = () => { menu.remove(); insertAt(idx, btn.dataset.t); }));
      bar.appendChild(menu);
      setTimeout(() => document.addEventListener("click", () => menu.remove(), { once: true }), 0);
    };
    return bar;
  };

  const shotOptions = () => {
    const opts = [];
    blocks.filter((b) => b.type === "screenshot").forEach((s, si) => (s.zones || []).forEach((z, i) => opts.push({ value: `${s.id}|${z.id}`, label: `Capture ${si + 1}${s.caption ? " « " + s.caption + " »" : ""} — zone ${z.n || i + 1}` })));
    return opts;
  };

  function blockEditor(b, idx) {
    const el = h(`<div class="eblk ${b.type === "heading" ? "h" : ""}" data-id="${esc(b.id)}"><div class="eb-head"><span>${esc(TYPE_LABEL[b.type] || b.type)}</span><span class="sp"></span>
      <button class="btn sm ghost" data-up title="Monter">↑</button><button class="btn sm ghost" data-down title="Descendre">↓</button>
      <button class="btn sm ghost" data-dup title="Dupliquer">⧉</button><button class="btn sm ghost danger" data-del title="Supprimer">🗑</button></div><div data-body></div></div>`);
    const body = $("[data-body]", el);
    el.addEventListener("focusin", () => (activeId = b.id));
    el.addEventListener("mousedown", () => (activeId = b.id));
    $("[data-up]", el).onclick = () => { if (idx > 0) { [blocks[idx - 1], blocks[idx]] = [blocks[idx], blocks[idx - 1]]; touch(); renderBlocks(b.id); } };
    $("[data-down]", el).onclick = () => { if (idx < blocks.length - 1) { [blocks[idx + 1], blocks[idx]] = [blocks[idx], blocks[idx + 1]]; touch(); renderBlocks(b.id); } };
    $("[data-dup]", el).onclick = () => { const c = structuredClone(b); c.id = uid(); if (c.zones) c.zones.forEach((z) => (z.id = uid())); blocks.splice(idx + 1, 0, c); touch(); renderBlocks(c.id); };
    $("[data-del]", el).onclick = async () => {
      const empty = !b.text && !b.image_id && !b.name && !(b.rows || []).flat().some(Boolean);
      if (!empty && !(await confirmBox("Supprimer ce bloc ?", "Supprimer"))) return;
      blocks.splice(idx, 1);
      if (b.type === "screenshot") blocks.forEach((f) => { if (f.type === "field" && f.shot === b.id) { f.shot = null; f.zone = null; } });
      touch(); renderBlocks();
    };

    switch (b.type) {
      case "heading": {
        const row = h(`<div class="row"><select class="input" style="width:90px"><option value="1">H1</option><option value="2">H2</option><option value="3">H3</option></select><input class="input htext grow" placeholder="Titre de section"></div>`);
        const [sel, inp] = [$("select", row), $("input", row)];
        sel.value = String(b.level || 2); inp.value = b.text || ""; inp.placeholder = b.hint || "Titre de section";
        sel.onchange = () => { b.level = +sel.value; touch(); };
        inp.oninput = () => { b.text = inp.value; touch(); };
        body.appendChild(row);
        break;
      }
      case "text":
        body.appendChild(richTextarea(b.text, b.hint || "Écrivez… (/ pour lier une page, une VE, une table…, **gras**, *italique*, - liste)", (v) => { b.text = v; touch(); }));
        break;
      case "callout": {
        const sel = h(`<select class="input" style="width:200px;margin-bottom:6px"><option value="info">ℹ️ Information</option><option value="warn">⚠️ Attention</option><option value="danger">⛔ Important / danger</option><option value="tip">💡 Astuce</option></select>`);
        sel.value = b.variant || "info";
        sel.onchange = () => { b.variant = sel.value; touch(); };
        body.append(sel, richTextarea(b.text, b.hint || "Contenu de l'encadré", (v) => { b.text = v; touch(); }));
        break;
      }
      case "code": {
        const t = h(`<textarea class="input mono" rows="4" spellcheck="false"></textarea>`);
        t.value = b.text || "";
        t.oninput = () => { b.text = t.value; autosize(t); touch(); };
        t.onkeydown = (e) => { if (e.key === "Tab") { e.preventDefault(); wrapSel(t, "  ", "", ""); } };
        body.appendChild(t); requestAnimationFrame(() => autosize(t));
        break;
      }
      case "divider": body.innerHTML = `<hr style="border:0;border-top:1px solid var(--line-2)">`; break;
      case "table": body.appendChild(tableEditor(b)); break;
      case "image": case "screenshot": body.appendChild(imageEditor(b)); break;
      case "diagram": body.appendChild(diagramEditor(b)); break;
      case "field": body.appendChild(fieldEditor(b)); break;
    }
    return el;
  }

  function tableEditor(b) {
    if (!b.rows?.length) b.rows = [["", ""], ["", ""]];
    const wrap = h(`<div><div class="tbl-edit"></div><div class="row" style="margin-top:6px;flex-wrap:wrap">
      <button class="btn sm" data-ar>+ Ligne</button><button class="btn sm" data-ac>+ Colonne</button>
      <button class="btn sm" data-dr>− Ligne</button><button class="btn sm" data-dc>− Colonne</button>
      <label style="font-size:13px"><input type="checkbox" data-h> 1re ligne = en-tête</label></div></div>`);
    const draw = () => {
      const t = $(".tbl-edit", wrap);
      t.innerHTML = `<table>${b.rows.map((r, i) => `<tr class="${i === 0 && b.header !== false ? "hdr" : ""}">${r.map((_, j) => `<td><textarea rows="1" data-r="${i}" data-c="${j}"></textarea></td>`).join("")}</tr>`).join("")}</table>`;
      $$("textarea", t).forEach((ta) => {
        ta.value = b.rows[ta.dataset.r][ta.dataset.c] || "";
        attachSlash(ta);
        ta.oninput = () => { b.rows[ta.dataset.r][ta.dataset.c] = ta.value; autosize(ta); touch(); };
        ta.onkeydown = (e) => { if ((e.ctrlKey || e.metaKey) && e.key === "k") { e.preventDefault(); insertRef(ta); } };
        requestAnimationFrame(() => autosize(ta));
      });
    };
    const hc = $("[data-h]", wrap); hc.checked = b.header !== false;
    hc.onchange = () => { b.header = hc.checked; touch(); draw(); };
    $("[data-ar]", wrap).onclick = () => { b.rows.push(b.rows[0].map(() => "")); touch(); draw(); };
    $("[data-ac]", wrap).onclick = () => { b.rows.forEach((r) => r.push("")); touch(); draw(); };
    $("[data-dr]", wrap).onclick = () => { if (b.rows.length > 1) { b.rows.pop(); touch(); draw(); } };
    $("[data-dc]", wrap).onclick = () => { if (b.rows[0].length > 1) { b.rows.forEach((r) => r.pop()); touch(); draw(); } };
    draw();
    return wrap;
  }

  const pending = new Set(); // images de schémas en cours de rendu
  async function setImage(b, file) {
    try {
      const r = await uploadImage(file);
      b.image_id = r.id; touch(); renderBlocks(b.id);
    } catch (e) { toast(e.message, true); }
  }

  function diagramEditor(b) {
    const wrap = h(`<div class="dg-block"><div class="dg-prev" title="Cliquer pour modifier le schéma"></div>
      <div class="row" style="margin-top:6px"><button class="btn primary sm" data-open>✏️ Modifier le schéma</button><input class="input grow" data-cap placeholder="Légende (facultatif)"></div></div>`);
    const prev = $(".dg-prev", wrap), cap = $("[data-cap]", wrap);
    const show = () => { prev.innerHTML = b.data?.nodes?.length ? diagramSvg(b.data, { maxWidth: 860 }) : `<div class="dg-empty">✏️ Schéma vide : cliquez pour dessiner (formes, flèches, texte)</div>`; };
    cap.value = b.caption || ""; cap.oninput = () => { b.caption = cap.value; touch(); };
    const open = () => openDiagramEditor(b.data, async (res) => {
      if (!res) return;
      b.data = res; touch(); show();
      // L'image sert aux exports : l'enregistrement l'attend, et seul le dernier dessin compte
      b.image_id = null;
      const job = diagramPng(res).catch((e) => { console.warn("Rendu PNG du schéma impossible", e); return null; })
        .then((id) => { if (b.data === res) b.image_id = id; }).finally(() => pending.delete(job));
      pending.add(job);
    });
    prev.onclick = open; $("[data-open]", wrap).onclick = open;
    show();
    return wrap;
  }

  function imageEditor(b) {
    const wrap = h(`<div></div>`);
    const cap = h(`<input class="input" placeholder="Légende (ex. Onglet Général)" style="margin-bottom:6px">`);
    cap.value = b.caption || ""; cap.oninput = () => { b.caption = cap.value; touch(); };
    wrap.appendChild(cap);
    const file = h(`<input type="file" accept="image/*" class="hidden">`);
    file.onchange = () => file.files[0] && setImage(b, file.files[0]);
    wrap.appendChild(file);
    if (!b.image_id) {
      const dz = h(`<div class="drop-img" tabindex="0">📷 <b>Collez</b> une capture (Ctrl+V), <b>glissez</b> une image ici ou <b>cliquez</b> pour choisir un fichier.<br><small>Astuce Windows : Win+Maj+S pour capturer une zone de l'écran.</small></div>`);
      dz.onclick = () => file.click();
      dz.ondragover = (e) => { e.preventDefault(); dz.classList.add("over"); };
      dz.ondragleave = () => dz.classList.remove("over");
      dz.ondrop = (e) => { e.preventDefault(); dz.classList.remove("over"); const f = e.dataTransfer.files[0]; f && setImage(b, f); };
      wrap.appendChild(dz);
      return wrap;
    }
    const tools = h(`<div class="row" style="margin:0 0 6px;font-size:13px;color:var(--muted)"><span class="grow">${b.type === "screenshot" ? "✏️ Cliquez-glissez sur l'image pour tracer une zone. Glissez une zone pour la déplacer, le coin pour la redimensionner, Suppr pour l'effacer." : ""}</span><button class="btn sm" data-replace>Remplacer l'image</button></div>`);
    $("[data-replace]", tools).onclick = () => file.click();
    wrap.appendChild(tools);
    if (b.type === "image") { wrap.appendChild(h(`<img src="/api/images/${b.image_id}" style="max-width:100%;border-radius:6px;border:1px solid var(--line)">`)); return wrap; }
    wrap.appendChild(zoneEditor(b));
    return wrap;
  }

  /** Éditeur de zones : tracer, déplacer, redimensionner, lier aux champs. */
  function zoneEditor(b) {
    b.zones = b.zones || [];
    const wrap = h(`<div><div class="zone-editor"><img src="/api/images/${b.image_id}" alt=""></div><div class="zone-list"></div></div>`);
    const stage = $(".zone-editor", wrap), list = $(".zone-list", wrap);
    let selZone = null;
    const renumber = () => b.zones.forEach((z, i) => (z.n = i + 1));
    const fieldsOf = (z) => blocks.filter((f) => f.type === "field" && f.zone === z.id);
    const draw = () => {
      $$(".zone, .draft", stage).forEach((n) => n.remove());
      b.zones.forEach((z, i) => {
        const d = h(`<div class="zone ${selZone === z.id ? "sel" : ""}" data-z="${esc(z.id)}" style="left:${z.x * 100}%;top:${z.y * 100}%;width:${z.w * 100}%;height:${z.h * 100}%"><span class="zn">${z.n || i + 1}</span><span class="rs"></span></div>`);
        stage.appendChild(d);
      });
      list.innerHTML = "";
      b.zones.forEach((z, i) => {
        const fs = fieldsOf(z);
        const row = h(`<div class="zl ${selZone === z.id ? "sel" : ""}"><span class="n">${z.n || i + 1}</span>
          <span class="grow">${fs.length ? fs.map((f) => `<b>${esc(f.name || "(champ sans nom)")}</b>`).join(", ") : `<input class="input zl-lab" data-lab placeholder="Libellé de la zone (infobulle) — citez-la dans le texte avec /zone ${z.n || i + 1}" value="${esc(z.label || "")}">`}</span>
          ${fs.length ? "" : `<button class="btn sm" data-mk>+ Créer le champ</button>`}
          <button class="btn sm ghost" data-up title="Monter (renuméroter)">↑</button><button class="btn sm ghost" data-down title="Descendre">↓</button>
          <button class="btn sm ghost danger" data-rm title="Supprimer la zone">✕</button></div>`);
        row.onclick = () => { selZone = z.id; draw(); };
        $("[data-rm]", row).onclick = (e) => { e.stopPropagation(); removeZone(z.id); };
        $("[data-up]", row).onclick = (e) => { e.stopPropagation(); if (i > 0) { [b.zones[i - 1], b.zones[i]] = [b.zones[i], b.zones[i - 1]]; renumber(); touch(); renderBlocks(b.id); } };
        $("[data-down]", row).onclick = (e) => { e.stopPropagation(); if (i < b.zones.length - 1) { [b.zones[i + 1], b.zones[i]] = [b.zones[i], b.zones[i + 1]]; renumber(); touch(); renderBlocks(b.id); } };
        const lab = $("[data-lab]", row);
        if (lab) { lab.onclick = (e) => e.stopPropagation(); lab.oninput = () => { z.label = lab.value; touch(); }; }
        const mk = $("[data-mk]", row);
        if (mk) mk.onclick = (e) => { e.stopPropagation(); createFieldFor(z); };
        list.appendChild(row);
      });
    };
    const removeZone = (id) => {
      b.zones = b.zones.filter((z) => z.id !== id);
      blocks.forEach((f) => { if (f.type === "field" && f.zone === id) f.zone = null; });
      renumber(); touch(); renderBlocks(b.id);
    };
    /** Lie la nouvelle zone au premier champ de cette capture sans zone, sinon crée un champ. */
    const bindNewZone = (z) => {
      const free = blocks.find((f) => f.type === "field" && !f.zone && (f.shot === b.id || !f.shot));
      if (free) { free.zone = z.id; free.shot = b.id; touch(); renderBlocks(b.id); toast(`Zone ${z.n} liée au champ « ${free.name || "sans nom"} »`); return; }
      createFieldFor(z);
    };
    const createFieldFor = (z) => {
      const f = newBlock("field"); f.shot = b.id; f.zone = z.id;
      // Insère après le dernier champ de cette capture (ou juste après la capture)
      let at = blocks.indexOf(b) + 1;
      blocks.forEach((x, i) => { if (x.type === "field" && x.shot === b.id) at = Math.max(at, i + 1); });
      blocks.splice(at, 0, f); touch(); renderBlocks(f.id, true);
    };
    const rel = (e) => {
      const r = $("img", stage).getBoundingClientRect();
      return { x: Math.min(Math.max((e.clientX - r.left) / r.width, 0), 1), y: Math.min(Math.max((e.clientY - r.top) / r.height, 0), 1) };
    };
    stage.addEventListener("mousedown", (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      const zEl = e.target.closest(".zone");
      const p0 = rel(e);
      if (zEl) {
        const z = b.zones.find((x) => x.id === zEl.dataset.z);
        selZone = z.id; draw();
        const resize = e.target.classList.contains("rs");
        const start = { ...z };
        const move = (ev) => {
          const p = rel(ev), dx = p.x - p0.x, dy = p.y - p0.y;
          if (resize) { z.w = Math.max(0.01, Math.min(1 - z.x, start.w + dx)); z.h = Math.max(0.01, Math.min(1 - z.y, start.h + dy)); }
          else { z.x = Math.min(Math.max(0, start.x + dx), 1 - z.w); z.y = Math.min(Math.max(0, start.y + dy), 1 - z.h); }
          const d = $(`.zone[data-z="${CSS.escape(z.id)}"]`, stage);
          Object.assign(d.style, { left: z.x * 100 + "%", top: z.y * 100 + "%", width: z.w * 100 + "%", height: z.h * 100 + "%" });
        };
        const up = () => { document.removeEventListener("mousemove", move); document.removeEventListener("mouseup", up); touch(); };
        document.addEventListener("mousemove", move); document.addEventListener("mouseup", up);
        return;
      }
      const draft = h(`<div class="draft"></div>`);
      stage.appendChild(draft);
      let rect = null;
      const move = (ev) => {
        const p = rel(ev);
        rect = { x: Math.min(p0.x, p.x), y: Math.min(p0.y, p.y), w: Math.abs(p.x - p0.x), h: Math.abs(p.y - p0.y) };
        Object.assign(draft.style, { left: rect.x * 100 + "%", top: rect.y * 100 + "%", width: rect.w * 100 + "%", height: rect.h * 100 + "%" });
      };
      const up = () => {
        document.removeEventListener("mousemove", move); document.removeEventListener("mouseup", up);
        draft.remove();
        if (!rect || rect.w < 0.008 || rect.h < 0.008) { selZone = null; draw(); return; }
        const z = { id: uid(), n: b.zones.length + 1, ...rect };
        b.zones.push(z); selZone = z.id; touch();
        bindNewZone(z);
      };
      document.addEventListener("mousemove", move); document.addEventListener("mouseup", up);
    });
    wrap.tabIndex = 0;
    wrap.addEventListener("keydown", (e) => { if ((e.key === "Delete" || e.key === "Backspace") && selZone && e.target === wrap) { e.preventDefault(); removeZone(selZone); } });
    stage.addEventListener("mousedown", () => wrap.focus());
    draw();
    return wrap;
  }

  function fieldEditor(b) {
    const wrap = h(`<div class="field-edit">
      <div><label class="lbl">Nom du champ (tel qu'affiché à l'écran)</label><input class="input" data-n></div>
      <div><label class="lbl">Zone sur la capture</label><select class="input" data-z></select></div>
      <div><label class="lbl">Colonne en base (TABLE.COLONNE)</label><input class="input mono" data-col placeholder="ex. CLIENT.CODE_CLI"></div>
      <div class="row" style="align-items:end"><div class="grow"><label class="lbl">Valeur par défaut</label><input class="input" data-def></div>
        <label style="white-space:nowrap;font-size:14px;padding-bottom:8px"><input type="checkbox" data-req> Obligatoire</label></div>
      <div class="full"><label class="lbl">Description</label><div data-desc></div></div></div>`);
    const n = $("[data-n]", wrap), z = $("[data-z]", wrap), col = $("[data-col]", wrap), def = $("[data-def]", wrap), req = $("[data-req]", wrap);
    n.value = b.name || ""; col.value = b.column || ""; def.value = b.default || ""; req.checked = !!b.mandatory;
    z.innerHTML = `<option value="">— aucune —</option>` + shotOptions().map((o) => `<option value="${esc(o.value)}">${esc(o.label)}</option>`).join("");
    z.value = b.zone ? `${b.shot}|${b.zone}` : "";
    n.oninput = () => { b.name = n.value; touch(); };
    z.onchange = () => { const [s, zz] = z.value.split("|"); b.shot = s || b.shot; b.zone = zz || null; touch(); };
    col.oninput = () => { b.column = col.value; touch(); };
    autocomplete(col, (q) => lookup(q, "table").then((r) => r.filter((x) => x.target.includes("."))), (it) => { col.value = it.target; b.column = it.target; touch(); });
    def.oninput = () => { b.default = def.value; touch(); };
    req.onchange = () => { b.mandatory = req.checked; touch(); };
    $("[data-desc]", wrap).appendChild(richTextarea(b.text, b.hint || "Rôle du champ, règles de saisie, contrôles, valeurs possibles…", (v) => { b.text = v; touch(); }));
    return wrap;
  }

  // ---------- Sections ----------
  // Une section commence à chaque titre de niveau 1 ou 2 ; ce qui précède forme l'introduction.
  const isSec = (b) => b.type === "heading" && (b.level || 2) <= 2;
  const sections = () => {
    const out = [];
    blocks.forEach((b, i) => {
      if (isSec(b) || !out.length) out.push({ start: i, head: isSec(b) ? b : null, end: i + 1 });
      else out[out.length - 1].end = i + 1;
    });
    return out;
  };
  // Sections proposées : celles du template correspondant au type de page.
  let suggestions = [];
  async function loadSuggestions() {
    try {
      const list = await api("/api/templates");
      const tpl = list.find((t) => t.id === page.template_id) || list.find((t) => t.kind === (page.kind || "libre"));
      if (!tpl || page.is_template) { suggestions = []; return; }
      const full = await api(`/api/pages/${tpl.id}`);
      const tb = full.content.blocks || [];
      suggestions = [];
      tb.forEach((b) => { if (isSec(b)) suggestions.push({ title: b.text || "Section", blocks: [] }); else if (suggestions.length) suggestions[suggestions.length - 1].blocks.push(b); });
    } catch { suggestions = []; }
  }
  const SEC_QUICK = [["text", "¶ Texte"], ["field", "▣ Champ"], ["screenshot", "📷 Capture"], ["diagram", "◇ Schéma"], ["callout", "⚠ Encadré"], ["table", "▦ Tableau"], ["heading", "Sous-titre"]];
  const addSection = (title, tplBlocks = []) => {
    const head = { ...newBlock("heading"), level: 2, text: title };
    const fresh = tplBlocks.length ? tplBlocks.map((x) => { const c = structuredClone(x); c.id = uid(); if (c.zones) c.zones = []; return c; }) : [newBlock("text")];
    if (fresh.some((x) => x.type === "heading")) fresh.forEach((x) => { if (x.type === "heading") x.level = 3; });
    blocks.push(head, ...fresh); touch(); renderBlocks(fresh[0].id);
  };

  function renderBlocks(focusId, focusName = false) {
    container.innerHTML = "";
    const secs = sections();
    secs.forEach((sec, si) => {
      const card = h(`<section class="sec ${sec.head ? "" : "intro"}" data-hid="${esc(sec.head?.id || "")}"><header class="sec-head"></header><div class="sec-body"></div><footer class="sec-foot"></footer></section>`);
      const head = $(".sec-head", card), body = $(".sec-body", card), foot = $(".sec-foot", card);
      if (sec.head) {
        const n = secs.filter((x) => x.head).indexOf(sec) + 1;
        head.innerHTML = `<span class="sec-n">${n}</span><input class="sec-title" placeholder="Titre de la section"><span class="grow"></span>
          <button class="btn sm ghost" data-su title="Monter la section">↑</button><button class="btn sm ghost" data-sd title="Descendre la section">↓</button><button class="btn sm ghost danger" data-sx title="Supprimer la section">🗑</button>`;
        const inp = $(".sec-title", head); inp.value = sec.head.text || ""; inp.oninput = () => { sec.head.text = inp.value; touch(); };
        head.addEventListener("focusin", () => (activeId = sec.head.id));
        const move = (dir) => {
          const j = si + dir; if (j < 0 || j >= secs.length || !secs[j].head) return;
          const [A, B] = dir < 0 ? [secs[j], sec] : [sec, secs[j]];
          const a = blocks.slice(A.start, A.end), bb = blocks.slice(B.start, B.end);
          blocks.splice(A.start, B.end - A.start, ...bb, ...a); touch(); renderBlocks(sec.head.id);
        };
        $("[data-su]", head).onclick = () => move(-1);
        $("[data-sd]", head).onclick = () => move(1);
        $("[data-sx]", head).onclick = async () => {
          const filled = blocks.slice(sec.start + 1, sec.end).some((x) => x.text || x.image_id || x.name);
          if (filled && !(await confirmBox(`Supprimer la section « ${sec.head.text || "sans titre"} » et son contenu ?`, "Supprimer"))) return;
          blocks.splice(sec.start, sec.end - sec.start); touch(); renderBlocks();
        };
      } else {
        head.innerHTML = `<span class="sec-n">·</span><b>Introduction</b><span class="sec-hint">texte avant la première section</span>`;
      }
      const from = sec.head ? sec.start + 1 : sec.start;
      body.appendChild(insertBar(from));
      for (let i = from; i < sec.end; i++) { body.appendChild(blockEditor(blocks[i], i)); body.appendChild(insertBar(i + 1)); }
      foot.innerHTML = `<span>Ajouter dans cette section :</span>${SEC_QUICK.map(([t, l]) => `<button class="btn sm" data-q="${t}">${l}</button>`).join("")}`;
      $$("[data-q]", foot).forEach((btn) => (btn.onclick = () => { const nb = insertAt(sec.end, btn.dataset.q); if (nb.type === "heading") { nb.level = 3; renderBlocks(nb.id); } }));
      container.appendChild(card);
    });
    // Ajout de section
    const present = new Set(blocks.filter(isSec).map((b) => (b.text || "").trim().toLowerCase()));
    const sugg = suggestions.filter((x) => !present.has(x.title.trim().toLowerCase()));
    const adder = h(`<div class="sec-add"><div class="sec-add-t">＋ Ajouter une section</div>
      ${sugg.length ? `<div class="sec-add-l">Sections conseillées pour ${esc(KINDS[page.kind] ? "« " + KINDS[page.kind] + " »" : "ce type de page")} :</div><div class="sec-sugg">${sugg.map((x, i) => `<button class="btn" data-sg="${i}">＋ ${esc(x.title)}</button>`).join("")}</div>` : ""}
      <div class="row" style="margin-top:10px"><input class="input" style="max-width:340px" data-free placeholder="Ou une section libre : son titre…"><button class="btn primary" data-addfree>Ajouter</button></div></div>`);
    $$("[data-sg]", adder).forEach((btn) => (btn.onclick = () => { const x = sugg[+btn.dataset.sg]; addSection(x.title, x.blocks); }));
    const free = $("[data-free]", adder);
    const addFree = () => addSection(free.value.trim() || "Nouvelle section");
    $("[data-addfree]", adder).onclick = addFree;
    free.onkeydown = (e) => { if (e.key === "Enter") addFree(); };
    container.appendChild(adder);
    if (focusId) {
      const el = $(`.eblk[data-id="${CSS.escape(focusId)}"]`, container) || $(`.sec[data-hid="${CSS.escape(focusId)}"]`, container);
      if (el) {
        activeId = focusId;
        const r = el.getBoundingClientRect();
        if (r.top < 60 || r.top > innerHeight - 80) el.scrollIntoView({ block: "center" });
        const f = focusName ? $("[data-n]", el) : $("textarea, input:not([type=checkbox])", el);
        if (f && el.classList.contains("eblk")) f.focus();
      }
    }
  }
  loadSuggestions().then(() => renderBlocks());

  // ---------- Coller une image n'importe où dans l'éditeur ----------
  const onPaste = (e) => {
    const item = [...(e.clipboardData?.items || [])].find((i) => i.type.startsWith("image/"));
    if (!item) return;
    e.preventDefault();
    const file = item.getAsFile();
    let target = blocks.find((b) => b.id === activeId && (b.type === "screenshot" || b.type === "image") && !b.image_id);
    if (!target) {
      const idx = activeId ? blocks.findIndex((b) => b.id === activeId) + 1 : blocks.length;
      target = newBlock("screenshot"); blocks.splice(idx, 0, target);
    }
    setImage(target, file);
  };
  document.addEventListener("paste", onPaste);

  // ---------- Markdown ----------
  $("[data-md]", root).onclick = () => {
    const m = modal({ title: "Coller du Markdown", body: `<p style="margin-top:0">Collez du Markdown (titres <code>#</code>, listes, tableaux <code>| a | b |</code>, encadrés <code>&gt; [!WARNING]</code>, blocs de code). Il sera converti en blocs et ajouté à la fin de la page.</p><textarea class="input mono" rows="14" data-src></textarea>`, footer: `<button class="btn primary" data-go>Convertir et ajouter</button>`, wide: true });
    $("[data-go]", m.el).onclick = async () => {
      const md = $("[data-src]", m.el).value;
      if (!md.trim()) return;
      const nb = await api("/api/md2blocks", { method: "POST", json: { markdown: md } });
      nb.forEach((b) => (b.id = uid()));
      blocks.push(...nb); touch(); m.close(); renderBlocks(nb[0]?.id);
    };
  };

  // ---------- Enregistrement ----------
  let saving = false;
  const save = async () => {
    if (saving) return;
    if (!page.title.trim()) { toast("Le titre est obligatoire", true); $t.focus(); return; }
    blocks.forEach((b) => { if (b.type === "screenshot") (b.zones || []).forEach((z, i) => (z.n = i + 1)); });
    saving = true;
    try {
      while (pending.size) await Promise.all(pending);
      await editing.settle();
      const put = () => api(`/api/pages/${page.id}`, { method: "PUT", json: { ...editedData(page), base_rev: editing.rev() } });
      let copied = null;
      try { await put(); } catch (e) {
        if (e.status !== 409) throw e;
        const choice = await resolveConflict(page);
        if (!choice) { editing.touched(); saving = false; return; }
        if (choice.action === "copie") { copied = choice.id; await editing.discard(); } else { editing.rebase(choice.rev); await put(); }
      }
      dirty = false; toast(copied ? "Votre version est dans une nouvelle page" : "Page enregistrée");
      cleanup();
      if (copied) onCopied(copied); else onSaved && onSaved();
    } catch (e) { editing.touched(); toast(e.message, true); }
    saving = false;
  };
  const onKey = (e) => { if ((e.ctrlKey || e.metaKey) && e.key === "s") { e.preventDefault(); save(); } };
  document.addEventListener("keydown", onKey);
  const cleanup = () => { document.removeEventListener("keydown", onKey); document.removeEventListener("paste", onPaste); editing.stop(); };
  $("[data-save]", root).onclick = save;
  $("[data-cancel]", root).onclick = async () => {
    if (dirty && !(await confirmBox("Abandonner les modifications non enregistrées ?", "Abandonner"))) return;
    if (dirty) await editing.discard();
    dirty = false; cleanup(); onCancel && onCancel();
  };
  return { isDirty: () => dirty, flush: editing.flush, unsent: editing.unsent, cleanup };
}
