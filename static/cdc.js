// Template d'export « Cahier des charges » : couverture, en-tête cartouche processus, pied de page,
// historique, sommaire et contenu mis en pages A4. Partagé par l'impression PDF (print.html)
// et par l'éditeur de mise en page (réglages), qui déplace les éléments marqués data-el.
import { esc } from "/util.js";

export const PROCESSUS = [["lancement", "Lancement"], ["suivi", "Suivi"], ["execution", "Exécution"], ["surveillance", "Surveillance"]];
export const CLASS_COLORS = { C1: "#16a34a", C2: "#2563eb", C3: "#ea580c", C4: "#b91c1c" };

/** Couleur mélangée avec du blanc (k = part de blanc). */
export function lighten(hex, k = 0.87) {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex || ""); if (!m) return "#f1f5f9";
  const n = parseInt(m[1], 16), c = [n >> 16, (n >> 8) & 255, n & 255].map((v) => Math.round(v + (255 - v) * k));
  return `#${c.map((v) => v.toString(16).padStart(2, "0")).join("")}`;
}

const mm = (v) => `${+v || 0}mm`;
const pos = (L, k, extra = "") => { const e = L[k] || {}; return `left:${mm(e.x)};top:${mm(e.y)};${e.w ? `width:${mm(e.w)};` : ""}${e.fs ? `font-size:${e.fs}pt;` : ""}${extra}`; };

