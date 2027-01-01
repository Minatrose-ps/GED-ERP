// Fenêtre des espaces de documentation et dossier OneDrive / Teams d'un projet.
import { $, $$, api, confirmBox, esc, modal, pickFolder, toast } from "./util.js";
import { state } from "./etat.js";
import { iconSvg } from "./diagram-icons.js";
import { loadSpaces, loadTree } from "./arbre.js";
import { route } from "./app.js";
import { moveToTrash } from "./corbeille.js";

const ico = (id, color, size = 20) => `<span class="sp-ico" style="--ic:${color}"><svg viewBox="0 0 24 24" width="${size}" height="${size}" aria-hidden="true">${iconSvg(id, 0, 0, 24, "currentColor", 2)}</svg></span>`;
/** Partie d'une fenêtre : pastille de couleur, titre, une ligne d'explication, puis les champs. */
const part = (id, color, title, hint, body, attr = "") => `<section class="sp-part" ${attr}><header>${ico(id, color)}<div><h4>${title}</h4><p>${hint}</p></div></header>${body}</section>`;
const TYPES = [["projet", "groupe", "#00863d", "Projet", "Le projet d'un site, rangé selon le processus : Lancement, Suivi, Exécution, Surveillance."], ["doc", "fichier", "#2563eb", "Documentation Silver", "Le fonctionnement du logiciel, en pages libres."]];

