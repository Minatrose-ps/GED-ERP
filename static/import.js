// Écran d'import (pages Copilot, schéma de base).
import { $, SHORT, api, confirmBox, esc, fileDrop, h, toast } from "./util.js";
import { main, setLabel, setNav, showSidebar, state } from "./etat.js";
import { loadSpaces, loadTree } from "./arbre.js";
import { renderDbImport } from "./schema.js";

export async function viewImport(kind) {
  setNav("import"); showSidebar(false); setLabel(kind === "db" ? "Import de schéma" : "Import de pages");
  main.innerHTML = `<div class="wrap"><div class="home-hero"><h1>⬆ Import</h1><p style="color:var(--muted);margin:0">Que voulez-vous importer ?</p></div>
    <div class="seg-tabs"><a href="#/import/pages" class="${kind === "db" ? "" : "on"}"><b>📄 Pages de documentation</b><small>Menus, programmes, VE, procédures…</small></a><a href="#/import/db" class="${kind === "db" ? "on" : ""}"><b>🗄️ Schéma de base de données</b><small>Tables, colonnes, relations</small></a></div>
    <div data-box></div></div>`;
  const box = $("[data-box]", main);
  if (kind === "db") return renderDbImport(box);
  box.innerHTML = `<p style="color:var(--muted);margin-top:0">1. Donnez la notice à Copilot avec vos sources (code, écrans, explications). 2. Il produit un fichier JSON. 3. Déposez-le ici : les pages sont créées ou mises à jour. Une page existante n'est mise à jour que si c'est <b>la même page</b> (même type, même code <b>et même titre</b>) : un code partagé, comme les onglets d'un écran, crée une nouvelle page sans rien écraser. Toute mise à jour est signalée et demandée avant l'import, et une sauvegarde de la base est faite à chaque import.</p>
    <div class="page-actions"><a class="btn" href="/docs/notice-copilot-pages.md" download>📄 Télécharger la notice Copilot (pages)</a><a class="btn ghost" href="/docs/exemple-pages.json" download>Exemple de fichier</a></div>
    <div class="ed-section">
      <div class="step"><i>1</i>Choisissez le fichier JSON produit par Copilot</div><div data-drop></div>
      <div class="step"><i>1b</i>Images des captures (facultatif) : les fichiers PNG ou JPG cités dans le JSON (<span class="mono">"image": "01-menu.png"</span>)</div><div data-imgs></div><div data-imgcheck class="muted-s"></div>
      <details style="margin-top:8px"><summary style="cursor:pointer;font-size:13px;color:var(--muted)">…ou coller le contenu JSON à la main</summary><textarea class="input mono" rows="10" data-json placeholder='{"format": "silverdoc-pages/1", "pages": [...]}' style="margin-top:6px"></textarea></details>
      <div class="step"><i>2</i>Espace de destination</div>
      <select class="input" style="width:auto" data-space><option value="">Celui indiqué dans le fichier</option>${state.spaces.map((s) => `<option value="${s.id}">${esc(s.name)}</option>`).join("")}</select>
      <div class="step"><i>3</i>Vérifier puis importer</div>
      <div class="row"><button class="btn" data-preview style="font-size:15px;padding:8px 16px">👁 Prévisualiser</button><button class="btn primary" data-run style="font-size:15px;padding:8px 18px">⬆ Importer les pages</button></div>
      <div data-report class="report" style="margin-top:12px"></div></div>`;
  const ta = $("[data-json]", box);
  $("[data-drop]", box).appendChild(fileDrop(".json,application/json", "Fichier de pages (.json)", (text) => { ta.value = text; checkImages(); run(true); }));
  // Images jointes : associées aux captures du JSON par leur nom de fichier
  const imgs = new Map();
  const keyOf = (n) => String(n).split(/[\\/]/).pop().trim().toLowerCase();
  const stem = (n) => keyOf(n).replace(/\.[a-z0-9]+$/, "");
  const findImg = (name) => imgs.get(keyOf(name)) || [...imgs.values()].find((f) => stem(f.name) === stem(name));
  const imageRefs = () => {
    let d; try { d = JSON.parse(ta.value.replace(/^\uFEFF/, "")); } catch { return null; }
    const refs = [];
    for (const p of d.pages || []) {
      if (typeof p.screenshot === "string" && p.screenshot && !p.screenshot.startsWith("data:")) refs.push({ o: p, k: "screenshot", name: p.screenshot, page: p.title });
      for (const sc of p.screenshots || []) if (typeof sc.image === "string" && sc.image && !sc.image.startsWith("data:")) refs.push({ o: sc, k: "image", name: sc.image, page: p.title, id: sc.id });
    }
    return { d, refs };
  };
  const checkImages = () => {
    const r = imageRefs(), out = $("[data-imgcheck]", box);
    if (!r || !r.refs.length) { out.innerHTML = imgs.size ? `${imgs.size} image(s) choisie(s), mais le JSON ne cite aucun nom de fichier d'image.` : ""; return; }
    const ok = r.refs.filter((x) => findImg(x.name)), miss = r.refs.filter((x) => !findImg(x.name));
    const used = new Set(ok.map((x) => findImg(x.name).name));
    const unused = [...imgs.values()].filter((f) => !used.has(f.name));
    out.innerHTML = `🖼 ${r.refs.length} image(s) citée(s) dans le JSON : <b>${ok.length} trouvée(s)</b>${miss.length ? `, <b class="warn-inline">${miss.length} manquante(s)</b> : ${miss.map((x) => `<span class="mono">${esc(x.name)}</span>`).join(", ")} (la capture sera créée vide, à coller ensuite)` : ""}${unused.length ? `<br>Non utilisée(s) : ${unused.map((f) => `<span class="mono">${esc(f.name)}</span>`).join(", ")}` : ""}`;
  };
  const imgDrop = h(`<div class="file-drop" tabindex="0"><div class="fd-icon">🖼</div><div class="fd-main"><b>Images des captures (.png, .jpg)</b><span>Glissez-les ici (plusieurs à la fois) ou <u>cliquez pour les choisir</u></span></div><div class="fd-file hidden"></div><input type="file" accept=".png,.jpg,.jpeg,image/png,image/jpeg" multiple hidden></div>`);
  const addImgs = (files) => {
    for (const f of files) if (/\.(png|jpe?g)$/i.test(f.name)) imgs.set(keyOf(f.name), f);
    const info = $(".fd-file", imgDrop);
    info.classList.toggle("hidden", !imgs.size); imgDrop.classList.toggle("has-file", imgs.size > 0);
    info.innerHTML = `✅ <b>${imgs.size} image(s)</b> <a href="#" data-clear>vider</a>`;
    const clr = $("[data-clear]", info); if (clr) clr.onclick = (e) => { e.preventDefault(); e.stopPropagation(); imgs.clear(); addImgs([]); };
    checkImages();
  };
  const imgInput = $("input", imgDrop);
  imgDrop.onclick = (e) => { if (!e.target.closest("[data-clear]")) imgInput.click(); };
  imgInput.onchange = () => { addImgs(imgInput.files); imgInput.value = ""; };
  imgDrop.ondragover = (e) => { e.preventDefault(); imgDrop.classList.add("over"); };
  imgDrop.ondragleave = () => imgDrop.classList.remove("over");
  imgDrop.ondrop = (e) => { e.preventDefault(); imgDrop.classList.remove("over"); addImgs(e.dataTransfer.files); };
  $("[data-imgs]", box).appendChild(imgDrop);
  ta.addEventListener("input", checkImages);
  const asDataUrl = (f) => new Promise((res, rej) => { const r = new FileReader(); r.onload = () => res(r.result); r.onerror = rej; r.readAsDataURL(f); });
  /** Corps envoyé : le JSON où chaque nom d'image joint est remplacé par l'image elle-même. */
  const body = async () => {
    const r = imageRefs();
    if (!r || !r.refs.some((x) => findImg(x.name))) return ta.value;
    for (const x of r.refs) { const f = findImg(x.name); if (f) x.o[x.k] = await asDataUrl(f); }
    return JSON.stringify(r.d);
  };
  const actionLi = (a) => {
    const upd = a.action === "mise à jour";
    return `<li class="${upd ? "act-upd" : a.action === "création" ? "act-new" : ""}">${upd ? "✏️ <b>Mise à jour de la page existante</b>" : a.action === "création" ? (a.kind === "dossier" ? "📁 Nouveau dossier" : "➕ Nouvelle page") : esc(a.action)} : <b>${esc(a.title)}</b> ${a.kind ? `<span class="kind k-${esc(a.kind)}">${esc(SHORT[a.kind] || a.kind)}</span>` : ""} ${a.code ? `<span class="mono">${esc(a.code)}</span>` : ""}${upd && a.old_title && a.old_title !== a.title ? ` <span class="warn-inline">(renommée, titre actuel : « ${esc(a.old_title)} »)</span>` : ""}${a.kept ? ` <span class="kept">${a.kept} élément(s) ajouté(s) ou corrigé(s) à la main gardé(s)</span>` : ""}${upd && a.page_id ? ` <a href="#/page/${a.page_id}" target="_blank">voir</a>` : ""}</li>`;
  };
  const report = (r, dry) => {
    const upd = r.actions.filter((a) => a.action === "mise à jour").length;
    $("[data-report]", box).innerHTML = `<b>${dry ? "Aperçu (rien n'est encore enregistré)" : "Import terminé"}</b> — ${r.actions.length} action(s)${upd ? ` dont <b class="warn-inline">${upd} mise(s) à jour de pages existantes</b>` : ""}
      <ul class="act-list">${r.actions.map(actionLi).join("")}</ul>
      ${r.warnings.length ? `<ul class="warn-list">${r.warnings.map((w) => `<li>⚠ ${esc(w)}</li>`).join("")}</ul>` : ""}
      ${!dry && r.backup ? `<p class="muted-s">Sauvegarde de la base faite juste avant l'import : <span class="mono">${esc(r.backup)}</span>. L'ancienne version de chaque page mise à jour est aussi dans son historique.</p>` : ""}`;
  };
  const call = async (dry) => {
    const sp = $("[data-space]", box).value;
    return api(`/api/import/pages?dry_run=${dry}${sp ? "&space_id=" + sp : ""}`, { method: "POST", body: await body(), headers: { "Content-Type": "application/json" } });
  };
  const run = async (dry) => {
    if (!ta.value.trim()) return toast("Choisissez d'abord un fichier", true);
    try {
      // Toujours un aperçu d'abord ; une mise à jour de page existante doit être confirmée
      const pre = await call(true);
      report(pre, true);
      if (dry) return;
      const upd = pre.actions.filter((a) => a.action === "mise à jour");
      if (upd.length && !(await confirmBox(`Cet import va MODIFIER ${upd.length} page(s) existante(s) : ${upd.map((a) => `« ${a.old_title || a.title} »`).join(", ")}. Leur version actuelle restera dans l'historique. Continuer ?`, "Mettre à jour ces pages"))) return;
      const r = await call(false);
      report(r, false);
      await loadSpaces(); await loadTree(); toast("Import terminé");
    } catch (e) { $("[data-report]", box).innerHTML = `<p style="color:#b91c1c">❌ ${esc(e.message)}</p>`; }
  };
  $("[data-preview]", box).onclick = () => run(true);
  $("[data-run]", box).onclick = () => run(false);
}