/** Feuille de style du template, à partir des couleurs et de la mise en page réglées. */
export function cdcCss(t, d = {}) {
  const C = t.colors || {}, L = t.layout || {}, B = L.body || {};
  const actif = C[d.processus] || C.navy || "#1f3a68";
  return `
.cdc { --rouge:${C.rouge}; --navy:${C.navy}; --bleu:${C.bleu}; --gris:#64748b; --ligne:#cbd5e1;
  --lancement:${C.lancement}; --suivi:${C.suivi}; --execution:${C.execution}; --surveillance:${C.surveillance};
  --actif:${actif}; --actif-clair:${lighten(actif)}; font-family: Arial, "Liberation Sans", Helvetica, sans-serif; color:#1e293b; font-size:10.5pt; line-height:normal; }
.cdc * { box-sizing: border-box; }
.cdc .pg { width:210mm; height:297mm; background:#fff; position:relative; overflow:hidden; break-after: page; }
.cdc .pg:last-child { break-after: auto; }
.cdc [data-el] { position:absolute; }
/* Couverture */
.cdc .cov-img { left:0; right:0; top:0; background-size:cover; background-position:center; clip-path: polygon(0 0, 100% 0, 100% 86%, 0 100%); }
.cdc .cov-img::after { content:""; position:absolute; inset:0; background: linear-gradient(180deg, rgba(10,20,60,0) 55%, rgba(10,20,60,.18)); }
.cdc .cov-type { font-weight:700; letter-spacing:.14em; text-transform:uppercase; color:var(--navy); white-space:nowrap; }
.cdc .cov-type::after { content:""; display:block; width:18mm; height:1.2mm; background:var(--navy); margin-top:2.5mm; border-radius:1mm; }
.cdc .cov-title { line-height:1.15; color:var(--rouge); font-weight:400; }
.cdc .cov-info { border-left:.6mm solid var(--navy); padding-left:6mm; color:var(--bleu); }
.cdc .cov-info table { border-collapse:collapse; width:100%; font-size:10pt; }
.cdc .cov-info td { padding:1.6mm 0; border-bottom:.25mm solid var(--ligne); }
.cdc .cov-info td:first-child { width:34mm; color:var(--gris); }
.cdc .cov-info td:last-child { font-style:italic; color:var(--navy); }
.cdc .cov-class { margin-top:5mm; font-size:10pt; color:var(--gris); display:flex; align-items:center; gap:4mm; }
.cdc .pill { display:inline-block; border-radius:10mm; padding:1mm 4mm; font-weight:700; font-size:9pt; color:#fff; }
.cdc .cov-org { font-size:11pt; color:var(--bleu); }
.cdc .cov-org b { color:var(--navy); }
.cdc .cov-prop { margin-top:1.5mm; font-size:8pt; font-style:italic; color:var(--rouge); }
.cdc .cov-logo img { width:100%; display:block; }
/* En-tête */
.cdc .lisere { position:absolute; left:0; top:0; bottom:0; width:4.5mm; background-size:100% 100%; }
.cdc .hdr { display:grid; grid-template-columns:27mm 1fr 62mm; border:.35mm solid #94a3b8; border-radius:2.5mm; overflow:hidden; font-size:8pt; background:#fff; }
.cdc .hdr .l { border-right:.35mm solid #94a3b8; display:flex; flex-direction:column; align-items:center; justify-content:space-between; padding:1.2mm 1mm 1.4mm; min-height:0; }
.cdc .hdr .l img { width:19mm; max-height:72%; object-fit:contain; }
.cdc .hdr .site { font-size:11pt; font-weight:700; color:var(--navy); letter-spacing:.02em; text-align:center; line-height:1.1; }
.cdc .hdr .c { display:flex; flex-direction:column; min-height:0; }
.cdc .hdr .typ { text-align:center; font-size:15pt; font-weight:700; color:var(--navy); padding:.9mm 0 .4mm; border-bottom:.25mm solid var(--ligne); line-height:1.1; }
.cdc .hdr .proc { text-align:center; font-size:9pt; font-weight:700; color:var(--navy); padding:.5mm 0; border-bottom:.25mm solid var(--ligne); }
.cdc .hdr .steps { display:grid; grid-template-columns:repeat(4, 1fr); border-bottom:.25mm solid var(--ligne); }
.cdc .hdr .steps span { text-align:center; padding:.9mm 0; font-weight:700; font-style:italic; font-size:8.5pt; color:var(--navy); border-right:.25mm solid var(--ligne); position:relative; }
.cdc .hdr .steps span:last-child { border-right:0; }
.cdc .hdr .steps span::before { content:""; position:absolute; left:0; right:0; bottom:0; height:.8mm; background:var(--k); opacity:.55; }
.cdc .hdr .steps span.on { background:var(--k); color:#fff; }
.cdc .hdr .steps span.on::before { display:none; }
.cdc .hdr .sub { text-align:center; padding:.7mm 0; font-size:9pt; font-weight:700; color:var(--navy); background:var(--actif-clair); border-bottom:.25mm solid var(--ligne); }
.cdc .hdr .sub i { color:var(--actif); }
.cdc .hdr .ttl { flex:1; display:flex; align-items:center; justify-content:center; text-align:center; font-weight:700; font-size:10.5pt; color:#0f172a; background:linear-gradient(180deg, var(--actif-clair), #fff); padding:.5mm 3mm; line-height:1.15; min-height:0; overflow:hidden; }
.cdc .hdr .r { border-left:.35mm solid #94a3b8; display:grid; grid-template-columns:1fr 1fr; grid-template-rows:repeat(4, 1fr); min-height:0; }
.cdc .hdr .r div { padding:.3mm 2.2mm; overflow:hidden; min-height:0; border-bottom:.25mm solid var(--ligne); line-height:1.1; display:flex; flex-direction:column; justify-content:center; }
.cdc .hdr .r div.w { grid-column:span 2; }
.cdc .hdr .r div:nth-child(odd):not(.w) { border-right:.25mm solid var(--ligne); }
.cdc .hdr .r div.last { border-bottom:0; }
.cdc .hdr .r b { color:var(--gris); font-size:6.3pt; text-transform:uppercase; letter-spacing:.04em; font-weight:700; }
.cdc .hdr .r i { color:var(--navy); font-size:8.3pt; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
.cdc .hdr .r .vers i { font-style:normal; font-weight:700; }
/* Pied de page */
.cdc .f-line { left:${mm((L.f_doc || {}).x ?? 14)}; right:12mm; height:0; border-top:.3mm solid var(--navy); }
.cdc .f-doc { font-size:8pt; color:var(--gris); white-space:nowrap; max-width:130mm; overflow:hidden; text-overflow:ellipsis; }
.cdc .f-doc b { color:var(--rouge); }
.cdc .f-num { font-weight:700; color:var(--navy); font-size:9pt; white-space:nowrap; }
.cdc .f-logo img { width:100%; display:block; }
.cdc .f-prop { text-align:center; font-style:italic; color:var(--rouge); font-size:7pt; }
/* Corps */
.cdc .cbody { position:absolute; contain: layout; top:${mm(B.top)}; bottom:${mm(B.bottom)}; left:${mm(B.left)}; right:${mm(B.right)}; font-size:${B.fs || 10.5}pt; line-height:1.5; overflow:hidden; }
.cdc .cbody > :first-child { margin-top:0 !important; }
.cdc h1.ch { color:var(--rouge); font-weight:400; font-size:18pt; margin:7mm 0 4mm; line-height:1.2; }
.cdc h1.ch .n { font-weight:700; margin-right:3mm; }
.cdc h2.ch { color:var(--rouge); font-weight:400; font-size:13pt; margin:6mm 0 2mm; line-height:1.25; }
.cdc h2.ch .n { font-weight:700; margin-right:2mm; }
.cdc h3.ch { color:var(--navy); font-size:11pt; font-weight:700; margin:4mm 0 1.5mm; }
.cdc .cbody p { margin:0 0 3mm; text-align:justify; }
.cdc .cbody ul, .cdc .cbody ol { margin:0 0 3mm; padding-left:6mm; }
.cdc .cbody .blk h2, .cdc .cbody .blk h3 { color:var(--navy); font-size:11pt; margin:3mm 0 1.5mm; }
.cdc .lead { color:var(--bleu); font-style:italic; }
.cdc .blk { margin:0 0 2mm; }
.cdc .blk table.t { width:100%; border-collapse:collapse !important; border-spacing:0; border-radius:0; border:0; font-size:9.5pt; margin:2mm 0 3mm; background:#fff; }
.cdc .blk table.t th { background:var(--navy) !important; color:#fff; text-align:left; padding:1.6mm 2.5mm; border:0; font-weight:700; }
.cdc .blk table.t td { padding:1.6mm 2.5mm; border:0; border-bottom:.25mm solid var(--ligne) !important; vertical-align:top; }
.cdc .blk table.t td p { margin:0; text-align:left; }
.cdc .blk figure { margin:2mm 0 3mm; text-align:center; }
.cdc .blk figure img { max-width:100%; max-height:150mm; border:.3mm solid var(--ligne); border-radius:2mm; }
.cdc .blk figcaption { font-size:8.5pt; color:var(--gris); font-style:italic; margin-top:1mm; }
.cdc .callout { border-left:1.2mm solid #f59e0b; border-radius:0 2mm 2mm 0; padding:2.5mm 4mm; font-size:9.8pt; margin:2mm 0; box-shadow:none; }
.cdc .callout.info { border-left-color:var(--bleu); background:#eff6ff; }
.cdc .field { border-radius:2mm; padding:2.5mm 3.5mm; background:#fff; margin:0; }
.cdc .field .fname { font-size:10.5pt; }
.cdc pre { font-size:8.5pt; background:#f8fafc; border:.25mm solid var(--ligne); border-radius:1.5mm; padding:2mm 3mm; white-space:pre-wrap; margin:2mm 0; }
/* Historique */
.cdc table.hist { width:100%; border-collapse:collapse; font-size:9.5pt; }
.cdc table.hist th { text-align:left; color:var(--rouge); font-style:italic; font-weight:700; padding:2mm; border-bottom:.5mm solid var(--rouge); }
.cdc table.hist td { padding:2mm; border-bottom:.25mm solid var(--ligne); font-style:italic; vertical-align:top; }
.cdc table.hist tr:nth-child(even) td { background:#f1f5f9; }
.cdc table.hist td:first-child { font-weight:700; white-space:nowrap; }
.cdc .ver { display:inline-block; background:var(--navy); color:#fff; border-radius:1mm; padding:0 1.5mm; font-style:normal; font-weight:700; font-size:8.5pt; }
/* Sommaire */
.cdc .toc-intro { display:flex; gap:6mm; margin:0 0 4mm; color:var(--gris); font-size:9pt; }
.cdc .toc-intro b { color:var(--navy); }
.cdc .toc-li { display:grid; grid-template-columns:13mm 1fr auto; align-items:center; gap:0 4mm; margin-bottom:3mm; padding:2.6mm 4mm 2.6mm 0; border-radius:2.5mm; background:linear-gradient(90deg, #f8fafc, #fff 70%); border:.25mm solid #e2e8f0; position:relative; }
.cdc .toc-li::before { content:""; position:absolute; left:0; top:0; bottom:0; width:1.2mm; background:var(--rouge); border-radius:2.5mm 0 0 2.5mm; }
.cdc .toc-li .b { justify-self:center; font-size:17pt; font-weight:700; color:var(--rouge); line-height:1; }
.cdc .toc-li .t { font-weight:700; color:var(--navy); font-size:11.5pt; }
.cdc .toc-li .pg-n { justify-self:end; min-width:9mm; text-align:center; font-weight:700; color:#fff; background:var(--navy); border-radius:5mm; padding:.6mm 2.5mm; font-size:9pt; }
.cdc .toc-li ul { grid-column:2 / 4; list-style:none; padding:0; margin:2mm 0 0; border-left:.5mm solid ${lighten(C.rouge, 0.75)}; }
.cdc .toc-li ul li { display:flex; align-items:baseline; gap:2.5mm; padding:1mm 0 1mm 4mm; color:#334155; font-size:9.8pt; }
.cdc .toc-li ul .n { color:var(--rouge); font-weight:700; min-width:7mm; }
.cdc .toc-li ul .dots { flex:1; border-bottom:.3mm dotted #cbd5e1; transform:translateY(-1mm); }
.cdc .toc-li ul .p2 { color:var(--navy); font-weight:700; }
.cdc .toc-li a { color:inherit; text-decoration:none; }
.cdc .toc-li ul li > a:not(.p2) { color:#334155; }
.cdc .toc-li .toc-a { position:absolute; left:0; top:0; width:100%; height:9mm; }
@media print { .cdc .pg { margin:0 !important; box-shadow:none !important; } }
`;
}

