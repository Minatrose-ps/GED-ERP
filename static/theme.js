// Thème et présentation du menu, propres à chaque poste.
import { $, h } from "./util.js";

// ---------- Thème de l'application (propre à chaque poste) ----------
// « verre » : thème d'origine (barre du haut + arborescence). « doux » : blanc cassé en relief,
// un seul menu latéral (navigation, recherche, espaces, réglages), repliable, avec mode nuit.
const SEARCH_PH = $("#search").placeholder;
export function appTheme() { return localStorage.getItem("theme") === "doux" ? "doux" : "verre"; }
export function isCollapsed() { return document.documentElement.classList.contains("m-col"); }
export function setCollapsed(on) { localStorage.setItem("menuCol", on ? "1" : "0"); applyTheme(); }
export function applyTheme() {
  const doux = appTheme() === "doux", cl = document.documentElement.classList;
  cl.toggle("th-doux", doux);
  cl.toggle("nuit", doux && localStorage.getItem("nuit") === "1");
  cl.toggle("m-col", doux && localStorage.getItem("menuCol") === "1");
  $("#nuit-btn").setAttribute("aria-pressed", String(cl.contains("nuit")));
  if (doux) {
    // Les éléments de la barre du haut rejoignent le menu latéral (mêmes boutons, mêmes actions)
    $("#brand-slot").append($("#brand")); $("#back-slot").append($("#back"));
    $("#search-slot").append($("#search-wrap")); $("#nav-slot").append($("#mainnav"));
    $("#foot-slot").append($("#settings")); $("#user-row").append($("#user-chip"), $("#quit"));
    $("#search").placeholder = "Rechercher…   Ctrl+K";
  } else {
    $("#topbar").append(...["#brand", "#back", "#mainnav", "#search-wrap", "#user-chip", "#settings", "#quit"].map((x) => $(x)));
    $("#search").placeholder = SEARCH_PH;
  }
}
applyTheme();
$("#menu-col").onclick = () => setCollapsed(!isCollapsed());
$("#menu-spaces").onclick = () => { if (isCollapsed()) setCollapsed(false); };
$("#menu-search").onclick = () => { setCollapsed(false); $("#search").focus(); };
$("#nuit-btn").onclick = () => { localStorage.setItem("nuit", localStorage.getItem("nuit") === "1" ? "0" : "1"); applyTheme(); };

// ---------- Personnalisation du menu (propre à chaque poste) ----------
const MENU_DEFAULT = { code: "below", dot: true, wrap: false, size: "normal", add: true };
export function menuPrefs() { return { ...MENU_DEFAULT, ...JSON.parse(localStorage.getItem("menuPrefs") || "{}") }; }
export function resetSideWidth() { localStorage.setItem("sideWidth", "0"); applyMenuPrefs(); }
export function applyMenuPrefs() {
  const m = menuPrefs(), sb = $("#sidebar");
  sb.classList.toggle("m-wrap", !!m.wrap); sb.classList.toggle("m-nodot", !m.dot); sb.classList.toggle("m-noadd", !m.add);
  sb.classList.toggle("m-compact", m.size === "compact"); sb.classList.toggle("m-large", m.size === "large");
  const w = +localStorage.getItem("sideWidth");
  sb.style.width = w ? `${Math.min(700, Math.max(200, w))}px` : "";
}
// Bord du menu : glisser pour l'élargir ou le rétrécir, double-clic pour revenir à la largeur d'origine
(function sideResizer() {
  const sb = $("#sidebar"), gr = h(`<div class="side-resizer" title="Glisser pour élargir ou rétrécir le menu (double-clic : largeur d'origine)"></div>`);
  sb.appendChild(gr);
  gr.addEventListener("mousedown", (e) => {
    e.preventDefault();
    const x0 = e.clientX, w0 = sb.getBoundingClientRect().width;
    document.body.classList.add("resizing");
    const move = (ev) => { const w = Math.min(700, Math.max(200, w0 + ev.clientX - x0)); sb.style.width = w + "px"; localStorage.setItem("sideWidth", Math.round(w)); };
    const up = () => { document.removeEventListener("mousemove", move); document.removeEventListener("mouseup", up); document.body.classList.remove("resizing"); };
    document.addEventListener("mousemove", move); document.addEventListener("mouseup", up);
  });
  gr.ondblclick = resetSideWidth;
})();
applyMenuPrefs();
