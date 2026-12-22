// État partagé de l'interface : espaces, arborescence, écran courant, retour à l'écran précédent.
import { $, $$, esc, toast } from "./util.js";

export const main = $("#main");
export const state = { spaces: [], space: null, tree: [], byId: new Map(), kids: new Map(), pageId: null, routeNo: 0, ready: Promise.resolve(), editor: null, editorHash: "", cleanup: null, collapsed: new Set(JSON.parse(localStorage.getItem("collapsed") || "[]")) };

export const kidsOf = (id) => state.kids.get(id) || [];
export const saveCollapsed = () => localStorage.setItem("collapsed", JSON.stringify([...state.collapsed]));

export const spaceOf = (id = state.space) => state.spaces.find((s) => s.id === id);
export const isProjectOnDisk = (id = state.space) => !!spaceOf(id)?.meta?.root;
export const showDisk = (r) => { if (r && r.disk) toast(r.disk, true); return r; };

// ---------- Vues ----------
export function setNav(name) { $$("#mainnav a").forEach((a) => a.classList.toggle("active", a.dataset.nav === name)); }
/** `canvas` : la vue gère elle-même son défilement (schéma) ; sinon la zone principale défile. */
export function showSidebar(on, canvas = false) { $("#sidebar").classList.toggle("hidden", !on); main.classList.toggle("full", canvas); }

// ---------- Navigation : retour à l'écran précédent, fil d'Ariane ----------
export const nav = { stack: [], going: null, label: "" }; // going : écran quitté par le bouton Retour
/** Nom lisible de l'écran courant, utilisé par le bouton Retour. */
export function setLabel(l) { nav.label = l; const top = nav.stack[nav.stack.length - 1]; if (top) top.label = l; }
export function pushNav() {
  const hash = location.hash || "#/";
  // En sortant de l'édition vers la page, l'écran d'édition ne compte pas comme « précédent »
  const top = nav.stack[nav.stack.length - 1];
  if (top && top.hash.endsWith("/edit") && top.hash.slice(0, -5) === hash) nav.stack.pop();
  if (nav.going) { nav.going = null; } else if (nav.stack[nav.stack.length - 1]?.hash !== hash) { nav.stack.push({ hash, label: "" }); if (nav.stack.length > 50) nav.stack.shift(); }
  docLink();
}
/** « Documentation » ramène à la dernière page de doc vue (jamais un template, jamais une page supprimée). */
export function docLink(hash) {
  if (hash !== undefined) { if (hash) localStorage.setItem("lastDoc", hash); else localStorage.removeItem("lastDoc"); }
  $('#mainnav a[data-nav="doc"]').setAttribute("href", localStorage.getItem("lastDoc") || "#/");
}
export function renderBack() {
  const prev = nav.stack[nav.stack.length - 2];
  const b = $("#back");
  b.classList.toggle("hidden", !prev);
  if (prev) { $("span", b).textContent = prev.label || "Retour"; b.title = `Revenir à : ${prev.label || prev.hash}`; }
}
$("#back").onclick = () => {
  if (nav.stack.length < 2) return;
  nav.going = nav.stack.pop();
  location.hash = nav.stack[nav.stack.length - 1].hash;
};
/** Fil d'Ariane : espace › parents › page courante (tous cliquables sauf le dernier). */
export function crumbsHtml(page) {
  const sp = state.spaces.find((x) => x.id === page.space_id);
  const items = [sp ? `<a href="#/space/${sp.id}">🏠 ${esc(sp.name)}</a>` : `<a href="#/">🏠 Accueil</a>`]
    .concat((page.breadcrumb || []).map((c) => `<a href="#/page/${c.id}">${esc(c.title)}</a>`))
    .concat([`<b>${esc(page.title)}</b>`]);
  return `<nav class="ariane">${items.join('<span class="sep">›</span>')}</nav>`;
}

export const LEFT = Symbol("écran quitté");
/** Attend une réponse pour l'écran en cours ; si l'on a changé d'écran entre-temps, l'affichage s'arrête là. */
export function current(promise) {
  const n = state.routeNo;
  return promise.then((v) => { if (n !== state.routeNo) throw LEFT; return v; }, (e) => { throw n === state.routeNo ? e : LEFT; });
}