/** Couverture (sans en-tête). */
export function coverHtml(d, t, urls) {
  const L = t.layout || {}, T = t.texts || {};
  const row = (l, v) => `<tr><td>${esc(l)}</td><td>${esc(v || "—")}</td></tr>`;
  return `<div data-el="cover_img" class="cov-img" style="height:${mm((L.cover_img || {}).h || 152)};background-image:url('${urls.cover}')"></div>
    <div data-el="c_type" class="cov-type" style="${pos(L, "c_type")}">${esc(d.type_doc)}</div>
    <div data-el="c_title" class="cov-title" style="${pos(L, "c_title")}">${esc(d.title)}</div>
    <div data-el="c_info" class="cov-info" style="${pos(L, "c_info")}">
      <table>${row(T.l_author, d.last_author)}${row(T.l_valid, d.valideur)}${row(T.l_created, d.created)}${row(T.l_updated, d.updated)}${row(T.l_version, d.version ? `V${d.version}` : "")}</table>
      <div class="cov-class">${esc(T.l_class)} <span class="pill" style="background:${CLASS_COLORS[d.classification] || "#2563eb"}">${esc(d.classification)}</span> <span>${esc((d.classification_label || "").replace(/^C\d\s*-\s*/, ""))}</span></div>
      <div class="cov-org" style="margin-top:7mm">${esc(T.org1)}${T.org1 && T.org2 ? " – " : ""}<b>${esc(T.org2)}</b></div>
      <div class="cov-prop">${esc(T.property)}</div>
    </div>
    <div data-el="c_logo" class="cov-logo" style="${pos(L, "c_logo")}"><img src="${urls.logo}" alt=""></div>`;
}

