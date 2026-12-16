// Affichage d'une page : blocs, dépendances, et panneau de capture synchronisé au défilement.
import { diagramSvg } from "./diagram.js";
import { KINDS, SHORT, esc, inline, mdText, refHtml, plain, h, $, $$, modal, frDate } from "./util.js";

const CALLOUT_ICONS = { info: "ℹ️", warn: "⚠️", danger: "⛔", tip: "💡" };
const USAGE_LABELS = { lecture: "lecture", ecriture: "écriture", "écriture": "écriture", maj: "mise à jour", suppression: "suppression" };

/** Numéro affiché d'une zone (n stocké, sinon position). */
export function zoneNumber(shot, zoneId) {
  const i = (shot?.zones || []).findIndex((z) => z.id === zoneId);
  return i < 0 ? null : (shot.zones[i].n || i + 1);
}

function fieldInfo(page, b) {
  const col = (b.column || "").trim();
  const r = col ? page.resolved?.[`table:${col.toUpperCase()}`] : null;
  return { col, type: r?.info?.column?.type || "", colDesc: r?.info?.column?.description || "" };
}

function depsHtml(page) {
  const meta = page.content.meta || {};
  const groups = { ve: [], param: [], table: [], menu: [], prog: [], ecran: [], procedure: [], db: [], page: [] };
  const seen = new Set();
  const add = (kind, target, extra = "") => {
    const k = `${kind}:${target.toUpperCase()}`;
    if (seen.has(k) || !groups[kind]) return;
    seen.add(k);
    groups[kind].push(refHtml(kind, target, kind === "db" ? target.replace("/", " › ") : target, page.resolved) + extra);
  };
  (meta.deps || []).forEach((d) => d.code && add(d.kind, d.code, d.note ? `<span class="usage">${esc(d.note)}</span>` : ""));
  (meta.tables || []).forEach((t) => t.table && add("table", t.table, t.usage ? `<span class="usage">${esc(USAGE_LABELS[t.usage] || t.usage)}</span>` : ""));
  // Références citées dans le texte
  const scan = (s) => String(s || "").replace(/\[\[([a-z]+):([^\]|]+)(\|[^\]]*)?\]\]/gi, (_, k, t) => { add(k.toLowerCase(), t.trim()); return ""; });
  for (const b of page.content.blocks || []) {
    scan(b.text); scan(b.caption);
    (b.rows || []).forEach((r) => r.forEach(scan));
    if (b.type === "field" && b.column) add("table", b.column.split(".")[0]);
  }
  const labels = { ve: "Variables d'environnement", param: "Tables de paramétrage", table: "Tables de la base", menu: "Menus", prog: "Programmes", ecran: "Écrans", procedure: "Procédures", db: "Schémas de base de données", page: "Pages liées" };
  const rows = Object.entries(groups).filter(([, v]) => v.length)
    .map(([k, v]) => `<div class="dep-k"><span class="kdot" style="background:var(--k-${k})"></span>${labels[k]}</div><div class="dep-v">${v.join("")}</div>`).join("");
  if (!rows) return "";
  return `<div class="deps"><h4>🔗 Ce programme fait appel à</h4><div class="dep-grid">${rows}</div></div>`.replace("Ce programme fait appel à", page.kind === "prog" ? "Ce programme fait appel à" : "Dépendances");
}

