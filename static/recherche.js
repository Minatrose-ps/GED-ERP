// Recherche globale et mots encadrés dans la page.
import { $, $$, SHORT, api, esc, h, highlightText } from "./util.js";
import { main, state } from "./etat.js";
import { isCollapsed, setCollapsed } from "./theme.js";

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
export function showSearchHits(id) {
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
