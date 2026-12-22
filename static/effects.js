// Effets visuels du thème « Doux » (sans effet sur le thème d'origine).
// Volontairement légers : uniquement transform / opacity / clip-path, aucune
// boucle d'animation, et rien du tout quand « Réduire les animations » est actif.
const root = document.documentElement;
const reduced = matchMedia("(prefers-reduced-motion: reduce)");
const doux = () => root.classList.contains("th-doux");
const calm = () => !doux() || reduced.matches;

// ---------- Indicateur glissant du menu principal ----------
// Une seule pastille en relief, avec un trait lumineux, qui glisse vers l'onglet actif
// et suit la souris au survol (comme une barre d'onglets « liquid glass »).
const nav = document.getElementById("mainnav");
if (nav) {
  const ind = document.createElement("span");
  ind.id = "nav-ind"; ind.setAttribute("aria-hidden", "true");
  nav.prepend(ind); nav.classList.add("has-ind");
  let raf = 0;
  const place = (a, instant) => {
    if (!a || !doux() || !a.offsetHeight) { ind.style.opacity = "0"; return; }
    if (instant) ind.classList.add("no-anim");
    ind.style.transform = `translateY(${a.offsetTop}px)`;
    ind.style.height = `${a.offsetHeight}px`;
    ind.style.opacity = "1";
    ind.classList.toggle("is-active", a.classList.contains("active"));
    if (instant) requestAnimationFrame(() => ind.classList.remove("no-anim"));
  };
  const active = () => nav.querySelector("a.active");
  const toActive = (instant) => { cancelAnimationFrame(raf); raf = requestAnimationFrame(() => place(active(), instant)); };
  nav.addEventListener("mouseover", (e) => { const a = e.target.closest("a"); if (a && nav.contains(a)) place(a); });
  nav.addEventListener("mouseleave", () => toActive());
  nav.addEventListener("focusin", (e) => { const a = e.target.closest("a"); if (a) place(a); });
  nav.addEventListener("focusout", () => toActive());
  // setNav() change la classe « active » ; applyTheme() déplace le menu ou change le thème
  new MutationObserver((ms) => ms.some((m) => m.target.tagName === "A") && toActive()).observe(nav, { subtree: true, attributes: true, attributeFilter: ["class"] });
  new MutationObserver(() => toActive(true)).observe(root, { attributes: true, attributeFilter: ["class"] });
  addEventListener("resize", () => toActive(true));
  toActive(true);
}

// ---------- Entrée en douceur de chaque écran ----------
const main = document.getElementById("main");
if (main) {
  new MutationObserver((muts) => {
    if (calm()) return;
    for (const m of muts) for (const n of m.addedNodes) {
      if (n.nodeType !== 1 || main.classList.contains("full")) continue;
      n.classList.add("fx-in");
      n.addEventListener("animationend", () => n.classList.remove("fx-in"), { once: true });
    }
  }).observe(main, { childList: true });
}

// ---------- Changement de thème : révélation circulaire depuis le bouton ----------
// Le navigateur fige une image de l'écran et révèle le nouveau rendu en cercle :
// coût négligeable (une seule image animée par la carte graphique).
function reveal(e, change) {
  if (!document.startViewTransition || reduced.matches) return change();
  const r = e.target.getBoundingClientRect();
  const x = r.left + r.width / 2, y = r.top + r.height / 2;
  const end = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
  root.classList.add("fx-vt");
  const t = document.startViewTransition(change);
  t.ready.then(() => root.animate(
    { clipPath: [`circle(0px at ${x}px ${y}px)`, `circle(${end}px at ${x}px ${y}px)`] },
    { duration: 520, easing: "cubic-bezier(.4, 0, .2, 1)", pseudoElement: "::view-transition-new(root)" },
  )).catch(() => {});
  t.finished.finally(() => root.classList.remove("fx-vt"));
}
document.addEventListener("click", (e) => {
  const nuit = e.target.closest("#nuit-btn"), th = e.target.closest("[data-th]");
  const btn = nuit || th;
  if (!btn || btn.dataset.fxPass) return;
  if (th && !doux() && th.dataset.th === "verre") return;
  e.stopPropagation(); e.preventDefault();
  reveal(e, () => { btn.dataset.fxPass = "1"; btn.click(); delete btn.dataset.fxPass; });
}, true);
document.addEventListener("change", (e) => {
  const c = e.target.closest?.("[data-nuit]");
  if (!c || c.dataset.fxPass) return;
  // case « Mode nuit » des Réglages : même révélation, à partir de la case
  e.stopPropagation();
  reveal(e, () => { c.dataset.fxPass = "1"; c.dispatchEvent(new Event("change", { bubbles: true })); delete c.dataset.fxPass; });
}, true);
