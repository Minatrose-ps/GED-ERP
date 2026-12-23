// Écrans des pages : consultation, modification, historique, templates, accueil.
import { $, $$, KINDS, api, confirmBox, esc, exportDoc, frDate, h, modal, toast } from "./util.js";
import { crumbsHtml, current, docLink, isProjectOnDisk, main, setLabel, setNav, showSidebar, spaceOf, state } from "./etat.js";
import { loadTree, markPage } from "./arbre.js";
import { viewFolder } from "./dossiers.js";
import { newDocDialog, viewFile, viewProject } from "./projet.js";
import { docStrip, modelStrip } from "./fiche.js";
import { showSearchHits } from "./recherche.js";
import { route } from "./app.js";
import { renderPage } from "./viewer.js";
import { openEditor } from "./editor.js";
import { forgetPage, moveToTrash } from "./corbeille.js";

// ---------- Nouvelle page ----------
export async function newPageDialog({ parent_id = null, kind = "", code = "", title = "", classic = false, back } = {}) {
  if (!state.space) return toast("Créez d'abord un espace", true);
  // Projet sur OneDrive : on crée d'abord un vrai document Word (une page SilverDoc reste possible)
  if (!classic && !kind && isProjectOnDisk()) return newDocDialog({ parent_id });
  const templates = await api("/api/templates");
  const parents = state.tree.slice().sort((a, b) => (b.kind === "dossier") - (a.kind === "dossier")).map((p) => `<option value="${p.id}" ${p.id === parent_id ? "selected" : ""}>${p.kind === "dossier" ? "📁 " : ""}${esc(p.title)}</option>`).join("");
  const m = modal({
    title: "Nouvelle page", back,
    body: `<label class="lbl">Titre</label><input class="input" data-t value="${esc(title)}" placeholder="ex. Saisie des commandes">
      <div class="row"><div class="grow"><label class="lbl">Type</label><select class="input" data-k>${Object.entries(KINDS).filter(([k]) => k !== "fichier").map(([k, l]) => `<option value="${k}">${esc(l)}</option>`).join("")}</select></div>
      <div class="grow"><label class="lbl">Code</label><input class="input mono" data-c value="${esc(code)}" placeholder="ex. VTE010"></div></div>
      <label class="lbl">Sections conseillées</label><select class="input" data-tpl><option value="">Aucune (page libre)</option>${templates.filter((t) => t.kind !== "fichier").map((t) => `<option value="${t.id}" data-kind="${t.kind}">${esc(t.title)}</option>`).join("")}</select>
      <label class="lbl">Placer sous</label><select class="input" data-p><option value="">(racine de l'espace)</option>${parents}</select>`,
    footer: `<button class="btn primary" data-ok>Créer</button>`,
  });
  const k = $("[data-k]", m.el), tpl = $("[data-tpl]", m.el);
  const syncTpl = () => { const t = templates.find((x) => x.kind === k.value); tpl.value = t ? t.id : ""; };
  k.onchange = syncTpl;
  if (kind) { k.value = kind; syncTpl(); }
  tpl.onchange = () => { const o = tpl.selectedOptions[0]; if (o?.dataset.kind) k.value = o.dataset.kind; };
  setTimeout(() => $("[data-t]", m.el).focus(), 50);
  const ok = async () => {
    const t = $("[data-t]", m.el).value.trim(); if (!t) return toast("Titre obligatoire", true);
    const r = await api("/api/pages", { method: "POST", json: { title: t, kind: k.value, code: $("[data-c]", m.el).value.trim(), space_id: state.space, parent_id: +$("[data-p]", m.el).value || null, template_id: +tpl.value || null, content: { blocks: [], meta: { deps: [], tables: [] } } } });
    m.close(); await loadTree(); location.hash = `#/page/${r.id}/edit`;
  };
  $("[data-ok]", m.el).onclick = ok;
  $("[data-t]", m.el).onkeydown = (e) => { if (e.key === "Enter") ok(); };
}