/** `tab` : « cur » (espace affiché) ou « new » (création). */
export function spaceDialog(tab = "cur") {
  const sp = state.spaces.find((s) => s.id === state.space);
  const meta = sp?.meta || {}, color = sp?.color || "#2563eb", projet = meta.type === "projet";
  const m = modal({
    title: "Espaces de documentation", wide: true,
    body: `<div class="sp-tabs" role="tablist">${sp ? `<button type="button" role="tab" data-pane="cur">Espace actuel</button>` : ""}<button type="button" role="tab" data-pane="new">＋ Créer un espace</button></div>
      ${sp ? `<div data-p="cur" role="tabpanel">
        <div class="sp-banner" style="--ic:${esc(color)}">${ico(projet ? "groupe" : "fichier", esc(color), 26)}<div class="grow"><b>${esc(sp.name)}</b><small>${[projet ? "Projet" : "Documentation Silver", esc(meta.site || ""), `${sp.pages} élément(s)`].filter(Boolean).join(" · ")}</small></div></div>
        <div class="sp-cols">
          ${part("fichier", "#2563eb", "Identité", "Comment l'espace apparaît dans SilverDoc.", `<label class="lbl">Nom</label><div class="row"><input class="input grow" data-n value="${esc(sp.name)}"><input type="color" data-c value="${esc(color)}" title="Couleur de l'espace" aria-label="Couleur de l'espace"></div>
            <label class="lbl">Type</label><select class="input" data-ty><option value="doc">Documentation Silver</option><option value="projet" ${projet ? "selected" : ""}>Projet</option></select>`)}
          ${part("module", "#7c3aed", "Cartouche des documents", "Repris dans l'en-tête des documents Word et PDF.", `<label class="lbl">Site</label><input class="input" data-site value="${esc(meta.site || "")}" placeholder="ex. DCI / BRI">
            <div class="sp-two"><div><label class="lbl">Nature</label><input class="input" data-nat value="${esc(meta.nature || "")}" placeholder="Silver"></div>
            <div><label class="lbl">Destination</label><input class="input" data-dest value="${esc(meta.destination || "")}" placeholder="${projet ? "Gestion de projet" : "Documentation Silver"}"></div></div>`)}
        </div>
        ${part("serveur", "#0e7490", `Dossier Teams / OneDrive <span class="sp-pill ${meta.root ? "ok" : ""}">${meta.root ? "associé" : "non associé"}</span>`, "Les documents Word et les dossiers y sont créés. Vide : tout reste dans SilverDoc.", rootField("cur", meta.root || "", meta.url || ""))}
        <div class="sp-acts"><button class="btn primary" data-ren>Enregistrer</button><button class="btn" data-tree title="Ajoute les dossiers Lancement, Suivi, Exécution, Surveillance et leurs sous-processus (les dossiers existants sont gardés)">🗂 Ajouter l'arborescence du processus</button><span class="grow"></span><button class="btn ghost danger" data-del>🗑 Supprimer l'espace</button></div></div>` : ""}
      <div data-p="new" role="tabpanel">
        ${part("question", "#f6610e", "Quel type d'espace ?", "Il décide du rangement proposé.", `<input type="hidden" data-nty value="projet"><div class="sp-types">${TYPES.map(([k, ic, c, l, d]) => `<button type="button" class="sp-type" data-type="${k}" style="--ic:${c}">${ico(ic, c, 24)}<span><b>${l}</b><small>${d}</small></span></button>`).join("")}</div>`)}
        ${part("fichier", "#2563eb", "Nom et cartouche", "Le site et la nature sont repris dans l'en-tête des documents.", `<label class="lbl">Nom</label><input class="input" data-new placeholder="ex. Migration ERP CYCLING">
          <div class="sp-two"><div><label class="lbl">Site</label><input class="input" data-nsite placeholder="ex. DCI / BRI"></div><div><label class="lbl">Nature</label><input class="input" data-nnat placeholder="Silver"></div></div>`)}
        ${part("serveur", "#0e7490", "Dossier Teams / OneDrive", "Les documents Word et les dossiers y sont créés. Vide : tout reste dans SilverDoc.", rootField("new", "", ""), "data-nroot")}
        <div class="sp-acts"><span class="grow"></span><button class="btn primary" data-add>Créer l'espace</button></div></div>`,
  });
  const show = (p) => { $$("[data-pane]", m.el).forEach((b) => b.setAttribute("aria-selected", String(b.dataset.pane === p))); $$("[data-p]", m.el).forEach((d) => d.classList.toggle("hidden", d.dataset.p !== p)); m.body.scrollTop = 0; };
  $$("[data-pane]", m.el).forEach((b) => (b.onclick = () => show(b.dataset.pane)));
  show(sp && tab !== "new" ? "cur" : "new");
  const pickType = (k) => { $("[data-nty]", m.el).value = k; $$("[data-type]", m.el).forEach((b) => { b.classList.toggle("on", b.dataset.type === k); b.setAttribute("aria-pressed", String(b.dataset.type === k)); }); $("[data-nroot]", m.el).classList.toggle("hidden", k !== "projet"); };
  $$("[data-type]", m.el).forEach((b) => (b.onclick = () => pickType(b.dataset.type)));
  pickType("projet");
  wireRootField(m.el, "cur"); wireRootField(m.el, "new");
  $("[data-add]", m.el).onclick = async () => {
    const name = $("[data-new]", m.el).value.trim(); if (!name) return $("[data-new]", m.el).focus();
    const type = $("[data-nty]", m.el).value;
    const root = type === "projet" ? rootValue(m.el, "new") : {};
    const r = await api("/api/spaces", { method: "POST", json: { name, color: type === "projet" ? "#00863d" : "#2563eb", meta: { type, site: $("[data-nsite]", m.el).value, nature: $("[data-nnat]", m.el).value, ...root }, process_tree: type === "projet" } });
    state.space = r.id; localStorage.setItem("space", r.id); m.close(); await loadSpaces(); await loadTree(); location.hash = `#/space/${r.id}`;
    if (r.disk) toast(r.disk, true);
    else if (type === "projet") toast(root.root ? "Projet créé : l'arborescence du processus est aussi créée dans le dossier Teams" : "Projet créé avec l'arborescence du processus");
  };
  if (sp) {
    const metaNow = () => ({ ...meta, type: $("[data-ty]", m.el).value, site: $("[data-site]", m.el).value, nature: $("[data-nat]", m.el).value, destination: $("[data-dest]", m.el).value, root: "", url: "", ...rootValue(m.el, "cur") });
    $("[data-ren]", m.el).onclick = async () => {
      const r = await api(`/api/spaces/${sp.id}`, { method: "PUT", json: { name: $("[data-n]", m.el).value, description: sp.description, color: $("[data-c]", m.el).value, meta: metaNow() } });
      m.close(); await loadSpaces(); await loadTree(); toast(r.disk || "Espace enregistré", !!r.disk); route();
    };
    $("[data-tree]", m.el).onclick = async () => {
      const r = await api(`/api/spaces/${sp.id}/process-tree`, { method: "POST" });
      await loadTree(); toast(r.disk || (r.created ? `${r.created} dossier(s) du processus ajoutés` : "L'arborescence du processus est déjà complète"), !!r.disk);
    };
    $("[data-del]", m.el).onclick = async () => {
      if (!(await confirmBox(`Supprimer l'espace « ${sp.name} » et toutes ses pages (${sp.pages}) ? Il reste 30 jours dans la corbeille.`, "Supprimer"))) return;
      await moveToTrash(`/api/spaces/${sp.id}`, `Espace « ${sp.name} »`); state.space = null; m.close(); await loadSpaces(); await loadTree(); location.hash = "#/";
    };
  }
}