/** Cartouche d'en-tête des pages de contenu. */
export function headerHtml(d, t, urls) {
  const L = t.layout || {}, T = t.texts || {}, H = L.header || {};
  const steps = PROCESSUS.map(([k, l]) => `<span class="${d.processus === k ? "on" : ""}" style="--k:var(--${k})">${esc(l)}</span>`).join("");
  const cell = (label, v, cls = "") => `<div class="${cls}"><b>${esc(label)}</b><i>${esc(v || "—")}</i></div>`;
  return `<div class="lisere" style="background-image:url('${urls.lisere}')"></div>
    <div data-el="header" class="hdr" style="left:${mm(H.x)};top:${mm(H.y)};width:${mm(H.w)};height:${mm(H.h)}">
      <div class="l"><img src="${urls.logo_header}" alt=""><div class="site">${esc(d.site || "")}</div></div>
      <div class="c">
        <div class="typ">${esc(d.destination)}</div>
        <div class="proc">${esc(T.processus || "Processus")}</div>
        <div class="steps">${steps}</div>
        ${d.sous_processus ? `<div class="sub">Sous-processus : <i>${esc(d.sous_processus)}</i></div>` : ""}
        <div class="ttl">${esc(d.title)}</div>
      </div>
      <div class="r">${cell("Nature", d.nature)}${cell("Sous-nature", d.sous_nature)}${cell("Type de document", d.type_doc, "w")}${cell("Rédacteur", d.redacteur)}${cell("Version", d.version, "vers")}${cell("Date création", d.created, "last")}${cell("Date modification", d.updated, "last")}</div>
    </div>`;
}