export async function viewHome() {
  setNav("doc"); showSidebar(true); setLabel("Accueil");
  main.innerHTML = `<div class="wrap"><div class="home-hero"><h1>Documentation SilverCS</h1><p style="color:var(--muted);font-size:17px;margin:0">Pages fonctionnelles, programmes, variables d'environnement, paramétrage et schéma de la base, au même endroit.</p></div>
    <div class="cards" style="margin-top:20px">
      ${state.spaces.map((s) => `<a class="card" data-sp="${s.id}" href="#/space/${s.id}" style="border-top:5px solid ${esc(s.color)};color:inherit;text-decoration:none"><h3>${s.meta?.root ? "☁ " : ""}${esc(s.name)}</h3><p>${esc(s.description || (s.meta?.type === "projet" ? `Projet${s.meta.site ? " · " + s.meta.site : ""}` : ""))}</p><small style="color:var(--muted)">${s.pages} élément(s)</small><div class="sp-badges"></div></a>`).join("")}
      <a class="card" href="#/db" style="border-top:5px solid #be185d;color:inherit;text-decoration:none"><h3>🗄️ Bases de données</h3><p>Schéma des tables, relations et chemins de jointure pour Crystal Reports.</p></a>
      <a class="card" href="#/import" style="border-top:5px solid #0f766e;color:inherit;text-decoration:none"><h3>⬆ Import</h3><p>Pages de documentation ou schéma de base de données, à partir d'un fichier produit par Copilot.</p></a>
    </div></div>`;
  // Projets sur OneDrive : ce qui demande votre attention
  if (state.spaces.some((x) => x.meta?.root)) {
    const ov = await api("/api/files/overview").catch(() => []);
    for (const o of ov) {
      const el = $(`[data-sp="${o.space}"] .sp-badges`, main); if (!el) continue;
      el.innerHTML = [o.root_ok ? "" : `<span class="tag bad">dossier introuvable</span>`, `<span class="tag">${o.docs} document(s)</span>`, o.changed ? `<span class="tag chg">${o.changed} modifié(s)</span>` : "",
        o.locked ? `<span class="tag lock">${o.locked} ouvert(s)</span>` : "", o.statuts["En relecture"] ? `<span class="tag st-enrelecture">${o.statuts["En relecture"]} en relecture</span>` : "", o.to_adopt ? `<span class="tag info">${o.to_adopt} à rattacher</span>` : ""].join("");
    }
  }
}

export async function viewSpace(id) {
  setNav("doc"); showSidebar(true);
  if (state.space !== id && spaceOf(id)) { state.space = id; localStorage.setItem("space", id); $("#space-select").value = id; state.ready = loadTree(); }
  await current(state.ready.catch(loadTree));
  markPage(null);
  const sp = state.spaces.find((s) => s.id === id);
  if (!sp) return viewHome();
  docLink(`#/space/${id}`);
  setLabel(sp.name);
  if (sp.meta?.type === "projet") return viewProject(sp);
  const counts = {};
  state.tree.filter((p) => p.kind !== "dossier").forEach((p) => (counts[p.kind] = (counts[p.kind] || 0) + 1));
  main.innerHTML = `<div class="wrap"><div class="home-hero"><h1>${esc(sp.name)}</h1><p style="color:var(--muted)">${esc(sp.description || "")}</p></div>
    <div class="page-actions"><button class="btn primary" data-new>+ Nouvelle page</button>
      <button class="btn" data-x="docx">⬇ Word (tout l'espace)</button><button class="btn" data-x="pdf">⬇ PDF</button><button class="btn" data-x="xlsx">⬇ Excel</button></div>
    <div class="cards" style="margin-top:20px">${Object.entries(counts).map(([k, n]) => `<div class="card"><span class="kind k-${k}">${esc(KINDS[k] || k)}</span><h3>${n}</h3></div>`).join("") || `<p class="empty-hint">Espace vide.</p>`}</div></div>`;
  $("[data-new]", main).onclick = () => newPageDialog();
  $$("[data-x]", main).forEach((b) => (b.onclick = () => exportDoc("space", id, b.dataset.x)));
}

