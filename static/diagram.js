// Schémas façon Draw.io : rendu SVG (lecture, impression) et éditeur plein écran.
import { esc, h, $, $$, toast, pickRef, refHtml, uploadImage } from "./util.js";

// ---------- Modèle ----------
export const SHAPES = [
  ["rect", "Rectangle", 140, 60],
  ["round", "Arrondi", 140, 60],
  ["ellipse", "Ellipse", 130, 70],
  ["diamond", "Décision", 130, 90],
  ["cylinder", "Base / table", 110, 80],
  ["document", "Document", 130, 75],
  ["para", "Entrée / sortie", 150, 60],
  ["hexagon", "Préparation", 140, 64],
  ["note", "Note", 140, 80],
  ["actor", "Acteur", 50, 80],
  ["screen", "Écran", 150, 95],
  ["text", "Texte libre", 140, 40],
];
export const COLORS = [
  ["#ffffff", "#334155"], ["#dbeafe", "#2563eb"], ["#dcfce7", "#16a34a"], ["#fef3c7", "#d97706"],
  ["#fee2e2", "#dc2626"], ["#ede9fe", "#7c3aed"], ["#e0f2fe", "#0284c7"], ["#f1f5f9", "#64748b"], ["#1e293b", "#0f172a"],
];
const uid = () => "d" + Math.random().toString(36).slice(2, 9);
export const emptyDiagram = () => ({ nodes: [], edges: [] });

// ---------- Géométrie ----------
const center = (n) => ({ x: n.x + n.w / 2, y: n.y + n.h / 2 });
const port = (n, side) => ({ t: { x: n.x + n.w / 2, y: n.y }, b: { x: n.x + n.w / 2, y: n.y + n.h }, l: { x: n.x, y: n.y + n.h / 2 }, r: { x: n.x + n.w, y: n.y + n.h / 2 } }[side]);
/** Côtés de sortie / d'arrivée les plus naturels entre deux formes. */
function autoSides(a, b) {
  const ca = center(a), cb = center(b), dx = cb.x - ca.x, dy = cb.y - ca.y;
  if (Math.abs(dx) * (a.h + b.h) > Math.abs(dy) * (a.w + b.w)) return dx > 0 ? ["r", "l"] : ["l", "r"];
  return dy > 0 ? ["b", "t"] : ["t", "b"];
}
/** Points du connecteur et point d'étiquette. */
export function edgeGeom(e, nodes) {
  const a = nodes.find((n) => n.id === e.from), b = nodes.find((n) => n.id === e.to);
  if (!a || !b) return null;
  const [sa, sb] = [e.fromSide || autoSides(a, b)[0], e.toSide || autoSides(a, b)[1]];
  const p = port(a, sa), q = port(b, sb);
  let d, mid;
  const style = e.style || "ortho";
  if (style === "straight") { d = `M${p.x},${p.y} L${q.x},${q.y}`; mid = { x: (p.x + q.x) / 2, y: (p.y + q.y) / 2 }; }
  else if (style === "curve") {
    const k = Math.max(40, Math.hypot(q.x - p.x, q.y - p.y) / 3);
    const off = (s) => ({ t: [0, -k], b: [0, k], l: [-k, 0], r: [k, 0] }[s]);
    const [ox, oy] = off(sa), [ix, iy] = off(sb);
    d = `M${p.x},${p.y} C${p.x + ox},${p.y + oy} ${q.x + ix},${q.y + iy} ${q.x},${q.y}`; mid = { x: (p.x + q.x) / 2 + (ox + ix) / 8, y: (p.y + q.y) / 2 + (oy + iy) / 8 };
  } else {
    const hz = (s) => s === "l" || s === "r";
    const pts = [p];
    const g = 18, out = (pt, s) => ({ x: pt.x + (s === "r" ? g : s === "l" ? -g : 0), y: pt.y + (s === "b" ? g : s === "t" ? -g : 0) });
    const p1 = out(p, sa), q1 = out(q, sb);
    pts.push(p1);
    if (hz(sa) && hz(sb)) { const mx = (p1.x + q1.x) / 2; pts.push({ x: mx, y: p1.y }, { x: mx, y: q1.y }); }
    else if (!hz(sa) && !hz(sb)) { const my = (p1.y + q1.y) / 2; pts.push({ x: p1.x, y: my }, { x: q1.x, y: my }); }
    else if (hz(sa)) pts.push({ x: q1.x, y: p1.y });
    else pts.push({ x: p1.x, y: q1.y });
    pts.push(q1, q);
    d = "M" + pts.map((t) => `${Math.round(t.x)},${Math.round(t.y)}`).join(" L");
    const i = Math.floor(pts.length / 2); mid = { x: (pts[i - 1].x + pts[i].x) / 2, y: (pts[i - 1].y + pts[i].y) / 2 };
  }
  return { d, mid, p, q };
}

