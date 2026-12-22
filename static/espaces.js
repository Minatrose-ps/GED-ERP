// Fenêtre des espaces de documentation et dossier OneDrive / Teams d'un projet.
import { $, $$, api, confirmBox, esc, modal, pickFolder, toast } from "./util.js";
import { state } from "./etat.js";
import { loadSpaces, loadTree } from "./arbre.js";
import { route } from "./app.js";
import { moveToTrash } from "./corbeille.js";

export function spaceDialog() {
  const sp = state.spaces.find((s) => s.id === state.space);
  const meta = sp?.meta || {};
  const m = modal({
    title: "Espaces de documentation", wide: true,
    body: `<p style="margin-top:0;color:var(--muted)">Un espace regroupe une arborescence de pages : la <b>documentation Silver</b> (fonctionnement du logiciel) ou un <b>projet</b> d'un site (ex. « Migration ERP département CYCLING »), rangé selon le processus projet.</p>
      ${sp ? `<div class="sp-box"><label class="lbl">Espace actuel</label><div class="row"><input class="input" data-n value="${esc(sp.name)}"><input type="color" data-c value="${esc(sp.color)}" style="width:44px;height:36px;border:0"></div>
        <div class="row" style="margin-top:8px">
          <div><label class="lbl">Type</label><select class="input" data-ty><option value="doc">Documentation Silver</option><option value="projet" ${meta.type === "projet" ? "selected" : ""}>Projet</option></select></div>
          <div class="grow"><label class="lbl">Site (cartouche)</label><input class="input" data-site value="${esc(meta.site || "")}" placeholder="ex. DCI / BRI"></div>
          <div class="grow"><label class="lbl">Nature</label><input class="input" data-nat value="${esc(meta.nature || "")}" placeholder="Silver"></div>
          <div class="grow"><label class="lbl">Destination</label><input class="input" data-dest value="${esc(meta.destination || "")}" placeholder="${meta.type === "projet" ? "Gestion de projet" : "Documentation Silver"}"></div></div>
        ${rootField("cur", meta.root || "", meta.url || "")}
        <div class="row" style="margin-top:10px"><button class="btn primary" data-ren>Enregistrer</button><button class="btn" data-tree title="Ajoute les dossiers Lancement, Suivi, Exécution, Surveillance et leurs sous-processus (les dossiers existants sont gardés)">🗂 Ajouter l'arborescence du processus</button><span class="grow"></span><button class="btn danger" data-del>Supprimer l'espace</button></div></div>` : ""}
      <div class="sp-box"><label class="lbl">Nouvel espace</label>
        <div class="row"><input class="input grow" data-new placeholder="Nom (ex. Migration ERP CYCLING)">
          <select class="input" data-nty style="width:auto"><option value="projet">Projet (arborescence du processus)</option><option value="doc">Documentation Silver</option></select></div>
        <div class="row" style="margin-top:8px"><input class="input" data-nsite placeholder="Site (ex. DCI / BRI)"><input class="input" data-nnat placeholder="Nature (Silver)"></div>
        <div data-nroot>${rootField("new", "", "")}</div>
        <div class="row" style="margin-top:8px"><span class="grow"></span><button class="btn primary" data-add>Créer</button></div></div>`,
  });
  wireRootField(m.el, "cur"); wireRootField(m.el, "new");
  $("[data-nty]", m.el).onchange = () => ($("[data-nroot]", m.el).style.display = $("[data-nty]", m.el).value === "projet" ? "" : "none");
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
  return `<div class="root-field" data-rf="${key}"><label class="lbl">Dossier OneDrive / Teams du projet <small style="font-weight:400;color:var(--muted)">(documents Word et dossiers créés dedans ; vide = tout reste dans SilverDoc)</small></label>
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