export async function viewPage(id) {
  setNav("doc"); showSidebar(true);
  const page = await current(api(`/api/pages/${id}`).catch((e) => { if (/introuvable/i.test(e.message)) return null; throw e; }));
  if (!page) { if (localStorage.getItem("lastDoc") === `#/page/${id}`) docLink(""); main.innerHTML = `<div class="wrap"><h2>Page introuvable</h2></div>`; return; }
  if (page.is_template) { setNav("templates"); if (localStorage.getItem("lastDoc") === `#/page/${id}`) docLink(""); } else docLink(`#/page/${id}`);
  setLabel(page.title);
  if (page.space_id && page.space_id !== state.space) { state.space = page.space_id; localStorage.setItem("space", page.space_id); $("#space-select").value = page.space_id; state.ready = loadTree(); }
  state.pageId = id;
  state.ready.then(() => state.pageId === id && markPage(id)); // le menu suit, sans retarder la page
  main.scrollTop = 0;
  if (page.kind === "dossier" || page.kind === "fichier") await current(state.ready.catch(loadTree)); // ces écrans lisent le menu
  if (page.kind === "dossier") return viewFolder(page);
  if (page.kind === "fichier" && !page.is_template) return viewFile(page);
  state.cleanup = renderPage(main, page, { scroller: main });
  setTimeout(() => showSearchHits(id), 0);
  const doc = $(".doc", main);
  if (!page.is_template) doc.prepend(h(crumbsHtml(page)));
  const actions = h(`<div class="page-actions">
    <button class="btn primary" data-edit>✏️ Modifier</button>
    ${page.is_template ? "" : `<button class="btn" data-sub>+ Sous-page</button>`}
    <button class="btn" data-x="docx">⬇ Word</button><button class="btn" data-x="pdf">⬇ PDF</button><button class="btn" data-x="xlsx">⬇ Excel</button>
    <button class="btn ghost" data-hist>🕘 Historique</button><button class="btn ghost danger" data-del>🗑 Supprimer</button></div>`);
  $(".page-head", doc).appendChild(actions);
  if (page.draft_at) {
    const n = h(`<div class="ed-note"><span>📝 Vous avez un brouillon du ${esc(frDate(page.draft_at))} sur cette page, pas encore enregistré.</span><a class="btn sm" href="#/page/${id}/edit">Le reprendre</a></div>`);
    actions.after(n);
  }
  if (!page.is_template) docStrip(page, actions);
  else if (page.kind === "fichier") modelStrip(page, actions);
  $("[data-edit]", actions).onclick = () => (location.hash = `#/page/${id}/edit`);
  const sub = $("[data-sub]", actions); if (sub) sub.onclick = () => newPageDialog({ parent_id: id });
  $$("[data-x]", actions).forEach((b) => (b.onclick = () => exportDoc("page", id, b.dataset.x)));
  $("[data-hist]", actions).onclick = () => historyDialog(page);
  $("[data-del]", actions).onclick = async () => {
    if (!(await confirmBox(`Supprimer « ${page.title} » et ses sous-pages ? Elles restent 30 jours dans la corbeille.`, "Supprimer"))) return;
    await moveToTrash(`/api/pages/${id}`, `« ${page.title} »`); forgetPage(id); await loadTree();
    location.hash = page.is_template ? "#/templates" : page.parent_id ? `#/page/${page.parent_id}` : `#/space/${state.space}`;
  };
}

export async function viewEdit(id) {
  $("#hl-bar")?.remove(); state.hl = null;
  const [page, draft] = await current(Promise.all([api(`/api/pages/${id}`), api(`/api/pages/${id}/draft`)]));
  if (page.kind === "dossier" || (page.kind === "fichier" && !page.is_template)) return viewPage(id);
  setNav(page.is_template ? "templates" : "doc"); showSidebar(!page.is_template); setLabel(`${page.title} (édition)`);
  await current(state.ready.catch(loadTree)); markPage(id);
  main.scrollTop = 0;
  state.editorHash = location.hash;
  state.editor = openEditor(main, page, {
    draft,
    onSaved: async () => { state.editor = null; await loadTree(); location.hash = `#/page/${id}`; },
    onCopied: async (copy) => { state.editor = null; await loadTree(); location.hash = `#/page/${copy}`; },
    onRestart: () => { state.editor = null; viewEdit(id); },
    onCancel: () => { state.editor = null; location.hash = `#/page/${id}`; },
  });
}