// ---------- Texte ----------
const measureCtx = document.createElement("canvas").getContext("2d");
const FONT = `-apple-system, "SF Pro Text", "Segoe UI", Inter, Helvetica, Arial, sans-serif`;
function wrap(text, maxW, size, bold) {
  measureCtx.font = `${bold ? "600 " : ""}${size}px ${FONT}`;
  const out = [];
  for (const para of String(text || "").split("\n")) {
    let line = "";
    for (const w of para.split(/\s+/)) {
      const t = line ? line + " " + w : w;
      if (measureCtx.measureText(t).width > maxW && line) { out.push(line); line = w; } else line = t;
    }
    out.push(line);
  }
  return out;
}
function textSvg(n, cx, cy, maxW, color) {
  const size = n.fontSize || 14, lines = wrap(n.text, Math.max(20, maxW), size, n.bold);
  const lh = size * 1.25, y0 = cy - ((lines.length - 1) * lh) / 2;
  return `<text x="${cx}" text-anchor="middle" font-family='${FONT}' font-size="${size}" ${n.bold ? 'font-weight="600"' : ""} fill="${esc(color)}">${lines.map((l, i) => `<tspan x="${cx}" y="${y0 + i * lh}" dy="0.35em">${esc(l)}</tspan>`).join("")}</text>`;
}

// ---------- Rendu d'une forme ----------
function shapeSvg(n) {
  const { x, y, w, h } = n, f = esc(n.fill || "#ffffff"), s = esc(n.stroke || "#334155"), sw = n.strokeWidth || 1.6;
  const st = `fill="${f}" stroke="${s}" stroke-width="${sw}"${n.dashed ? ' stroke-dasharray="6 4"' : ""}`;
  const tc = n.textColor || (n.fill === "#1e293b" ? "#ffffff" : "#0f172a");
  let body = "", tx = x + w / 2, ty = y + h / 2, tw = w - 16;
  switch (n.shape) {
    case "round": body = `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${Math.min(14, h / 3)}" ${st}/>`; break;
    case "ellipse": body = `<ellipse cx="${x + w / 2}" cy="${y + h / 2}" rx="${w / 2}" ry="${h / 2}" ${st}/>`; tw = w * 0.72; break;
    case "diamond": body = `<polygon points="${x + w / 2},${y} ${x + w},${y + h / 2} ${x + w / 2},${y + h} ${x},${y + h / 2}" ${st}/>`; tw = w * 0.6; break;
    case "cylinder": { const r = Math.min(12, h / 5); body = `<path d="M${x},${y + r} A${w / 2},${r} 0 0 1 ${x + w},${y + r} L${x + w},${y + h - r} A${w / 2},${r} 0 0 1 ${x},${y + h - r} Z" ${st}/><path d="M${x},${y + r} A${w / 2},${r} 0 0 0 ${x + w},${y + r}" fill="none" stroke="${s}" stroke-width="${sw}"/>`; ty += r / 2; break; }
    case "document": { const k = h * 0.12; body = `<path d="M${x},${y} H${x + w} V${y + h - k} C${x + w * 0.75},${y + h - 2.6 * k} ${x + w * 0.25},${y + h + 0.6 * k} ${x},${y + h - k} Z" ${st}/>`; ty -= k / 2; break; }
    case "para": { const k = Math.min(22, w / 6); body = `<polygon points="${x + k},${y} ${x + w},${y} ${x + w - k},${y + h} ${x},${y + h}" ${st}/>`; tw = w - 2 * k - 8; break; }
    case "hexagon": { const k = Math.min(20, w / 6); body = `<polygon points="${x + k},${y} ${x + w - k},${y} ${x + w},${y + h / 2} ${x + w - k},${y + h} ${x + k},${y + h} ${x},${y + h / 2}" ${st}/>`; tw = w - 2 * k; break; }
    case "note": { const k = 16; body = `<path d="M${x},${y} H${x + w - k} L${x + w},${y + k} V${y + h} H${x} Z" ${st}/><path d="M${x + w - k},${y} V${y + k} H${x + w}" fill="none" stroke="${s}" stroke-width="${sw}"/>`; break; }
    case "actor": {
      const cx = x + w / 2, r = Math.min(w, h) * 0.16;
      body = `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="transparent" stroke="none"/><circle cx="${cx}" cy="${y + r + 1}" r="${r}" ${st}/><path d="M${cx},${y + 2 * r + 1} V${y + h * 0.62} M${x + w * 0.12},${y + h * 0.38} H${x + w * 0.88} M${cx},${y + h * 0.62} L${x + w * 0.15},${y + h} M${cx},${y + h * 0.62} L${x + w * 0.85},${y + h}" fill="none" stroke="${s}" stroke-width="${sw}"/>`;
      ty = y + h + 14; tw = 160; break;
    }
    case "screen": { const k = 16; body = `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="6" ${st}/><path d="M${x},${y + k} H${x + w}" stroke="${s}" stroke-width="${sw}"/><circle cx="${x + 9}" cy="${y + k / 2}" r="2.6" fill="${s}"/><circle cx="${x + 17}" cy="${y + k / 2}" r="2.6" fill="${s}"/>`; ty += k / 2; break; }
    case "text": body = `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="transparent" stroke="none"/>`; break;
    default: body = `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="2" ${st}/>`;
  }
  const link = n.link ? `<text x="${x + w - 6}" y="${y + 13}" text-anchor="end" font-size="11" fill="${esc(s)}">🔗</text>` : "";
  return body + textSvg(n, tx, ty, tw, tc) + link;
}