function blockHtml(page, b, mode) {
  const R = page.resolved || {};
  const blocks = page.content.blocks || [];
  switch (b.type) {
    case "heading": {
      const l = Math.min(Math.max(+b.level || 2, 1), 3) + 0;
      return `<h${l} id="h-${esc(b.id)}">${inline(b.text, R)}</h${l}>`;
    }
    case "text": return b.text ? mdText(b.text, R) : (mode === "print" ? "" : `<p class="empty-hint">${esc(b.hint || "")}</p>`);
    case "callout": return `<div class="callout ${esc(b.variant || "info")}"><span class="ci">${CALLOUT_ICONS[b.variant] || "ℹ️"}</span><div>${mdText(b.text || "", R) || `<span class="empty-hint">${esc(b.hint || "")}</span>`}</div></div>`;
    case "code": return `<pre><code>${esc(b.text || "")}</code></pre>`;
    case "divider": return `<hr>`;
    case "diagram":
      if (!b.data?.nodes?.length) return mode === "print" ? "" : `<p class="empty-hint">◇ Schéma à dessiner (mode Modifier).</p>`;
      return `<figure class="dg-fig">${diagramSvg(b.data, { resolved: mode === "print" ? null : page.resolved })}${b.caption ? `<figcaption>${esc(b.caption)}</figcaption>` : ""}</figure>`;
    case "table": {
      const rows = b.rows || [];
      return `<div style="overflow:auto"><table class="t">${rows.map((r, i) => `<tr>${r.map((c) => i === 0 && b.header !== false ? `<th>${inline(c, R)}</th>` : `<td>${mdText(c, R)}</td>`).join("")}</tr>`).join("")}</table></div>`;
    }
    case "image":
      return b.image_id ? `<figure><img src="/api/images/${b.image_id}" alt="" loading="lazy">${b.caption ? `<figcaption>${esc(b.caption)}</figcaption>` : ""}</figure>` : "";
    case "screenshot":
      if (!b.image_id) return mode === "print" ? "" : `<p class="empty-hint">📷 Capture d'écran à ajouter (mode Modifier).</p>`;
      if (mode === "print") return `<figure><img src="/api/pages/${page.id}/shot/${encodeURIComponent(b.id)}?v=${encodeURIComponent(page.updated_at)}" alt="">${b.caption ? `<figcaption>${esc(b.caption)}</figcaption>` : ""}</figure>`;
      return `<div class="shot-marker" data-shot="${esc(b.id)}"><img src="/api/images/${b.image_id}" alt=""><div><b>📷 ${esc(b.caption || "Capture d'écran")}</b><small>${(b.zones || []).length} zone(s) — affichée à droite, suit votre lecture</small></div></div>`;
    case "field": {
      const shot = blocks.find((x) => x.id === b.shot && x.type === "screenshot") || blocks.find((x) => x.type === "screenshot" && (x.zones || []).some((z) => z.id === b.zone));
      const n = b.zone && shot ? zoneNumber(shot, b.zone) : null;
      const fi = fieldInfo(page, b);
      const colRef = fi.col ? refHtml("table", fi.col, fi.col, R) : "";
      return `<div class="field ${n ? "has-zone" : ""}" data-field="${esc(b.id)}" data-shot="${esc(shot?.id || "")}" data-zone="${esc(b.zone || "")}">
        <div class="num">${n ?? "•"}</div>
        <div><div class="fname">${esc(b.name || "(champ sans nom)")}</div>
        <div class="fmeta">${colRef}${fi.type ? `<span class="mono">${esc(fi.type)}</span>` : ""}${b.mandatory ? `<span class="tag req">Obligatoire</span>` : ""}${b.default ? `<span class="tag">Défaut : ${esc(b.default)}</span>` : ""}</div>
        ${b.text ? mdText(b.text, R) : `<span class="empty-hint">${esc(b.hint || "")}</span>`}</div></div>`;
    }
    default: return "";
  }
}

export function pageHtml(page, mode = "screen") {
  const blocks = page.content.blocks || [];
  const kind = page.kind || "libre";
  const who = (by, at, verb) => at ? `${verb} le ${esc(frDate(at))}${by ? ` par <b>${esc(by)}</b>` : ""}` : "";
  const stamp = [who(page.created_by, page.created_at, "Créée"), page.updated_at !== page.created_at ? who(page.updated_by, page.updated_at, "modifiée") : ""].filter(Boolean).join(" · ");
  return `<div class="page-head">
      <div class="meta"><span class="kind k-${esc(kind)}">${esc(KINDS[kind] || kind)}</span>${page.code ? `<span class="code">${esc(page.code)}</span>` : ""}${page.module_effectif && mode !== "print" ? `<span class="module-tag">${esc(page.module_effectif)}</span>` : ""}${mode !== "print" ? `<span class="stamp">${stamp}</span>` : ""}</div>
      <h1>${esc(page.title)}</h1>
      ${page.summary ? `<p class="summary">${inline(page.summary, page.resolved)}</p>` : ""}
    </div>
    ${depsHtml(page)}
    ${blocks.map((b) => `<div class="blk" data-bid="${esc(b.id)}">${blockHtml(page, b, mode)}</div>`).join("")}`;
}

function backlinksHtml(page) {
  if (!page.backlinks?.length) return "";
  return `<div class="backlinks"><h4>Utilisée par / référencée dans</h4><div class="bl">${page.backlinks.map((b) => `<a class="ref r-${esc(b.kind === "libre" ? "page" : b.kind)}" href="#/page/${b.id}"><span class="rk">${esc(SHORT[b.kind] || "")}</span>${esc(b.title)}</a>${b.usage ? `<span class="usage" style="font-size:11px;color:var(--muted)">${esc(b.usage)}</span>` : ""}`).join("")}</div></div>`;
}

