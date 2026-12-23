// Application : choix de l'écran selon l'adresse, et démarrage.
import { $, api, esc, toast } from "./util.js";
import { LEFT, current, docLink, main, nav, pushNav, renderBack, setLabel, setNav, showSidebar, state } from "./etat.js";
import { loadSpaces, loadTree, markPage } from "./arbre.js";
import { viewEdit, viewHome, viewPage, viewSpace, viewTemplates } from "./pages.js";
import { askUser, renderBrand, renderUser } from "./reglages.js";
import { autoCheckUpdate, setUpdateBadge } from "./maj.js";
import { viewImport } from "./import.js";
import { watchBackup } from "./sauvegarde.js";
import { renderDbList, renderSchema } from "./schema.js";
import { renderTemplateEditor } from "./tpleditor.js";
import "./theme.js";
import "./dossiers.js";
import "./espaces.js";
import "./projet.js";
import "./fiche.js";
import "./recherche.js";
import { viewTrash } from "./corbeille.js";
import { canEdit, start } from "./comptes.js";

// ---------- Routeur ----------
let lastHash = location.hash;
export async function route() {
  const ed = state.editor;
  if (ed?.isDirty()) {
    if (location.hash === state.editorHash || ed.leaving) return; // rien à recharger : on garde la saisie en cours
    // La saisie est gardée en brouillon avant de changer d'écran
    ed.leaving = true;
    const kept = await ed.flush();
    ed.leaving = false;
    if (state.editor !== ed || location.hash === state.editorHash) return;
    if (kept) toast("Modifications gardées en brouillon : vous les retrouverez sur la page");
    else if (!confirm("Vos modifications n'ont pas pu être gardées. Quitter quand même ?")) {
      if (nav.going) { nav.stack.push(nav.going); nav.going = null; }
      nav.from = null;
      history.replaceState(null, "", lastHash); return;
    }
  }
  const n = ++state.routeNo;
  if (state.editor) { state.editor.cleanup(); state.editor = null; }
  lastHash = location.hash;
  state.cleanup && state.cleanup(); state.cleanup = null; state.goInner = null;
  $("#hl-bar")?.remove(); if (!/^#\/page\/\d+$/.test(location.hash)) state.hl = null;
  const [path, qs] = location.hash.replace(/^#/, "").split("?");
  const params = new URLSearchParams(qs || "");
  const parts = path.split("/").filter(Boolean);
  if (parts[0] !== "page") state.pageId = null;
  pushNav(); nav.label = "";
  try {
    if (parts[0] === "page" && parts[2] === "edit" && canEdit()) await viewEdit(+parts[1]);
    else if (parts[0] === "page") await viewPage(+parts[1]);
    else if (parts[0] === "space") await viewSpace(+parts[1]);
    else if (parts[0] === "corbeille") { markPage(null); await viewTrash(); }
    else if (parts[0] === "templates") await viewTemplates();
    else if (parts[0] === "modele") { setNav(""); showSidebar(false, true); setLabel("Template d'export"); state.cleanup = await renderTemplateEditor(main, current); }
    else if (parts[0] === "import") await viewImport(parts[1]);
    else if (parts[0] === "db" && parts[1]) { setNav("db"); showSidebar(false, true); setLabel("Schéma de la base"); state.cleanup = await renderSchema(main, +parts[1], params, current); }
    else if (parts[0] === "db") { setNav("db"); showSidebar(false); setLabel("Bases de données"); await renderDbList(main, current); }
    else { markPage(null); await viewHome(); }
  } catch (e) {
    if (e === LEFT || n !== state.routeNo) return;
    console.error(e); main.innerHTML = `<div class="wrap"><h2>Erreur</h2><p>${esc(e.message)}</p></div>`;
  }
  if (n === state.routeNo) renderBack();
}
window.addEventListener("hashchange", route);
// Filet de sécurité : une action refusée par le serveur est toujours signalée
window.addEventListener("unhandledrejection", (e) => { if (e.reason === LEFT) e.preventDefault(); else if (e.reason?.message) toast(e.reason.message, true); });
window.addEventListener("beforeunload", (e) => { if (state.editor?.unsent()) { state.editor.flush(); e.preventDefault(); e.returnValue = ""; } });

// Ancienne version : « Documentation » pouvait pointer sur un template ou une page supprimée
async function checkLastDoc() {
  const m = /^#\/page\/(\d+)$/.exec(localStorage.getItem("lastDoc") || "");
  if (!m) return;
  const p = await api(`/api/pages/${m[1]}`).catch(() => null);
  if (!p || p.is_template) docLink("");
}
addEventListener("silverdoc:connecte", () => { renderUser(); renderBrand(); if (!state.spaces.length) return; loadTree(); if (!state.editor) route(); });
(async () => { await start(); renderUser(); renderBrand(); await loadSpaces(); state.ready = loadTree(); await route(); checkLastDoc(); askUser(); setUpdateBadge(localStorage.getItem("updAvail") === "1"); autoCheckUpdate(); watchBackup(); })();