/** Cadre englobant de tout le schéma. */
export function bounds(d, pad = 24) {
  if (!d.nodes.length) return { x: 0, y: 0, w: 400, h: 160 };
  let x1 = Infinity, y1 = Infinity, x2 = -Infinity, y2 = -Infinity;
  d.nodes.forEach((n) => { x1 = Math.min(x1, n.x); y1 = Math.min(y1, n.y); x2 = Math.max(x2, n.x + n.w); y2 = Math.max(y2, n.y + n.h + (n.shape === "actor" ? 24 : 0)); });
  d.edges.forEach((e) => { const g = edgeGeom(e, d.nodes); if (g && e.label) { x1 = Math.min(x1, g.mid.x - 60); x2 = Math.max(x2, g.mid.x + 60); } });
  return { x: x1 - pad, y: y1 - pad, w: x2 - x1 + 2 * pad, h: y2 - y1 + 2 * pad };
}

function edgeSvg(e, nodes, selected = false) {
  const g = edgeGeom(e, nodes);
  if (!g) return "";
  const c = esc(e.color || "#475569"), a = e.arrow || "end";
  const marker = (k) => `url(#ar-${(e.color || "#475569").replace("#", "")}-${k})`;
  const label = e.label ? (() => { const lines = wrap(e.label, 140, 12); const wmax = Math.max(...lines.map((l) => { measureCtx.font = `12px ${FONT}`; return measureCtx.measureText(l).width; })) + 10; return `<rect x="${g.mid.x - wmax / 2}" y="${g.mid.y - (lines.length * 15) / 2 - 2}" width="${wmax}" height="${lines.length * 15 + 4}" rx="4" fill="#ffffff" stroke="none"/>${textSvg({ text: e.label, fontSize: 12 }, g.mid.x, g.mid.y, 140, "#334155")}`; })() : "";
  return `<g class="dg-edge" data-e="${esc(e.id)}"><path d="${g.d}" fill="none" stroke="transparent" stroke-width="12"/><path d="${g.d}" fill="none" stroke="${selected ? "#007aff" : c}" stroke-width="${selected ? 2.4 : 1.6}"${e.dashed ? ' stroke-dasharray="6 4"' : ""} ${a === "end" || a === "both" ? `marker-end="${marker("e")}"` : ""} ${a === "both" ? `marker-start="${marker("s")}"` : ""}/>${label}</g>`;
}
function markers(d) {
  const cols = [...new Set(d.edges.map((e) => e.color || "#475569"))];
  return `<defs>${cols.map((c) => { const k = c.replace("#", ""); return `<marker id="ar-${k}-e" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" fill="${esc(c)}"/></marker><marker id="ar-${k}-s" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" fill="${esc(c)}"/></marker>`; }).join("")}</defs>`;
}

/** SVG complet d'un schéma (lecture, impression, aperçu). `resolved` rend les liens cliquables. */
export function diagramSvg(d, { resolved = null, maxWidth = null } = {}) {
  d = d || emptyDiagram();
  const b = bounds(d);
  const nodes = d.nodes.map((n) => {
    const inner = `<g class="dg-node">${shapeSvg(n)}</g>`;
    if (resolved && n.link) {
      const m = /^\[\[(\w+):([^\]|]+)/.exec(n.link);
      if (m) { const a = h(refHtml(m[1], m[2].trim(), m[2].trim(), resolved)); return `<a href="${esc(a.getAttribute("href") || "#")}"><title>${esc(a.getAttribute("title") || m[2])}</title>${inner}</a>`; }
    }
    return inner;
  }).join("");
  return `<svg xmlns="http://www.w3.org/2000/svg" class="dg-svg" viewBox="${b.x} ${b.y} ${b.w} ${b.h}" width="${b.w}" height="${b.h}" style="max-width:${maxWidth ? maxWidth + "px" : "100%"};height:auto">${markers(d)}<rect x="${b.x}" y="${b.y}" width="${b.w}" height="${b.h}" fill="#ffffff"/>${d.edges.map((e) => edgeSvg(e, d.nodes)).join("")}${nodes}</svg>`;
}

/** Image PNG du schéma (pour Word), envoyée au serveur ; renvoie l'id de l'image. */
export async function diagramPng(d) {
  if (!d.nodes.length) return null;
  const svg = diagramSvg(d), b = bounds(d), scale = 2;
  const img = new Image();
  img.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg);
  await img.decode();
  const cv = document.createElement("canvas"); cv.width = Math.ceil(b.w * scale); cv.height = Math.ceil(b.h * scale);
  const ctx = cv.getContext("2d"); ctx.fillStyle = "#fff"; ctx.fillRect(0, 0, cv.width, cv.height); ctx.drawImage(img, 0, 0, cv.width, cv.height);
  const blob = await new Promise((r) => cv.toBlob(r, "image/png"));
  return (await uploadImage(new File([blob], "schema.png", { type: "image/png" }))).id;
}