/** Champ « Dossier OneDrive / Teams du projet » : bibliothèques synchronisées détectées, Parcourir…, chemin. */
function rootField(key, root, url) {
  return `<div class="root-field" data-rf="${key}">
    <div class="row"><input class="input grow mono" data-root value="${esc(root)}" placeholder="ex. C:\\Users\\vous\\Hutchinson\\Migration CYCLING - Documents"><button class="btn" data-pick>Parcourir…</button><button class="btn" data-libs title="Équipes Teams synchronisées sur ce PC">☁ Équipes synchronisées</button></div>
    <input type="hidden" data-url value="${esc(url)}"><div class="libs hidden" data-liblist></div></div>`;
}
function wireRootField(root, key) {
  const box = $(`[data-rf="${key}"]`, root); if (!box) return;
  const inp = $("[data-root]", box), url = $("[data-url]", box), list = $("[data-liblist]", box);
  inp.oninput = () => (url.value = "");
  $("[data-pick]", box).onclick = async () => { const d = await pickFolder(inp.value, "Dossier Teams / OneDrive du projet"); if (d) { inp.value = d; url.value = ""; } };
  $("[data-libs]", box).onclick = async () => {
    list.classList.remove("hidden"); list.innerHTML = `<p class="empty-hint">Recherche des équipes synchronisées…</p>`;
    const libs = await api("/api/fs/onedrive").catch(() => []);
    if (!libs.length) { list.innerHTML = `<p class="empty-hint">Aucune bibliothèque Teams synchronisée trouvée. Dans Teams, onglet <b>Fichiers</b>, cliquez <b>Synchroniser</b>, puis réessayez (ou utilisez Parcourir…).</p>`; return; }
    list.innerHTML = libs.map((l, i) => `<button class="lib" data-i="${i}"><b>${esc(l.name)}</b><small class="mono">${esc(l.path)}</small></button>`).join("");
    $$("[data-i]", list).forEach((b) => (b.onclick = async () => {
      const l = libs[+b.dataset.i];
      // Un sous-dossier de l'équipe peut être choisi ensuite avec Parcourir…
      inp.value = l.path; url.value = l.url || ""; list.classList.add("hidden");
    }));
  };
}
function rootValue(root, key) {
  const box = $(`[data-rf="${key}"]`, root); if (!box) return {};
  const r = $("[data-root]", box).value.trim();
  return r ? { root: r, url: $("[data-url]", box).value.trim() } : {};
}
