// Éditeur du template d'export : aperçu A4 en direct (couverture + page de contenu),
// éléments déplaçables à la souris, couleurs, images, textes et marges.
import { api, esc, h, $, $$, toast, confirmBox, uploadImage } from "/util.js";
import { cdcCss, coverHtml, headerHtml, footerHtml, sampleDoc } from "/cdc.js";

const PX_MM = 96 / 25.4;
const LABELS = {
  cover_img: "Image de couverture", c_type: "Type de document", c_title: "Titre", c_info: "Bloc d'informations", c_logo: "Logo de couverture",
  header: "Cartouche d'en-tête", f_line: "Filet du pied de page", f_doc: "Nom du document (pied)", f_num: "Numéro de page", f_logo: "Logo du pied de page", f_prop: "Mention de propriété (pied)",
};
const IMAGES = [["cover", "Image de couverture"], ["logo", "Logo de couverture"], ["logo_header", "Logo du cartouche (IT PSS)"], ["wmip", "Logo du pied (We make it possible)"], ["lisere", "Liseré de gauche"]];
const COLORS = [["rouge", "Titres (rouge)"], ["navy", "Texte foncé (bleu marine)"], ["bleu", "Texte bleu"], ["lancement", "Lancement"], ["suivi", "Suivi"], ["execution", "Exécution"], ["surveillance", "Surveillance"]];
const TEXTS = [["org1", "Société (couverture)"], ["org2", "Service (couverture, en gras)"], ["property", "Mention de propriété"], ["processus", "Libellé « Processus »"], ["historique", "Titre du chapitre 1"], ["sommaire", "Titre du chapitre 2"],
  ["l_author", "Couverture : dernier auteur"], ["l_valid", "Couverture : validé par"], ["l_created", "Couverture : date de création"], ["l_updated", "Couverture : date de mise à jour"], ["l_version", "Couverture : version"], ["l_class", "Couverture : classification"]];