// ---------- Tooltip ----------
let tipEl = null;
export function showTip(html, x, y) {
  if (!tipEl) { tipEl = h(`<div id="tooltip"></div>`); document.body.appendChild(tipEl); }
  tipEl.innerHTML = html; tipEl.style.display = "block";
  const r = tipEl.getBoundingClientRect();
  tipEl.style.left = `${Math.min(x + 14, innerWidth - r.width - 10)}px`;
  tipEl.style.top = `${y + 16 + r.height > innerHeight ? y - r.height - 10 : y + 16}px`;
}
export function hideTip() { if (tipEl) tipEl.style.display = "none"; }

function fieldTip(page, b) {
  const fi = fieldInfo(page, b);
  const desc = plain(b.text || fi.colDesc || "");
  return `<b>${esc(b.name || "Champ")}</b>${b.mandatory ? ` <span class="tt-req">obligatoire</span>` : ""}
    ${fi.col ? `<div class="tt-col">${esc(fi.col)}${fi.type ? ` · ${esc(fi.type)}` : ""}</div>` : ""}
    ${b.default ? `<div>Défaut : ${esc(b.default)}</div>` : ""}
    ${desc ? `<div class="tt-desc">${esc(desc.length > 220 ? desc.slice(0, 220) + "…" : desc)}</div>` : ""}`;
}

/** Image + zones positionnées en pourcentage. */
export function stageHtml(shot, fieldsByZone = {}) {
  return `<div class="shot-stage"><img src="/api/images/${shot.image_id}" alt="">${(shot.zones || []).map((z, i) => `<div class="zone" data-zone="${esc(z.id)}" style="left:${z.x * 100}%;top:${z.y * 100}%;width:${z.w * 100}%;height:${z.h * 100}%"><span class="zn">${z.n || i + 1}</span></div>`).join("")}</div>`;
}

/**
 * Affiche une page dans `root`. Si la page contient des captures, un panneau à droite
 * affiche la capture de la section en cours et surligne la zone du champ en cours de lecture.
 */