/** Aperçu du cartouche à l'écran, ajusté à la largeur disponible : `x` = { doc, template, urls }. */
export function cartouchePreview(x) {
  const box = document.createElement("div"); box.className = "cart-live cdc";
  const H = { x: 0, y: 0, w: x.template.layout?.header?.w || 188, h: x.template.layout?.header?.h || 33 };
  box.innerHTML = `<style>${cdcCss(x.template, x.doc)}</style>` + headerHtml(x.doc, { ...x.template, layout: { ...x.template.layout, header: H } }, x.urls);
  box.querySelector(".lisere").remove();
  const hdr = box.querySelector(".hdr"), PX = 96 / 25.4;
  new ResizeObserver(() => { const k = Math.min(1, box.clientWidth / (H.w * PX)); hdr.style.transform = `scale(${k})`; box.style.height = `${H.h * PX * k}px`; }).observe(box);
  return box;
}

/** Pied de page ; `n` et `N` : numéro de page et nombre de pages. */
export function footerHtml(d, t, urls, n = "{n}", N = "{N}") {
  const L = t.layout || {}, T = t.texts || {};
  return `<div data-el="f_line" class="f-line" style="top:${mm((L.f_line || {}).y ?? 279)}"></div>
    <div data-el="f_doc" class="f-doc" style="${pos(L, "f_doc")}"><b>${esc(d.title)}</b> · ${esc(d.classification_label || "")}</div>
    <div data-el="f_num" class="f-num" style="${pos(L, "f_num")}">Page <span class="pn">${n}</span> / <span class="pt">${N}</span></div>
    <div data-el="f_logo" class="f-logo" style="${pos(L, "f_logo")}"><img src="${urls.wmip}" alt=""></div>
    <div data-el="f_prop" class="f-prop" style="${pos(L, "f_prop")}">${esc(T.property)}</div>`;
}

