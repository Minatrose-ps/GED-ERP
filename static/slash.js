// Menu « / » des zones de texte : lier rapidement une page, un programme, une VE, une table, un schéma BDD, un lien web…
// Taper « / » (ou « [[ ») ouvre le menu à l'endroit du curseur ; la suite du texte filtre ; Entrée insère la référence.
import { esc, h, lookup } from "./util.js";

// [alias tapé après « / », type de référence, libellé, icône, aide]
const TYPES = [
  ["page", "page", "Page", "📄", "une page de la documentation"],
  ["prog", "prog", "Programme", "▶", "par code ou titre"],
  ["menu", "menu", "Menu", "☰", "par code ou titre"],
  ["ecran", "ecran", "Écran", "🖥", "par code ou titre"],
  ["ve", "ve", "Variable d'environnement", "{x}", "VE, par code"],
  ["param", "param", "Table de paramétrage", "⚙", "par code"],
  ["proc", "procedure", "Procédure", "📋", "par code ou titre"],
  ["table", "table", "Table ou champ BDD", "▦", "TABLE ou TABLE.CHAMP"],
  ["bdd", "db", "Schéma BDD", "🗺", "base, domaine ou « mon schéma »"],
  ["web", "web", "Lien web", "🌐", "adresse http(s)"],
  ["zone", "zone", "Zone de la capture", "①", "renvoi numéroté vers une zone de la capture en cours"],
];
const CODE_KINDS = ["prog", "menu", "ecran", "ve", "param", "procedure"];
const norm = (s) => String(s || "").normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();
const RECENT_KEY = "slashRecent";
const recent = () => { try { return JSON.parse(localStorage.getItem(RECENT_KEY) || "[]"); } catch { return []; } };
const remember = (it) => it.kind !== "zone" && localStorage.setItem(RECENT_KEY, JSON.stringify([it, ...recent().filter((x) => x.ref !== it.ref)].slice(0, 6)));

/** Position écran du caractère `pos` d'un textarea (technique du « miroir »). */
function caretXY(t, pos) {
  const cs = getComputedStyle(t), m = document.createElement("div");
  for (const p of ["boxSizing", "width", "fontFamily", "fontSize", "fontWeight", "lineHeight", "letterSpacing", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "borderTopWidth", "borderLeftWidth", "borderRightWidth", "borderBottomWidth", "tabSize", "textTransform"]) m.style[p] = cs[p];
  Object.assign(m.style, { position: "absolute", visibility: "hidden", whiteSpace: "pre-wrap", overflowWrap: "break-word", top: "0", left: "-9999px" });
  m.textContent = t.value.slice(0, pos);
  const sp = document.createElement("span"); sp.textContent = "​"; m.appendChild(sp);
  document.body.appendChild(m);
  const r = t.getBoundingClientRect(), lh = parseFloat(cs.lineHeight) || parseFloat(cs.fontSize) * 1.4;
  const out = { x: r.left + sp.offsetLeft - t.scrollLeft, y: r.top + sp.offsetTop - t.scrollTop, lh };
  m.remove();
  return out;
}

/** Syntaxe insérée pour un résultat de recherche. */
function refOf(it) {
  const k = it.ref_kind;
  if (k === "page") return `[[page:${it.target}|${it.label}]]`;
  if (k === "db") return `[[db:${it.target}|${it.target.replace("/", " › ")}]]`;
  return `[[${k}:${it.target}]]`;
}
const badge = (k, txt) => `<span class="kind k-${esc(k)}">${esc(txt)}</span>`;