export async function renderTemplateEditor(main, current = (p) => p) {
  let { template: t, urls, default: def } = await current(api("/api/settings/template"));
  t = structuredClone(t);
  let dirty = false, sel = "c_title";
  const d = sampleDoc();
  main.innerHTML = `<div class="te">
    <div class="te-stage"><div class="te-bar"><b>Template</b><input class="input te-name" data-name value="${esc(t.name || "")}" title="Nom du template (cliquez pour renommer)"><span class="te-hint">Cliquez un élément pour le régler, glissez-le pour le déplacer (flèches : 0,5 mm, Maj+flèches : 5 mm).</span><span class="grow"></span>
      <label class="te-zoom">Zoom <input type="range" min="0.4" max="1.2" step="0.05" value="${localStorage.getItem("teZoom") || 0.6}" data-zoom></label></div>
      <div class="te-pages"><div class="te-wrap"><div class="te-cap">Couverture</div><div class="te-scale"><div class="cdc"><section class="pg" data-p="cover"></section></div></div></div>
      <div class="te-wrap"><div class="te-cap">Pages suivantes</div><div class="te-scale"><div class="cdc"><section class="pg" data-p="page"></section></div></div></div></div></div>
    <aside class="te-panel">
      <div class="te-actions"><button class="btn primary" data-save>Enregistrer</button><button class="btn" data-test>👁 Aperçu PDF</button><button class="btn ghost" data-reset title="Remettre les positions, couleurs et textes d'origine (les images choisies sont gardées)">Réinitialiser</button></div>
      <section class="te-sec" data-sel></section>
      <details class="te-sec" open><summary>Marges du contenu et cartouche</summary><div class="te-grid" data-body></div></details>
      <details class="te-sec"><summary>Couleurs</summary><div class="te-grid" data-colors></div></details>
      <details class="te-sec"><summary>Images et logos</summary><div data-images></div></details>
      <details class="te-sec"><summary>Textes</summary><div data-texts></div></details>
    </aside></div>`;
  const style = document.createElement("style"); main.appendChild(style);
  const zoom = $("[data-zoom]", main);
  $("[data-name]", main).oninput = (e) => { t.name = e.target.value; dirty = true; };
  const applyZoom = () => { localStorage.setItem("teZoom", zoom.value); $$(".te-scale", main).forEach((s) => { s.style.transform = `scale(${zoom.value})`; s.parentElement.style.width = `${210 * PX_MM * zoom.value}px`; s.parentElement.style.height = `${297 * PX_MM * zoom.value + 24}px`; }); };
  zoom.oninput = applyZoom;
  const L = () => t.layout;
  const sampleBody = `<div class="cbody"><h1 class="ch"><span class="n">3.</span>Contexte</h1><div class="blk"><p>À la demande du service comptabilité du site de Briare, le projet vise à générer automatiquement les factures intersociétés à partir des bons de livraison validés.</p></div>
    <h2 class="ch"><span class="n">3.1.</span>Périmètre</h2><div class="blk"><table class="t"><tr><th>Société</th><th>Site</th><th>Flux</th></tr><tr><td>Hutchinson SNC</td><td>Briare</td><td>Émettrice</td></tr><tr><td>Hutchinson Polska</td><td>Łódź</td><td>Réceptrice</td></tr></table></div>
    <h2 class="ch"><span class="n">3.2.</span>Règles de gestion</h2><div class="blk"><p>La société émettrice est celle du site expéditeur du bon de livraison ; la société réceptrice est déduite du code client.</p></div></div>`;
  const render = () => {
    style.textContent = cdcCss(t, d) + `.te .cdc [data-el] { cursor: move; } .te .cdc [data-el]:hover { outline: 1px dashed #2563eb; outline-offset: 1px; } .te .cdc [data-el].sel { outline: 2px solid #2563eb; outline-offset: 1px; }`;
    $("[data-p=cover]", main).innerHTML = coverHtml(d, t, urls);
    $("[data-p=page]", main).innerHTML = headerHtml(d, t, urls) + footerHtml(d, t, urls, 4, 7) + sampleBody;
    $$("[data-el]", main).forEach((el) => el.classList.toggle("sel", el.dataset.el === sel));
    drawSel();
  };
  const mark = () => { dirty = true; render(); };
  // --- Élément sélectionné
  const num = (k, prop, label, step = 0.5) => `<label>${label}<input class="input" type="number" step="${step}" data-k="${k}" data-prop="${prop}" value="${L()[k]?.[prop] ?? ""}"></label>`;
  function drawSel() {
    const box = $("[data-sel]", main), e = L()[sel] || {};
    const fields = [];
    if ("x" in e) fields.push(num(sel, "x", "Gauche (mm)"));
    if ("y" in e) fields.push(num(sel, "y", "Haut (mm)"));
    if ("w" in e) fields.push(num(sel, "w", "Largeur (mm)"));
    if ("h" in e) fields.push(num(sel, "h", "Hauteur (mm)"));
    if ("fs" in e) fields.push(num(sel, "fs", "Taille du texte (pt)"));
    box.innerHTML = `<h4>${esc(LABELS[sel] || sel)}</h4><div class="te-grid">${fields.join("")}</div>`;
    bindNums(box);
  }
  function bindNums(root) {
    $$("input[data-k]", root).forEach((inp) => (inp.onchange = () => {
      const v = parseFloat(inp.value); if (Number.isNaN(v)) return;
      L()[inp.dataset.k] = { ...(L()[inp.dataset.k] || {}), [inp.dataset.prop]: v }; mark();
    }));
  }
  // --- Corps et cartouche
  const drawBody = () => {
    const b = $("[data-body]", main);
    b.innerHTML = num("body", "top", "Haut du texte (mm)") + num("body", "bottom", "Bas du texte (mm)") + num("body", "left", "Marge gauche (mm)") + num("body", "right", "Marge droite (mm)") + num("body", "fs", "Taille du texte (pt)") + num("header", "h", "Hauteur du cartouche (mm)") + num("cover_img", "h", "Hauteur image couverture (mm)");
    bindNums(b);
  };
  // --- Couleurs
  const drawColors = () => {
    const b = $("[data-colors]", main);
    b.innerHTML = COLORS.map(([k, l]) => `<label class="te-col"><input type="color" data-c="${k}" value="${esc(t.colors[k])}"> ${esc(l)}</label>`).join("");
    $$("[data-c]", b).forEach((x) => (x.oninput = () => { t.colors[x.dataset.c] = x.value; mark(); }));
  };
  // --- Images
  const drawImages = () => {
    const b = $("[data-images]", main);
    b.innerHTML = IMAGES.map(([k, l]) => `<div class="te-img"><img src="${urls[k]}" alt=""><div><b>${esc(l)}</b><div class="row"><button class="btn sm" data-ch="${k}">Changer…</button>${t.images[k] ? `<button class="btn sm ghost" data-def="${k}">Par défaut</button>` : `<small style="color:var(--muted)">image par défaut</small>`}</div></div></div>`).join("") + `<input type="file" accept="image/png,image/jpeg" hidden data-file>`;
    let target = null;
    $$("[data-ch]", b).forEach((x) => (x.onclick = () => { target = x.dataset.ch; $("[data-file]", b).click(); }));
    $$("[data-def]", b).forEach((x) => (x.onclick = async () => { t.images[x.dataset.def] = null; await refreshUrls(); }));
    $("[data-file]", b).onchange = async (e) => {
      const f = e.target.files[0]; e.target.value = ""; if (!f || !target) return;
      try { t.images[target] = (await uploadImage(f)).id; await refreshUrls(); } catch (err) { toast(err.message, true); }
    };
  };
  const refreshUrls = async () => {
    const def = { cover: "/tpl/couverture.jpg", logo: "/tpl/logo-hutchinson.png", logo_header: "/tpl/logo-itpss.png", wmip: "/tpl/we-make-it-possible.png", lisere: "/tpl/lisere.png" };
    for (const k of Object.keys(def)) urls[k] = t.images[k] ? `/api/images/${t.images[k]}` : def[k];
    dirty = true; drawImages(); render();
  };
  // --- Textes
  const drawTexts = () => {
    const b = $("[data-texts]", main);
    b.innerHTML = TEXTS.map(([k, l]) => `<label class="lbl">${esc(l)}</label><input class="input" data-t="${k}" value="${esc(t.texts[k] || "")}">`).join("");
    $$("[data-t]", b).forEach((x) => (x.oninput = () => { t.texts[x.dataset.t] = x.value; mark(); }));
  };
  // --- Glisser-déposer
  let drag = null;
  $(".te-pages", main).addEventListener("pointerdown", (e) => {
    const el = e.target.closest(".te .cdc [data-el]"); if (!el) return;
    e.preventDefault();
    sel = el.dataset.el; render();
    const e0 = L()[sel] || {};
    drag = { k: sel, x0: e.clientX, y0: e.clientY, ex: e0.x, ey: e0.y, z: +zoom.value };
  });
  const onMove = (e) => {
    if (!drag) return;
    const dx = (e.clientX - drag.x0) / (PX_MM * drag.z), dy = (e.clientY - drag.y0) / (PX_MM * drag.z);
    const e0 = L()[drag.k];
    if (drag.ex !== undefined) e0.x = Math.round((drag.ex + dx) * 2) / 2;
    if (drag.ey !== undefined) e0.y = Math.round((drag.ey + dy) * 2) / 2;
    if (Math.abs(dx) + Math.abs(dy) > 0.3) { drag.moved = true; dirty = true; }
    render();
  };
  const onUp = () => { drag = null; };
  const onKey = (e) => {
    if (!/^Arrow/.test(e.key) || /INPUT|TEXTAREA|SELECT/.test(document.activeElement?.tagName)) return;
    const e0 = L()[sel]; if (!e0) return;
    const st = e.shiftKey ? 5 : 0.5;
    if (e.key === "ArrowLeft" && "x" in e0) e0.x -= st; else if (e.key === "ArrowRight" && "x" in e0) e0.x += st;
    else if (e.key === "ArrowUp" && "y" in e0) e0.y -= st; else if (e.key === "ArrowDown" && "y" in e0) e0.y += st; else return;
    e.preventDefault(); mark();
  };
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
  document.addEventListener("keydown", onKey);
  // --- Actions
  const save = async () => { await api("/api/settings/template", { method: "PUT", json: t }); dirty = false; toast("Template enregistré : il s'applique à tous les exports Word et PDF"); };
  $("[data-save]", main).onclick = save;
  $("[data-reset]", main).onclick = async () => {
    if (!(await confirmBox("Remettre les positions, les couleurs et les textes d'origine ? Les images choisies sont gardées.", "Réinitialiser"))) return;
    t = { ...structuredClone(def), images: t.images }; dirty = true; drawBody(); drawColors(); drawTexts(); render();
  };
  $("[data-test]", main).onclick = async () => {
    if (dirty) await save();
    window.open("/print.html#/sample/0", "_blank");
  };
  drawBody(); drawColors(); drawImages(); drawTexts(); render(); applyZoom();
  const beforeLeave = (e) => { if (dirty) { e.preventDefault(); e.returnValue = ""; } };
  window.addEventListener("beforeunload", beforeLeave);
  return () => {
    window.removeEventListener("pointermove", onMove); window.removeEventListener("pointerup", onUp);
    document.removeEventListener("keydown", onKey); window.removeEventListener("beforeunload", beforeLeave);
    if (dirty && confirm("Le template a été modifié. L'enregistrer avant de quitter ?")) api("/api/settings/template", { method: "PUT", json: t }).then(() => toast("Template enregistré"));
  };
}