/** Tableau de l'historique des modifications. */
export function historyHtml(d) {
  const rows = (d.history || []).map((h) => `<tr><td>${esc(h.date)}</td><td><span class="ver">${esc(h.version)}</span></td><td>${esc(h.auteur || "")}</td><td>${esc(h.description || "")}</td><td>${esc(h.pages || "–")}</td></tr>`).join("");
  return `<table class="hist"><tr><th>Date</th><th>Version</th><th>Auteur</th><th>Description</th><th>Pages modifiées</th></tr>${rows}</table>`;
}

/** Sommaire : `entries` = [{level: 1|2, num, title, id}]. Les numéros de page sont posés après la mise en pages. */
export function tocItems(entries) {
  const out = [];
  let cur = null;
  for (const e of entries) {
    if (e.level === 1) { cur = { e, kids: [] }; out.push(cur); } else if (cur) cur.kids.push(e);
  }
  // Chaque ligne est un lien vers son chapitre (liens internes conservés dans le PDF)
  return out.map(({ e, kids }) => `<div class="toc-li"><a class="toc-a" href="#${e.id}"></a><span class="b">${esc(String(e.num).replace(/\.$/, ""))}</span><a class="t" href="#${e.id}">${esc(e.title)}</a><a class="pg-n" href="#${e.id}" data-pg="${e.id}">0</a>${kids.length ? `<ul>${kids.map((k) => `<li><span class="n">${esc(String(k.num).replace(/\.$/, ""))}</span><a href="#${k.id}">${esc(k.title)}</a><span class="dots"></span><a class="p2" href="#${k.id}" data-pg="${k.id}">0</a></li>`).join("")}</ul>` : ""}</div>`);
}

// ---------- Mise en pages ----------

const overflow = (body) => body.scrollHeight > body.clientHeight + 1;

/** Coupe un élément trop haut pour tenir sur une page : lignes de tableau, éléments de liste ou paragraphes.
 *  L'élément reste dans `body` avec ce qui tient ; renvoie la suite (ou null si rien à couper). */
function splitOverflow(el, body) {
  const table = el.matches("table") ? el : el.querySelector("table");
  if (table && table.rows.length > 2) {
    const head = table.rows[0].querySelector("th") ? table.rows[0] : null;
    const min = head ? 2 : 1, rest = [];
    while (overflow(body) && table.rows.length > min) { const r = table.rows[table.rows.length - 1]; rest.unshift(r); r.remove(); }
    if (!rest.length) return null;
    const next = el.cloneNode(true), t2 = next.matches("table") ? next : next.querySelector("table");
    [...t2.rows].forEach((r) => r.remove());
    const tb = t2.tBodies[0] || t2;
    if (head) tb.appendChild(head.cloneNode(true));
    rest.forEach((r) => tb.appendChild(r));
    return next;
  }
  // Conteneur de plusieurs enfants (paragraphes, liste…) : on garde le début
  let box = el;
  while (box.children.length === 1 && box.firstElementChild.children.length) box = box.firstElementChild;
  if (box.children.length > 1) {
    const kids = [...box.children], moved = [];
    while (overflow(body) && box.children.length > 1) { const k = box.lastElementChild; moved.unshift(k); k.remove(); }
    if (!moved.length) return null;
    // Clone de la structure, vidé, qui reçoit la suite
    const path = []; for (let n = box; n !== el; n = n.parentElement) path.unshift([...n.parentElement.children].indexOf(n));
    const next = el.cloneNode(true);
    let nb = next; for (const i of path) nb = nb.children[i];
    [...nb.children].forEach((k) => k.remove());
    moved.forEach((k) => nb.appendChild(k));
    if (nb.matches("ol")) nb.setAttribute("start", String((+box.getAttribute("start") || 1) + kids.length - moved.length));
    return next;
  }
  return null;
}