async function historyDialog(page) {
  const revs = await api(`/api/pages/${page.id}/revisions`);
  const m = modal({
    title: `Historique — ${page.title}`, wide: true,
    body: `<div class="hist-current">Version actuelle : ${esc(frDate(page.updated_at))}${page.updated_by ? ` par <b>${esc(page.updated_by)}</b>` : ""}</div>` + (revs.length ? `<div class="row" style="align-items:flex-start"><div style="width:300px" data-list>${revs.map((r) => `<div class="tree-item hist-item" data-r="${r.id}"><span class="t">${esc(frDate(r.version_at || r.created_at))}</span><small>${r.author ? esc(r.author) : "auteur inconnu"}</small></div>`).join("")}</div><div class="grow" data-prev style="border-left:1px solid var(--line);padding-left:16px;min-height:300px"><p class="empty-hint">Choisissez une version.</p></div></div>` : `<p class="empty-hint">Aucune version précédente.</p>`),
  });
  $$("[data-r]", m.el).forEach((el) => (el.onclick = async () => {
    $$("[data-r]", m.el).forEach((x) => x.classList.toggle("active", x === el));
    const rev = await api(`/api/revisions/${el.dataset.r}`);
    const { pageHtml } = await import("./viewer.js");
    const prev = $("[data-prev]", m.el);
    prev.innerHTML = `<div class="row" style="margin-bottom:8px"><b class="grow">Version du ${esc(frDate(rev.version_at || rev.created_at))}${rev.author ? ` par ${esc(rev.author)}` : ""}</b><button class="btn primary sm" data-restore>Restaurer cette version</button></div>` + pageHtml({ ...page, title: rev.title, content: rev.content, breadcrumb: [] }, "print");
    $("[data-restore]", prev).onclick = async () => {
      if (!(await confirmBox("Restaurer cette version ? La version actuelle restera dans l'historique.", "Restaurer"))) return;
      await api(`/api/pages/${page.id}`, { method: "PUT", json: { title: rev.title, content: rev.content } });
      m.close(); toast("Version restaurée"); await loadTree(); route();
    };
  }));
}

export async function viewTemplates() {
  setNav("templates"); showSidebar(false); setLabel("Templates");
  const list = await current(api("/api/templates"));
  const card = (t) => `<div class="card"><span class="kind k-${esc(t.kind)}">${esc(KINDS[t.kind] || t.kind)}</span><h3>${esc(t.title)}</h3><p>${esc(t.summary || "")}</p>
      <div class="row"><a class="btn sm" href="#/page/${t.id}">Voir</a><a class="btn sm" href="#/page/${t.id}/edit">Modifier</a></div></div>`;
  main.innerHTML = `<div class="wrap"><div class="home-hero"><h1>Templates</h1><p style="color:var(--muted)">Les <b>modèles de documents Word</b> servent à créer les documents des projets (compte-rendu, cahier des charges…) ; les <b>templates de pages</b> donnent la structure des pages de la documentation Silver.</p></div>
    <div class="page-actions"><button class="btn primary" data-new>+ Nouveau template</button></div>
    <h2 class="tpl-sec">📄 Modèles de documents Word (projets)</h2><div class="cards">${list.filter((t) => t.kind === "fichier").map(card).join("") || `<p class="empty-hint">Aucun modèle.</p>`}</div>
    <h2 class="tpl-sec">📘 Templates de pages (documentation Silver)</h2>
    <div class="cards" style="margin-top:18px">${list.filter((t) => t.kind !== "fichier").map((t) => `<div class="card"><span class="kind k-${esc(t.kind)}">${esc(KINDS[t.kind] || t.kind)}</span><h3>${esc(t.title)}</h3><p>${esc(t.summary || "")}</p>
      <div class="row"><a class="btn sm" href="#/page/${t.id}">Voir</a><a class="btn sm" href="#/page/${t.id}/edit">Modifier</a></div></div>`).join("")}</div></div>`;
  $("[data-new]", main).onclick = async () => {
    const m = modal({ title: "Nouveau template", body: `<label class="lbl">Nom</label><input class="input" data-t placeholder="ex. Traitement batch"><label class="lbl">Type des pages créées</label><select class="input" data-k>${Object.entries(KINDS).map(([k, l]) => `<option value="${k}">${esc(l)}</option>`).join("")}</select>`, footer: `<button class="btn primary" data-ok>Créer</button>` });
    $("[data-ok]", m.el).onclick = async () => {
      const t = $("[data-t]", m.el).value.trim(); if (!t) return;
      const r = await api("/api/pages", { method: "POST", json: { title: t, kind: $("[data-k]", m.el).value, is_template: true } });
      m.close(); location.hash = `#/page/${r.id}/edit`;
    };
  };
}