/** Branche le menu « / » sur un textarea. */
export function attachSlash(t) {
  let box = null, start = -1, trigLen = 1, items = [], sel = 0, token = 0, timer = null;

  const close = () => { box?.remove(); box = null; start = -1; items = []; };
  const query = () => t.value.slice(start + trigLen, t.selectionStart);
  const parse = () => {
    const q = query();
    const m = /^([a-zé]+)[ :](.*)$/i.exec(q);
    const ty = m && TYPES.find((x) => x[0] === norm(m[1]) || norm(x[2]) === norm(m[1]));
    return ty ? { type: ty, q: m[2].trim() } : { type: null, q: q.trim() };
  };
  const replaceWith = (text, selFrom = null, selTo = null, a = start) => {
    const b = t.selectionStart;
    t.value = t.value.slice(0, a) + text + t.value.slice(b);
    const p = a + text.length;
    t.selectionStart = selFrom != null ? a + selFrom : p; t.selectionEnd = selTo != null ? a + selTo : p;
    t.focus(); t.dispatchEvent(new Event("input", { bubbles: true }));
  };
  const insertRef = (ref, label, kind) => { remember({ ref, label, kind }); const a = start; close(); const after = t.value[t.selectionStart]; replaceWith(ref + (after && /\s/.test(after) ? "" : " "), null, null, a); };

  function draw(title) {
    if (start < 0) return;
    if (!box) { box = h(`<div class="slash-menu"></div>`); document.body.appendChild(box); box.addEventListener("mousedown", (e) => e.preventDefault()); }
    box.innerHTML = `<div class="sl-head">${title}</div>` + (items.length ? items.map((it, i) => `<div class="sl-it ${i === sel ? "sel" : ""} ${it.sep ? "sep" : ""} ${it.ty ? "ty" : ""}" data-i="${i}">${it.html}</div>`).join("") : `<div class="sl-empty">Aucun résultat</div>`) +
      `<div class="sl-foot">↑↓ choisir · Entrée valider · Échap fermer · ex. <b>/ve</b> CODE, <b>/table</b> SDTCLI.CLICOD</div>`;
    box.querySelectorAll(".sl-it").forEach((el) => { el.onclick = () => choose(+el.dataset.i); el.onmousemove = () => { if (sel !== +el.dataset.i) { sel = +el.dataset.i; box.querySelectorAll(".sl-it").forEach((x, j) => x.classList.toggle("sel", j === sel)); } }; });
    const c = caretXY(t, start), bw = 420, bh = box.offsetHeight;
    let x = Math.min(c.x, innerWidth - bw - 12), y = c.y + c.lh + 4;
    if (y + bh > innerHeight - 8 && c.y - bh - 4 > 8) y = c.y - bh - 4;
    Object.assign(box.style, { left: Math.max(8, x) + "px", top: y + "px", width: bw + "px" });
    box.querySelector(".sl-it.sel")?.scrollIntoView({ block: "nearest" });
  }

  const typeItem = (ty) => ({ ty: true, html: `<span class="sl-ic">${esc(ty[3])}</span><span class="sl-l"><b>${esc(ty[2])}</b><small>${esc(ty[4])}</small></span><span class="sl-k">/${esc(ty[0])}</span>`, run: () => { replaceWith((trigLen === 2 ? "[[" : "/") + ty[0] + " "); refresh(); } });
  const resItem = (it) => ({ html: `${badge(it.ref_kind === "page" ? it.kind || "page" : it.ref_kind, it.ref_kind === "db" ? (it.custom ? "Mon schéma" : it.target.includes("/") ? "Domaine" : "Base") : SHORT_OF(it))}<span class="sl-l">${esc(it.label)}${it.code && it.ref_kind === "page" ? "" : it.code && it.label !== it.code ? `<small class="mono">${esc(it.code)}</small>` : ""}</span>`, run: () => insertRef(refOf(it), it.label, it.ref_kind) });

  async function refresh() {
    if (start < 0) return;
    const { type, q } = parse(), my = ++token;
    // Saisie d'une adresse web directe
    if (!type && /^https?:\/\/\S+$/i.test(q)) { items = [{ html: `<span class="sl-ic">🌐</span><span class="sl-l">Lien vers <b>${esc(q)}</b></span>`, run: () => { const a = start; close(); replaceWith(`[${q}](${q}) `, null, null, a); } }]; sel = 0; return draw("Lien web"); }
    if (type && type[1] === "zone") {
      const n = (q.match(/\d+/) || [""])[0];
      items = n ? [{ html: `<span class="zref">${esc(n)}</span><span class="sl-l"><b>Zone ${esc(n)}</b><small>surlignée sur la capture quand on lit ce paragraphe</small></span>`, run: () => insertRef(`[[zone:${n}]]`, "Zone " + n, "zone") }] : [];
      sel = 0; return draw("① Zone de la capture <small>tapez son numéro</small>");
    }
    if (type && type[1] === "web") {
      const url = /^https?:\/\//i.test(q) ? q : "https://";
      items = [{ html: `<span class="sl-ic">🌐</span><span class="sl-l"><b>Insérer un lien web</b><small>${q ? esc(q) : "le texte du lien sera sélectionné pour être remplacé"}</small></span>`, run: () => { const a = start; close(); const txt = "texte du lien"; replaceWith(`[${txt}](${url}) `, 1, 1 + txt.length, a); } }];
      sel = 0; return draw("🌐 Lien web");
    }
    if (!type && !q) {
      const rec = recent().map((r) => ({ html: `${badge(r.kind, r.kind === "db" ? "BDD" : SHORT_OF({ ref_kind: r.kind }))}<span class="sl-l">${esc(r.label)}</span><span class="sl-k">récent</span>`, run: () => insertRef(r.ref, r.label, r.kind) }));
      items = [...rec, ...TYPES.map(typeItem)]; if (rec.length) items[rec.length].sep = true; sel = 0;
      return draw("Lier… <small>tapez un code, un titre ou un type</small>");
    }
    // Types correspondant à la saisie + résultats de recherche
    const types = type ? [] : TYPES.filter((ty) => norm(ty[0]).startsWith(norm(q)) || norm(ty[2]).startsWith(norm(q)));
    items = types.map(typeItem); sel = 0;
    draw(type ? `${esc(type[3])} ${esc(type[2])} <small>${q ? "« " + esc(q) + " »" : esc(type[4])}</small>` : `Recherche « ${esc(q)} »`);
    clearTimeout(timer);
    timer = setTimeout(async () => {
      let res = await lookup(q, type ? type[1] : "").catch(() => []);
      if (my !== token || start < 0) return;
      if (type && type[1] === "page") res = res.filter((r) => r.ref_kind !== "table" && r.ref_kind !== "db");
      if (!type) res = res.filter((r) => !(r.ref_kind === "table" && r.target.includes(".") && !q.includes(".")) || res.length < 6);
      res = res.slice(0, type ? 14 : 10);
      const out = res.map(resItem);
      if (type && q && (CODE_KINDS.includes(type[1]) || type[1] === "table") && !res.some((r) => norm(r.target) === norm(q) || norm(r.code) === norm(q))) {
        const code = type[1] === "table" ? q.toUpperCase() : q;
        out.push({ html: `<span class="sl-ic">＋</span><span class="sl-l">Lier <b class="mono">${esc(code)}</b><small>${type[1] === "table" ? "absente du schéma importé" : "pas encore documenté : la page pourra être créée d'un clic"}</small></span>`, run: () => insertRef(`[[${type[1]}:${code}]]`, code, type[1]) });
      }
      if (types.length && out.length) out[0].sep = true;
      items = [...types.map(typeItem), ...out];
      sel = types.length && out.length && !type ? types.length : 0;
      draw(type ? `${esc(type[3])} ${esc(type[2])} <small>${q ? "« " + esc(q) + " »" : esc(type[4])}</small>` : `Recherche « ${esc(q)} »`);
    }, 120);
  }
  const choose = (i) => items[i]?.run();

  t.addEventListener("input", (e) => {
    const p = t.selectionStart, v = t.value;
    if (start >= 0) {
      if (p <= start || v.slice(start, start + trigLen) !== (trigLen === 2 ? "[[" : "/") || /\n/.test(query()) || query().length > 60) close(); else refresh();
      return;
    }
    if (e.inputType && !e.inputType.startsWith("insert")) return;
    if (v[p - 1] === "/" && (p === 1 || /[\s(]/.test(v[p - 2]))) { start = p - 1; trigLen = 1; sel = 0; refresh(); }
    else if (v.slice(p - 2, p) === "[[" && !v.slice(p).startsWith("]]")) { start = p - 2; trigLen = 2; sel = 0; refresh(); }
  });
  t.addEventListener("keydown", (e) => {
    if (start < 0 || !box) return;
    if (e.key === "ArrowDown") { e.preventDefault(); sel = Math.min(sel + 1, items.length - 1); draw(box.querySelector(".sl-head").innerHTML); }
    else if (e.key === "ArrowUp") { e.preventDefault(); sel = Math.max(sel - 1, 0); draw(box.querySelector(".sl-head").innerHTML); }
    else if ((e.key === "Enter" || e.key === "Tab") && items.length) { e.preventDefault(); e.stopPropagation(); choose(sel); }
    else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(); }
  });
  t.addEventListener("blur", () => setTimeout(() => { if (document.activeElement !== t) close(); }, 150));
  t.addEventListener("click", () => { if (start >= 0 && (t.selectionStart <= start)) close(); });
}

const SHORT_LABELS = { page: "Page", libre: "Page", prog: "Prog.", menu: "Menu", ecran: "Écran", ve: "VE", param: "Param.", procedure: "Proc.", table: "Table", db: "BDD" };
function SHORT_OF(it) {
  if (it.ref_kind === "table") return it.target?.includes(".") ? "Champ" : "Table";
  if (it.ref_kind === "page") return SHORT_LABELS[it.kind] || "Page";
  return SHORT_LABELS[it.ref_kind] || it.ref_kind;
}
