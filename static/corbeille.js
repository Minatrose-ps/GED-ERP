// Corbeille : ce qui a été supprimé depuis 30 jours, et l'annulation juste après une suppression.
import { KINDS, $, $$, api, confirmBox, esc, frDate, modal, part, toast } from "./util.js";
import { current, docLink, main, setLabel, setNav, showSidebar, state } from "./etat.js";
import { loadSpaces, loadTree } from "./arbre.js";
import { route } from "./app.js";

/** Supprime un élément (page, espace, base), puis propose d'annuler pendant quelques secondes. */
export async function moveToTrash(url, label) {
  const r = await api(url, { method: "DELETE" });
  toast(`${label} : dans la corbeille pour 30 jours`, false, { label: "Annuler", run: () => restoreItem(r.trash) });
}

async function restoreItem(id) {
  const r = await api(`/api/trash/${id}/restore`, { method: "POST" });
  if (r.space_id && !r.template) { state.space = r.space_id; localStorage.setItem("space", r.space_id); }
  await loadSpaces(); await loadTree();
  toast(r.note || "Restauré", !!r.note);
  const to = r.page_id ? `#/page/${r.page_id}` : r.db_id ? `#/db/${r.db_id}` : `#/space/${r.space_id}`;
  if (location.hash === to) route(); else location.hash = to;
}

const LABELS = { espace: "Espace", base: "Base de données", dossier: "Dossier", fichier: "Document" };
const detail = (t) => [t.space && esc(t.space), t.kind === "base" ? `${t.pages} table(s)` : t.kind === "espace" ? `${t.pages} page(s)` : t.pages > 1 ? `avec ${t.pages - 1} sous-page(s)` : ""].filter(Boolean).join(" · ");

const INTRO = "Ce que vous supprimez reste ici 30 jours, avec son historique. Une page restaurée retrouve sa place, et les liens qui y mènent fonctionnent de nouveau.";
export async function viewTrash() {
  setNav(""); showSidebar(true); setLabel("Corbeille");
  const list = await current(api("/api/trash"));
  main.innerHTML = `<div class="wrap"><div class="home-hero"><h1>🗑 Corbeille</h1><p style="color:var(--muted)">${INTRO}</p></div><div></div></div>`;
  renderTrash($(".wrap", main).lastElementChild, list, viewTrash);
}

/** Corbeille dans un onglet des réglages. */
export async function trashDialog(back) {
  const list = await api("/api/trash");
  const m = modal({ title: "Corbeille", back, body: part("archive", "#f6610e", "Éléments supprimés", INTRO, `<div data-trash></div>`) });
  const again = async () => renderTrash($("[data-trash]", m.el), await api("/api/trash"), again, m.close);
  renderTrash($("[data-trash]", m.el), list, again, m.close);
}

/** `again` : relit la liste ; `leave` : avant d'aller voir l'élément restauré. */
function renderTrash(host, list, again, leave) {
  host.innerHTML = `${list.length ? `<div class="page-actions"><span class="grow"></span><button class="btn ghost danger" data-empty>Vider la corbeille</button></div>
    <div class="folder-list trash-list">${list.map((t) => `<div class="folder-row"><span class="kind k-${esc(t.kind)}">${esc(LABELS[t.kind] || KINDS[t.kind] || t.kind)}</span><span class="tr-main"><b>${esc(t.title)}</b><small>${detail(t)}</small></span>
      <span class="tr-when">Supprimé le ${esc(frDate(t.deleted_at))}${t.deleted_by ? ` par ${esc(t.deleted_by)}` : ""}<small>encore ${t.days_left} jour${t.days_left > 1 ? "s" : ""}</small></span>
      <button class="btn sm primary" data-r="${t.id}">Restaurer</button><button class="btn sm ghost danger" data-d="${t.id}" title="Supprimer définitivement" aria-label="Supprimer définitivement">✕</button></div>`).join("")}</div>`
      : `<p class="empty-hint">La corbeille est vide.</p>`}`;
  $$("[data-r]", host).forEach((b) => (b.onclick = async () => { b.disabled = true; try { await restoreItem(+b.dataset.r); leave?.(); } catch (e) { b.disabled = false; throw e; } }));
  $$("[data-d]", host).forEach((b) => (b.onclick = async () => {
    const t = list.find((x) => x.id === +b.dataset.d);
    if (!(await confirmBox(`Supprimer définitivement « ${t.title} » ? Il ne pourra plus être restauré.`, "Supprimer définitivement"))) return;
    await api(`/api/trash/${t.id}`, { method: "DELETE" }); again();
  }));
  const all = $("[data-empty]", host);
  if (all) all.onclick = async () => {
    if (!(await confirmBox(`Supprimer définitivement les ${list.length} élément(s) de la corbeille ?`, "Vider la corbeille"))) return;
    await api("/api/trash", { method: "DELETE" }); again();
  };
}

/** Une page supprimée n'est plus celle où ramène « Documentation ». */
export function forgetPage(id) { if (localStorage.getItem("lastDoc") === `#/page/${id}`) docLink(""); }
