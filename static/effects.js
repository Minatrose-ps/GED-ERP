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
    if (!a || !doux() || !a.offsetWidth) { ind.style.opacity = "0"; return; }
    if (instant) ind.classList.add("no-anim");
    ind.style.transform = `translateX(${a.offsetLeft}px)`;
    ind.style.width = `${a.offsetWidth}px`;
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
  // setNav() change la classe « active » ; applyTheme() change le thème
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

// ---------- Changement de thème : un cercle de couleur part du coin et recouvre l'écran ----------
// Le cercle a la couleur de fond du thème choisi ; une fois l'écran couvert, le thème change
// dessous et le cercle s'efface. « Réduire les animations » : simple fondu, sans mouvement.
let finishNow = null; // changement en cours : terminé d'un coup si on clique de nouveau
function sweep(btn, look, change) {
  finishNow?.();
  const r = btn.getBoundingClientRect(), W = innerWidth, H = innerHeight;
  const x = r.left + r.width / 2 > W / 2 ? W : 0, y = r.top + r.height / 2 > H / 2 ? H : 0;
  const el = document.createElement("div");
  el.className = `fx-cercle ${look}`; el.setAttribute("aria-hidden", "true");
  document.body.append(el);
  const cover = reduced.matches ? { opacity: [0, 1] } : { clipPath: [`circle(0px at ${x}px ${y}px)`, `circle(${Math.hypot(W, H)}px at ${x}px ${y}px)`] };
  const time = reduced.matches ? 140 : 560;
  let done = false;
  const apply = () => {
    if (done) return; done = true; finishNow = null; clearTimeout(late); change();
    const out = el.animate({ opacity: [1, 0] }, { duration: 240, easing: "ease-out", fill: "forwards" });
    out.onfinish = () => el.remove(); setTimeout(() => el.remove(), 600);
  };
  const late = setTimeout(apply, time + 250); // fenêtre masquée : l'animation peut ne jamais finir
  finishNow = () => { apply(); el.remove(); };
  el.animate(cover, { duration: time, easing: "cubic-bezier(.45, 0, .25, 1)", fill: "forwards" }).onfinish = apply;
}
document.addEventListener("click", (e) => {
  const nuit = e.target.closest("#nuit-btn"), th = e.target.closest("[data-th]");
  const btn = nuit || th;
  if (!btn || btn.dataset.fxPass) return;
  if (th && (th.dataset.th === "doux") === doux()) return; // déjà ce thème
  e.stopPropagation(); e.preventDefault();
  finishNow?.();
  const dark = nuit ? !root.classList.contains("nuit") : localStorage.getItem("nuit") === "1";
  sweep(btn, th?.dataset.th === "verre" ? "verre" : dark ? "nuit" : "jour", () => { btn.dataset.fxPass = "1"; btn.click(); delete btn.dataset.fxPass; });
}, true);
document.addEventListener("change", (e) => {
  const c = e.target.closest?.("[data-nuit]");
  if (!c || c.dataset.fxPass) return;
  // case « Mode nuit » des Réglages : même effet
  e.stopPropagation();
  sweep(c, c.checked ? "nuit" : "jour", () => { c.dataset.fxPass = "1"; c.dispatchEvent(new Event("change", { bubbles: true })); delete c.dataset.fxPass; });
}, true);