export function renderPage(root, page, { scroller } = {}) {
  const blocks = page.content.blocks || [];
  const shots = blocks.filter((b) => b.type === "screenshot" && b.image_id);
  root.innerHTML = `<div class="page-wrap ${shots.length ? "with-shot" : ""}"><div class="doc">${pageHtml(page)}${backlinksHtml(page)}</div>${shots.length ? `<aside class="shot-panel"><div class="sp-head"><b></b>
      <select class="input" style="width:auto;padding:2px 6px;font-size:12px" data-mode title="Affichage des zones">
        <option value="all">Toutes les zones</option><option value="dim">Estomper les autres</option><option value="only">Zone active seule</option></select>
      <button class="btn sm ghost" data-zoom title="Agrandir">⤢</button></div><div class="sp-body"></div></aside>` : ""}</div>`;
  if (!shots.length) return () => {};

  const panel = $(".shot-panel", root), body = $(".sp-body", panel), headTitle = $(".sp-head b", panel), modeSel = $("[data-mode]", panel);
  modeSel.value = localStorage.getItem("zoneMode") || "dim";
  const fieldsByZone = {};
  blocks.filter((b) => b.type === "field" && b.zone).forEach((b) => (fieldsByZone[b.zone] = b));
  let currentShot = null, activeZone = null, hoverLock = null;

  const applyMode = () => {
    const st = $(".shot-stage", body);
    if (!st) return;
    st.classList.toggle("dim-others", modeSel.value === "dim" && !!activeZone);
    st.classList.toggle("only-active", modeSel.value === "only" && !!activeZone);
  };
  modeSel.onchange = () => { localStorage.setItem("zoneMode", modeSel.value); applyMode(); };

  const showShot = (shot) => {
    if (currentShot === shot) return;
    currentShot = shot;
    headTitle.textContent = `📷 ${shot.caption || "Capture d'écran"}`;
    body.innerHTML = stageHtml(shot, fieldsByZone);
    $$(".shot-marker", root).forEach((m) => m.classList.toggle("active", m.dataset.shot === shot.id));
    $$(".zone", body).forEach((z) => {
      const f = fieldsByZone[z.dataset.zone];
      z.onmousemove = (e) => showTip(f ? fieldTip(page, f) : `<b>Zone ${esc($(".zn", z).textContent)}</b><div class="tt-desc">Aucun champ lié</div>`, e.clientX, e.clientY);
      z.onmouseenter = () => { if (f) highlightField(f.id, true); };
      z.onmouseleave = () => { hideTip(); if (f) highlightField(f.id, false); };
      z.onclick = () => {
        const el = f && $(`.field[data-field="${CSS.escape(f.id)}"]`, root);
        if (el) { hoverLock = f.zone; setActive(f.zone); el.scrollIntoView({ behavior: "smooth", block: "center" }); setTimeout(() => (hoverLock = null), 900); }
      };
    });
    activeZone = null;
    applyMode();
  };

  const highlightField = (fid, on) => { const el = $(`.field[data-field="${CSS.escape(fid)}"]`, root); el && el.classList.toggle("active", on || el.dataset.zone === activeZone); };

  const setActive = (zoneId) => {
    activeZone = zoneId;
    $$(".zone", body).forEach((z) => z.classList.toggle("active", z.dataset.zone === zoneId));
    $$(".field", root).forEach((f) => f.classList.toggle("active", !!zoneId && f.dataset.zone === zoneId));
    applyMode();
    // Fait défiler le panneau pour garder la zone visible si l'image est haute
    const z = zoneId && $(`.zone[data-zone="${CSS.escape(zoneId)}"]`, body);
    if (z) {
      const zr = z.getBoundingClientRect(), br = body.getBoundingClientRect();
      if (zr.top < br.top + 20 || zr.bottom > br.bottom - 20) body.scrollTop += zr.top - br.top - br.height / 3;
    }
  };

  // Élément de référence : celui qui croise la ligne à 40 % de la hauteur visible
  const sc = scroller || root.closest("#main") || document.scrollingElement;
  const markers = $$(".shot-marker, .field", root);
  const onScroll = () => {
    if (hoverLock) return;
    const line = sc.getBoundingClientRect().top + sc.clientHeight * 0.4;
    let cur = null;
    for (const m of markers) { if (m.getBoundingClientRect().top <= line) cur = m; else break; }
    // Bas de page atteint : le dernier élément devient actif
    if (sc.scrollTop + sc.clientHeight >= sc.scrollHeight - 4) {
      const vis = markers.filter((m) => m.getBoundingClientRect().top < sc.getBoundingClientRect().bottom);
      if (vis.length) cur = vis[vis.length - 1];
    }
    cur = cur || markers[0];
    if (!cur) return;
    const shotId = cur.dataset.shot;
    const shot = shots.find((s) => s.id === shotId) || currentShot || shots[0];
    showShot(shot);
    const zone = cur.classList.contains("field") && cur.dataset.shot === shot.id ? cur.dataset.zone : null;
    if (zone !== activeZone) setActive(zone || null);
  };
  let raf = 0;
  const handler = () => { cancelAnimationFrame(raf); raf = requestAnimationFrame(onScroll); };
  sc.addEventListener("scroll", handler, { passive: true });
  window.addEventListener("resize", handler);

  // Survol d'un champ dans le texte → zone surlignée
  $$(".field", root).forEach((f) => {
    f.addEventListener("mouseenter", () => {
      if (!f.dataset.zone) return;
      const shot = shots.find((s) => s.id === f.dataset.shot);
      if (shot) { showShot(shot); setActive(f.dataset.zone); }
    });
  });
  $$(".shot-marker", root).forEach((m) => (m.onclick = () => { const s = shots.find((x) => x.id === m.dataset.shot); s && showShot(s); }));
  $("[data-zoom]", panel).onclick = () => {
    if (!currentShot) return;
    const m = modal({ title: currentShot.caption || "Capture d'écran", body: stageHtml(currentShot), wide: true });
    $$(".zone", m.el).forEach((z) => {
      const f = fieldsByZone[z.dataset.zone];
      z.onmousemove = (e) => showTip(f ? fieldTip(page, f) : "Aucun champ lié", e.clientX, e.clientY);
      z.onmouseleave = hideTip;
      z.classList.toggle("active", z.dataset.zone === activeZone);
    });
  };
  showShot(shots[0]);
  onScroll();
  return () => { sc.removeEventListener("scroll", handler); window.removeEventListener("resize", handler); hideTip(); };
}