/**
 * Met en pages le document dans `root` : couverture, puis `items` (nœuds HTML du corps) répartis
 * sur des pages A4 avec en-tête et pied. Pose ensuite les numéros de page (pied et sommaire).
 */
export function paginate(root, d, t, urls, items) {
  root.innerHTML = "";
  const cover = document.createElement("section");
  cover.className = "pg cover"; cover.innerHTML = coverHtml(d, t, urls);
  root.appendChild(cover);
  const pages = [cover];
  let body;
  const newPage = () => {
    const pg = document.createElement("section");
    pg.className = "pg";
    pg.innerHTML = headerHtml(d, t, urls) + footerHtml(d, t, urls) + `<div class="cbody"></div>`;
    root.appendChild(pg); pages.push(pg);
    body = pg.querySelector(".cbody");
    return body;
  };
  newPage();
  const isHeading = (n) => n && /^H[1-4]$/.test(n.tagName);
  for (let el of items) {
    if (el.dataset?.break === "page" && body.children.length) newPage();
    body.appendChild(el);
    if (overflow(body) && body.children.length > 1) {
      // Gros bloc sécable (long tableau, longue liste) : on remplit d'abord la fin de la page
      let rest = null;
      const room = body.clientHeight - el.offsetTop; // place restante sous les blocs précédents
      if (el.offsetHeight > body.clientHeight * 0.35 && room > body.clientHeight * 0.15) rest = splitOverflow(el, body);
      if (rest) { newPage(); body.appendChild(rest); el = rest; }
      else {
        // Page suivante, avec le titre qui le précède (jamais de titre seul en bas de page)
        body.removeChild(el);
        const carry = [];
        while (isHeading(body.lastElementChild) && body.children.length > 1) { carry.unshift(body.lastElementChild); body.lastElementChild.remove(); }
        newPage();
        carry.forEach((c) => body.appendChild(c));
        body.appendChild(el);
      }
    }
    let guard = 0;
    while (overflow(body) && guard++ < 300) {
      // Trop haut même seul sur sa page : on le coupe (lignes, éléments de liste, paragraphes)
      const rest = splitOverflow(el, body);
      if (!rest) break; // insécable : il dépasse, tant pis
      newPage(); body.appendChild(rest); el = rest;
    }
  }
  // Numéros de page
  const N = pages.length;
  pages.forEach((p, i) => { p.querySelectorAll(".pn").forEach((x) => (x.textContent = i + 1)); p.querySelectorAll(".pt").forEach((x) => (x.textContent = N)); });
  root.querySelectorAll("[data-pg]").forEach((x) => {
    const target = root.querySelector(`[id="${CSS.escape(x.dataset.pg)}"]`);
    const pg = target?.closest(".pg");
    x.textContent = pg ? pages.indexOf(pg) + 1 : "–";
  });
  return N;
}

/** Données d'exemple pour l'aperçu des réglages. */
export function sampleDoc() {
  return {
    title: "Facturation intersociétés – Briare", type_doc: "Cahier des charges", destination: "Gestion de projet", site: "DCI / BRI",
    processus: "execution", sous_processus: "Analyse", nature: "Silver", sous_nature: "Facturation", redacteur: "Nicolas Pauporté",
    last_author: "Nicolas Pauporté", valideur: "Rodolphe Morin", created: "08/03/2026", updated: "16/12/2026", version: "1.2",
    classification: "C2", classification_label: "C2 - Restricted / Restreint",
    history: [{ date: "08/03/2026", version: "1.0", auteur: "N. Pauporté", description: "Création", pages: "" }, { date: "16/12/2026", version: "1.2", auteur: "N. Pauporté", description: "Validation", pages: "4, 5" }],
  };
}