// ---------- Éditeur ----------
/** Ouvre l'éditeur plein écran. `onDone(data)` reçoit le schéma modifié (ou rien si annulé). */
export function openDiagramEditor(initial, onDone) {
  const d = structuredClone(initial && initial.nodes ? initial : emptyDiagram());
  let sel = new Set(), selEdge = null, view = { x: -40, y: -40, k: 1 }, history = [JSON.stringify(d)], hpos = 0, clip = null, dirty = false;
  const root = h(`<div class="dg-editor">
    <header class="dg-top"><b>✏️ Schéma</b><span class="dg-hint">Glissez une forme · tirez d'un point bleu vers une autre forme pour la relier · double-clic pour écrire · Suppr pour effacer · Ctrl+Z / Ctrl+Y</span><span class="grow"></span>
      <button class="btn sm" data-undo title="Annuler (Ctrl+Z)">↶</button><button class="btn sm" data-redo title="Rétablir (Ctrl+Y)">↷</button>
      <button class="btn sm" data-zo>−</button><span class="dg-zoom" data-zl>100 %</span><button class="btn sm" data-zi>+</button><button class="btn sm" data-fit>Ajuster</button>
      <button class="btn" data-cancel>Annuler</button><button class="btn primary" data-ok>✔ Terminer</button></header>
    <aside class="dg-palette">${SHAPES.map(([k, l, w, hh]) => `<div class="dg-pal" draggable="true" data-shape="${k}" title="${esc(l)}"><svg viewBox="-4 -4 ${w + 8} ${hh + 8 + (k === "actor" ? 0 : 0)}">${shapeSvg({ shape: k, x: 0, y: 0, w, h: hh, text: "", fill: "#ffffff", stroke: "#475569" })}</svg><small>${esc(l)}</small></div>`).join("")}</aside>
    <main class="dg-canvas"><svg class="dg-stage" tabindex="0"><defs><pattern id="dg-grid" width="20" height="20" patternUnits="userSpaceOnUse"><circle cx="1" cy="1" r="1" fill="#cbd5e1"/></pattern></defs><g class="dg-world"></g></svg></main>
    <aside class="dg-props"></aside></div>`);
  document.body.appendChild(root);
  const stage = $(".dg-stage", root), world = $(".dg-world", root), props = $(".dg-props", root);
  const snap = (v) => Math.round(v / 10) * 10;
  const toWorld = (e) => { const r = stage.getBoundingClientRect(); return { x: (e.clientX - r.left) / view.k + view.x, y: (e.clientY - r.top) / view.k + view.y }; };
  const commit = () => { dirty = true; history = history.slice(0, hpos + 1); history.push(JSON.stringify(d)); hpos = history.length - 1; if (history.length > 100) { history.shift(); hpos--; } };
  const restore = (s) => { const x = JSON.parse(s); d.nodes = x.nodes; d.edges = x.edges; sel.clear(); selEdge = null; render(); };
  const node = (id) => d.nodes.find((n) => n.id === id);

  function render() {
    const r = stage.getBoundingClientRect();
    stage.setAttribute("viewBox", `${view.x} ${view.y} ${r.width / view.k} ${r.height / view.k}`);
    $("[data-zl]", root).textContent = Math.round(view.k * 100) + " %";
    const handles = (n) => sel.has(n.id) ? `<rect x="${n.x - 3}" y="${n.y - 3}" width="${n.w + 6}" height="${n.h + 6}" fill="none" stroke="#007aff" stroke-width="${1.2 / view.k}" stroke-dasharray="4 3"/>` + (sel.size === 1 ? [["nw", n.x, n.y], ["ne", n.x + n.w, n.y], ["sw", n.x, n.y + n.h], ["se", n.x + n.w, n.y + n.h]].map(([k, x, y]) => `<rect class="dg-h" data-h="${k}" data-n="${n.id}" x="${x - 5 / view.k}" y="${y - 5 / view.k}" width="${10 / view.k}" height="${10 / view.k}" fill="#fff" stroke="#007aff" stroke-width="${1.4 / view.k}"/>`).join("") : "") : "";
    const ports = (n) => ["t", "r", "b", "l"].map((s) => { const p = port(n, s); return `<circle class="dg-port" data-port="${s}" data-n="${n.id}" cx="${p.x}" cy="${p.y}" r="${5.5 / view.k}"/>`; }).join("");
    world.innerHTML = `<rect x="${view.x - 5000}" y="${view.y - 5000}" width="20000" height="20000" fill="url(#dg-grid)" class="dg-bg"/>${markers({ edges: [...d.edges, { color: "#007aff" }] })}
      ${d.edges.map((e) => edgeSvg(e, d.nodes, selEdge === e.id)).join("")}
      ${d.nodes.map((n) => `<g class="dg-n ${sel.has(n.id) ? "sel" : ""}" data-n="${n.id}">${shapeSvg(n)}${ports(n)}${handles(n)}</g>`).join("")}`;
    renderProps();
  }

  // ---------- Panneau de propriétés ----------
  function renderProps() {
    const ns = [...sel].map(node).filter(Boolean), e = d.edges.find((x) => x.id === selEdge);
    if (!ns.length && !e) {
      props.innerHTML = `<h4>Schéma</h4><p class="empty-hint">Sélectionnez une forme ou un lien pour modifier son texte, ses couleurs ou son style.</p><p class="empty-hint">Astuce : Maj+clic pour sélectionner plusieurs formes, ou encadrez-les avec la souris.</p>`;
      return;
    }
    if (e) {
      props.innerHTML = `<h4>Lien</h4><label class="lbl">Texte</label><input class="input" data-el value="${esc(e.label || "")}" placeholder="ex. valide, oui, non…">
        <label class="lbl">Tracé</label><div class="seg" data-es>${[["ortho", "Coudé"], ["straight", "Droit"], ["curve", "Courbe"]].map(([k, l]) => `<button class="${(e.style || "ortho") === k ? "on" : ""}" data-v="${k}">${l}</button>`).join("")}</div>
        <label class="lbl">Flèches</label><div class="seg" data-ea>${[["end", "→"], ["both", "↔"], ["none", "—"]].map(([k, l]) => `<button class="${(e.arrow || "end") === k ? "on" : ""}" data-v="${k}">${l}</button>`).join("")}</div>
        <label class="lbl"><input type="checkbox" data-ed ${e.dashed ? "checked" : ""}> Pointillés</label>
        <label class="lbl">Couleur</label><div class="dg-cols">${COLORS.map(([, s]) => `<button style="background:${s}" data-ec="${s}"></button>`).join("")}</div>
        <button class="btn sm" data-erev style="margin-top:10px">⇄ Inverser le sens</button><button class="btn sm ghost danger" data-edel style="margin-top:10px">🗑 Supprimer le lien</button>`;
      $("[data-el]", props).oninput = (ev) => { e.label = ev.target.value; render(); $("[data-el]", props).focus(); };
      $("[data-el]", props).onchange = commit;
      $$("[data-es] button", props).forEach((b) => (b.onclick = () => { e.style = b.dataset.v; commit(); render(); }));
      $$("[data-ea] button", props).forEach((b) => (b.onclick = () => { e.arrow = b.dataset.v; commit(); render(); }));
      $("[data-ed]", props).onchange = (ev) => { e.dashed = ev.target.checked; commit(); render(); };
      $$("[data-ec]", props).forEach((b) => (b.onclick = () => { e.color = b.dataset.ec; commit(); render(); }));
      $("[data-erev]", props).onclick = () => { [e.from, e.to] = [e.to, e.from]; [e.fromSide, e.toSide] = [e.toSide, e.fromSide]; commit(); render(); };
      $("[data-edel]", props).onclick = () => { d.edges = d.edges.filter((x) => x !== e); selEdge = null; commit(); render(); };
      return;
    }
    const n = ns[0];
    props.innerHTML = `<h4>${ns.length > 1 ? ns.length + " formes" : "Forme"}</h4>
      ${ns.length === 1 ? `<label class="lbl">Texte</label><textarea class="input" rows="3" data-nt>${esc(n.text || "")}</textarea>` : ""}
      <label class="lbl">Couleur</label><div class="dg-cols">${COLORS.map(([f, s]) => `<button style="background:${f};border-color:${s}" data-nc="${f}|${s}"></button>`).join("")}</div>
      <label class="lbl">Texte</label><div class="row"><select class="input" data-nfs style="width:90px">${[11, 12, 14, 16, 18, 22, 28].map((s) => `<option ${(n.fontSize || 14) === s ? "selected" : ""}>${s}</option>`).join("")}</select>
        <label style="font-size:13px"><input type="checkbox" data-nb ${n.bold ? "checked" : ""}> Gras</label><label style="font-size:13px"><input type="checkbox" data-nd ${n.dashed ? "checked" : ""}> Pointillés</label></div>
      <label class="lbl">Forme</label><select class="input" data-ns>${SHAPES.map(([k, l]) => `<option value="${k}" ${n.shape === k ? "selected" : ""}>${esc(l)}</option>`).join("")}</select>
      ${ns.length === 1 ? `<label class="lbl">Lien vers une page ou une table</label><div class="row"><input class="input mono" data-nl value="${esc(n.link || "")}" placeholder="[[prog:VTEP010]]"><button class="btn sm" data-npick title="Choisir">🔗</button></div>` : ""}
      ${ns.length > 1 ? `<label class="lbl">Aligner</label><div class="seg" data-al><button data-v="l">⫷ Gauche</button><button data-v="c">Centre</button><button data-v="t">⫠ Haut</button><button data-v="m">Milieu</button></div>` : ""}
      <div class="row" style="margin-top:12px"><button class="btn sm" data-ndup>⧉ Dupliquer</button><button class="btn sm" data-nfront>Devant</button><button class="btn sm" data-nback>Derrière</button></div>
      <button class="btn sm ghost danger" data-ndel style="margin-top:8px">🗑 Supprimer</button>`;
    const each = (fn) => { ns.forEach(fn); commit(); render(); };
    const nt = $("[data-nt]", props);
    if (nt) { nt.oninput = () => { n.text = nt.value; render(); const t = $("[data-nt]", props); t.focus(); t.selectionStart = t.selectionEnd = t.value.length; }; nt.onchange = commit; }
    $$("[data-nc]", props).forEach((b) => (b.onclick = () => { const [f, s] = b.dataset.nc.split("|"); each((x) => { x.fill = f; x.stroke = s; x.textColor = f === "#1e293b" ? "#ffffff" : null; }); }));
    $("[data-nfs]", props).onchange = (ev) => each((x) => (x.fontSize = +ev.target.value));
    $("[data-nb]", props).onchange = (ev) => each((x) => (x.bold = ev.target.checked));
    $("[data-nd]", props).onchange = (ev) => each((x) => (x.dashed = ev.target.checked));
    $("[data-ns]", props).onchange = (ev) => each((x) => (x.shape = ev.target.value));
    const nl = $("[data-nl]", props);
    if (nl) {
      nl.onchange = () => { n.link = nl.value.trim(); commit(); render(); };
      $("[data-npick]", props).onclick = async () => { const r = await pickRef(); if (r) { n.link = r.replace(/\|.*\]\]$/, "]]"); if (!n.text) n.text = (/:([^\]|]+)/.exec(r) || [])[1] || ""; commit(); render(); } };
    }
    $$("[data-al] button", props).forEach((b) => (b.onclick = () => {
      const k = b.dataset.v, ref = ns[0];
      each((x) => { if (k === "l") x.x = ref.x; if (k === "c") x.x = ref.x + ref.w / 2 - x.w / 2; if (k === "t") x.y = ref.y; if (k === "m") x.y = ref.y + ref.h / 2 - x.h / 2; });
    }));
    $("[data-ndup]", props).onclick = duplicate;
    $("[data-nfront]", props).onclick = () => { d.nodes = [...d.nodes.filter((x) => !sel.has(x.id)), ...ns]; commit(); render(); };
    $("[data-nback]", props).onclick = () => { d.nodes = [...ns, ...d.nodes.filter((x) => !sel.has(x.id))]; commit(); render(); };
    $("[data-ndel]", props).onclick = removeSel;
  }

  function addNode(shape, x, y) {
    const [, , w, hh] = SHAPES.find((s) => s[0] === shape) || SHAPES[0];
    const n = { id: uid(), shape, x: snap(x - w / 2), y: snap(y - hh / 2), w, h: hh, text: shape === "text" ? "Texte" : "", fill: shape === "text" ? "transparent" : "#ffffff", stroke: "#334155" };
    if (shape === "note") { n.fill = "#fef3c7"; n.stroke = "#d97706"; }
    d.nodes.push(n); sel = new Set([n.id]); selEdge = null; commit(); render();
    setTimeout(() => editText(n), 30);
  }
  function removeSel() {
    if (selEdge) { d.edges = d.edges.filter((e) => e.id !== selEdge); selEdge = null; }
    if (sel.size) { d.nodes = d.nodes.filter((n) => !sel.has(n.id)); d.edges = d.edges.filter((e) => !sel.has(e.from) && !sel.has(e.to)); sel.clear(); }
    commit(); render();
  }
  function duplicate(src) {
    const list = Array.isArray(src) ? src : [...sel].map(node).filter(Boolean);
    const map = {}; const copies = list.map((n) => { const c = { ...structuredClone(n), id: uid(), x: n.x + 30, y: n.y + 30 }; map[n.id] = c.id; return c; });
    const edges = d.edges.filter((e) => map[e.from] && map[e.to]).map((e) => ({ ...e, id: uid(), from: map[e.from], to: map[e.to] }));
    d.nodes.push(...copies); d.edges.push(...edges); sel = new Set(copies.map((c) => c.id)); commit(); render();
  }
  // Saisie du texte directement sur la forme
  function editText(n) {
    const r = stage.getBoundingClientRect();
    const ta = h(`<textarea class="dg-inline"></textarea>`);
    ta.value = n.text || "";
    Object.assign(ta.style, { left: r.left + (n.x - view.x) * view.k + "px", top: r.top + (n.y - view.y) * view.k + "px", width: n.w * view.k + "px", height: Math.max(n.h, 40) * view.k + "px", fontSize: (n.fontSize || 14) * view.k + "px" });
    document.body.appendChild(ta); ta.focus(); ta.select();
    let finished = false;
    const done = () => { if (finished) return; finished = true; ta.onblur = null; n.text = ta.value; ta.remove(); commit(); render(); stage.focus(); };
    ta.onblur = done;
    ta.onkeydown = (e) => { e.stopPropagation(); if (e.key === "Escape" || (e.key === "Enter" && (e.ctrlKey || e.metaKey))) done(); };
  }

  // ---------- Souris ----------
  let drag = null;
  stage.addEventListener("mousedown", (e) => {
    if (e.button !== 0 && e.button !== 1) return;
    stage.focus();
    const p = toWorld(e), t = e.target;
    const portEl = t.closest(".dg-port"), hEl = t.closest(".dg-h"), nEl = t.closest(".dg-n"), eEl = t.closest(".dg-edge");
    if (e.button === 1 || (t.classList.contains("dg-bg") && (e.altKey || e.metaKey || spaceDown))) { drag = { kind: "pan", sx: e.clientX, sy: e.clientY, v: { ...view } }; e.preventDefault(); return; }
    if (portEl) { drag = { kind: "link", from: portEl.dataset.n, side: portEl.dataset.port, p }; e.preventDefault(); return; }
    if (hEl) { const n = node(hEl.dataset.n); drag = { kind: "resize", n, hk: hEl.dataset.h, o: { ...n }, p }; e.preventDefault(); return; }
    if (nEl) {
      const id = nEl.dataset.n;
      if (e.shiftKey) { sel.has(id) ? sel.delete(id) : sel.add(id); } else if (!sel.has(id)) sel = new Set([id]);
      selEdge = null;
      drag = { kind: "move", p, o: [...sel].map((i) => ({ n: node(i), x: node(i).x, y: node(i).y })), moved: false };
      render(); e.preventDefault(); return;
    }
    if (eEl) { selEdge = eEl.dataset.e; sel.clear(); render(); return; }
    sel.clear(); selEdge = null;
    drag = { kind: "box", p, q: p }; render();
  });
  let spaceDown = false;
  const onMove = (e) => {
    if (!drag) return;
    const q = toWorld(e);
    if (drag.kind === "pan") { view.x = drag.v.x - (e.clientX - drag.sx) / view.k; view.y = drag.v.y - (e.clientY - drag.sy) / view.k; render(); return; }
    if (drag.kind === "move") { drag.moved = true; drag.o.forEach((o) => { o.n.x = snap(o.x + q.x - drag.p.x); o.n.y = snap(o.y + q.y - drag.p.y); }); render(); return; }
    if (drag.kind === "resize") {
      const { n, o, hk } = drag, dx = q.x - drag.p.x, dy = q.y - drag.p.y;
      if (hk.includes("e")) n.w = Math.max(30, snap(o.w + dx)); if (hk.includes("s")) n.h = Math.max(20, snap(o.h + dy));
      if (hk.includes("w")) { n.w = Math.max(30, snap(o.w - dx)); n.x = o.x + o.w - n.w; } if (hk.includes("n")) { n.h = Math.max(20, snap(o.h - dy)); n.y = o.y + o.h - n.h; }
      render(); return;
    }
    if (drag.kind === "link") {
      render();
      const p0 = port(node(drag.from), drag.side);
      world.insertAdjacentHTML("beforeend", `<path d="M${p0.x},${p0.y} L${q.x},${q.y}" stroke="#007aff" stroke-width="2" stroke-dasharray="5 4" fill="none" pointer-events="none"/>`);
      const over = d.nodes.find((n) => n.id !== drag.from && q.x >= n.x - 8 && q.x <= n.x + n.w + 8 && q.y >= n.y - 8 && q.y <= n.y + n.h + 8);
      if (over) world.insertAdjacentHTML("beforeend", `<rect x="${over.x - 4}" y="${over.y - 4}" width="${over.w + 8}" height="${over.h + 8}" fill="none" stroke="#007aff" stroke-width="2" rx="6" pointer-events="none"/>`);
      return;
    }
    if (drag.kind === "box") {
      drag.q = q; render();
      const x = Math.min(drag.p.x, q.x), y = Math.min(drag.p.y, q.y);
      world.insertAdjacentHTML("beforeend", `<rect x="${x}" y="${y}" width="${Math.abs(q.x - drag.p.x)}" height="${Math.abs(q.y - drag.p.y)}" fill="rgba(0,122,255,.08)" stroke="#007aff" stroke-dasharray="4 3" pointer-events="none"/>`);
    }
  };
  const onUp = (e) => {
    if (!drag) return;
    const q = toWorld(e), k = drag.kind;
    if (k === "move" && drag.moved) commit();
    if (k === "resize") commit();
    if (k === "link") {
      const over = d.nodes.find((n) => n.id !== drag.from && q.x >= n.x - 8 && q.x <= n.x + n.w + 8 && q.y >= n.y - 8 && q.y <= n.y + n.h + 8);
      if (over) { const ed = { id: uid(), from: drag.from, to: over.id, fromSide: drag.side, style: "ortho", arrow: "end" }; d.edges.push(ed); selEdge = ed.id; sel.clear(); commit(); }
      else if (Math.hypot(q.x - drag.p.x, q.y - drag.p.y) > 40) {
        // Lâché dans le vide : crée une forme reliée, comme Draw.io
        const src = node(drag.from), n = { ...structuredClone(src), id: uid(), text: "", x: snap(q.x - src.w / 2), y: snap(q.y - src.h / 2) };
        delete n.link; d.nodes.push(n); d.edges.push({ id: uid(), from: src.id, to: n.id, fromSide: drag.side, style: "ortho", arrow: "end" });
        sel = new Set([n.id]); commit(); drag = null; render(); setTimeout(() => editText(n), 30); return;
      }
    }
    if (k === "box") {
      const x1 = Math.min(drag.p.x, q.x), x2 = Math.max(drag.p.x, q.x), y1 = Math.min(drag.p.y, q.y), y2 = Math.max(drag.p.y, q.y);
      if (x2 - x1 > 4) sel = new Set(d.nodes.filter((n) => n.x >= x1 && n.x + n.w <= x2 && n.y >= y1 && n.y + n.h <= y2).map((n) => n.id));
    }
    drag = null; render();
  };
  window.addEventListener("mousemove", onMove);
  window.addEventListener("mouseup", onUp);
  stage.addEventListener("dblclick", (e) => {
    const nEl = e.target.closest(".dg-n"), eEl = e.target.closest(".dg-edge");
    if (nEl) return editText(node(nEl.dataset.n));
    if (eEl) { selEdge = eEl.dataset.e; render(); const i = $("[data-el]", props); i && i.focus(); return; }
    const p = toWorld(e); addNode("round", p.x, p.y);
  });
  stage.addEventListener("wheel", (e) => {
    e.preventDefault();
    if (e.ctrlKey || e.metaKey) { const p = toWorld(e), k = Math.min(3, Math.max(0.25, view.k * (e.deltaY < 0 ? 1.1 : 1 / 1.1))); const r = stage.getBoundingClientRect(); view = { k, x: p.x - (e.clientX - r.left) / k, y: p.y - (e.clientY - r.top) / k }; }
    else { view.x += e.deltaX / view.k; view.y += e.deltaY / view.k; }
    render();
  }, { passive: false });
  // Palette : glisser ou cliquer
  $$(".dg-pal", root).forEach((p) => {
    p.ondragstart = (e) => e.dataTransfer.setData("text/shape", p.dataset.shape);
    p.onclick = () => { const r = stage.getBoundingClientRect(); addNode(p.dataset.shape, view.x + r.width / 2 / view.k, view.y + r.height / 2 / view.k); };
  });
  stage.addEventListener("dragover", (e) => e.preventDefault());
  stage.addEventListener("drop", (e) => { e.preventDefault(); const s = e.dataTransfer.getData("text/shape"); if (s) { const p = toWorld(e); addNode(s, p.x, p.y); } });

  // ---------- Clavier ----------
  const onKey = (e) => {
    if (e.target.matches("input, textarea, select")) return;
    const mod = e.ctrlKey || e.metaKey;
    if (e.key === " ") spaceDown = e.type === "keydown";
    if (e.type !== "keydown") return;
    if (e.key === "Delete" || e.key === "Backspace") { e.preventDefault(); removeSel(); }
    else if (mod && e.key.toLowerCase() === "z" && !e.shiftKey) { e.preventDefault(); if (hpos > 0) restore(history[--hpos]); }
    else if (mod && (e.key.toLowerCase() === "y" || (e.key.toLowerCase() === "z" && e.shiftKey))) { e.preventDefault(); if (hpos < history.length - 1) restore(history[++hpos]); }
    else if (mod && e.key.toLowerCase() === "a") { e.preventDefault(); sel = new Set(d.nodes.map((n) => n.id)); render(); }
    else if (mod && e.key.toLowerCase() === "c") { clip = [...sel].map(node).filter(Boolean).map((n) => structuredClone(n)); }
    else if (mod && e.key.toLowerCase() === "v" && clip?.length) { e.preventDefault(); duplicate(clip); }
    else if (mod && e.key.toLowerCase() === "d") { e.preventDefault(); duplicate(); }
    else if (e.key.startsWith("Arrow") && sel.size) { e.preventDefault(); const s = e.shiftKey ? 1 : 10; [...sel].map(node).forEach((n) => { n.x += e.key === "ArrowLeft" ? -s : e.key === "ArrowRight" ? s : 0; n.y += e.key === "ArrowUp" ? -s : e.key === "ArrowDown" ? s : 0; }); commit(); render(); }
    else if (e.key === "Enter" && sel.size === 1) { e.preventDefault(); editText(node([...sel][0])); }
    else if (e.key === "Escape") { sel.clear(); selEdge = null; render(); }
  };
  document.addEventListener("keydown", onKey, true);
  document.addEventListener("keyup", onKey, true);

  const fit = () => {
    const r = stage.getBoundingClientRect(), b = bounds(d, 40);
    const k = Math.min(1.5, Math.max(0.25, Math.min(r.width / b.w, r.height / b.h)));
    view = { k, x: b.x - (r.width / k - b.w) / 2, y: b.y - (r.height / k - b.h) / 2 }; render();
  };
  const zoom = (f) => { const r = stage.getBoundingClientRect(), cx = view.x + r.width / 2 / view.k, cy = view.y + r.height / 2 / view.k; view.k = Math.min(3, Math.max(0.25, view.k * f)); view.x = cx - r.width / 2 / view.k; view.y = cy - r.height / 2 / view.k; render(); };
  $("[data-zi]", root).onclick = () => zoom(1.2);
  $("[data-zo]", root).onclick = () => zoom(1 / 1.2);
  $("[data-fit]", root).onclick = fit;
  $("[data-undo]", root).onclick = () => { if (hpos > 0) restore(history[--hpos]); };
  $("[data-redo]", root).onclick = () => { if (hpos < history.length - 1) restore(history[++hpos]); };
  const close = (result) => {
    window.removeEventListener("mousemove", onMove); window.removeEventListener("mouseup", onUp);
    document.removeEventListener("keydown", onKey, true); document.removeEventListener("keyup", onKey, true);
    root.remove(); onDone(result);
  };
  $("[data-ok]", root).onclick = () => close(d);
  $("[data-cancel]", root).onclick = () => { if (dirty && !confirm("Abandonner les modifications du schéma ?")) return; close(null); };
  requestAnimationFrame(() => { d.nodes.length ? fit() : render(); stage.focus(); });
  void toast;
}
