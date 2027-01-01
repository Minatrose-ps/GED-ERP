// Utilisateur, logo et réglages.
import { m365Dialog } from "./m365.js";
import { $, $$, api, currentUser, esc, modal, part, setCurrentUser, toast, uploadImage } from "./util.js";
import { openFrom } from "./etat.js";
import { appTheme, applyMenuPrefs, applyTheme, menuPrefs, resetSideWidth } from "./theme.js";
import { renderTree } from "./arbre.js";
import { account, accountMenu, accountsDialog, canEdit, isAdmin } from "./comptes.js";
import { trashDialog } from "./corbeille.js";
import { cleanupDialog } from "./nettoyage.js";
import { updateDialog } from "./maj.js";
import { backupDialog } from "./sauvegarde.js";

// ---------- Utilisateur et réglages ----------
export async function askUser(force = false) {
  if (account) return force ? accountMenu($("#user-chip")) : undefined; // le nom vient du compte
  if (currentUser() && !force) return;
  return new Promise((res) => {
    const m = modal({ title: "Qui êtes-vous ?", body: `<p style="margin-top:0">Votre nom apparaît dans l'historique des pages et dans les cartouches d'export (« modifié par… »). Il est mémorisé sur ce poste.</p><label class="lbl">Nom</label><input class="input" data-n value="${esc(currentUser())}" placeholder="ex. Nicolas P.">`, footer: `<button class="btn primary" data-ok>Valider</button>`, onClose: res });
    const inp = $("[data-n]", m.el); setTimeout(() => inp.focus(), 50);
    const ok = () => { if (!inp.value.trim()) return toast("Saisissez votre nom", true); setCurrentUser(inp.value); renderUser(); m.close(); };
    $("[data-ok]", m.el).onclick = ok;
    inp.onkeydown = (e) => { if (e.key === "Enter") ok(); };
  });
}
export function renderUser() { $("#user-chip").innerHTML = `<span class="avatar">${esc((currentUser() || "?").slice(0, 1).toUpperCase())}</span><span class="name">${esc(currentUser() || "Anonyme")}</span>`; }
$("#user-chip").onclick = () => askUser(true);

/** Logo de la société dans la barre du haut (réglage du cartouche). */
export async function renderBrand(conf) {
  conf = conf || (await api("/api/settings/cartouche").catch(() => null))?.conf;
  const logo = $("#brand");
  logo.innerHTML = conf?.logo_id ? `<img src="/api/images/${conf.logo_id}" alt=""><span>SilverDoc</span>` : `📘 <span>SilverDoc</span>`;
}

const TABS = [
  ["apparence", "Apparence", appearanceDialog], ["export", "Template Word et PDF", templateDialog], ["menu", "Menu", menuDialog],
  ["upd", "Mises à jour", updateDialog], ["clean", "Nettoyage de la base", cleanupDialog, canEdit], ["trash", "Corbeille", trashDialog, canEdit],
  ["bak", "Sauvegarde OneDrive", backupDialog, isAdmin], ["acc", "Comptes", accountsDialog, isAdmin], ["m365", "Microsoft 365", m365Dialog, isAdmin],
];
/** Réglages : une fenêtre, un onglet par sujet. */
export function settingsDialog(on = "apparence") {
  const list = TABS.filter((t) => !t[3] || t[3]()).map(([id, l]) => [id, l, id === "upd" && localStorage.getItem("updAvail") === "1"]);
  return TABS.find((t) => t[0] === on)[2]({ label: "Réglages", run: () => settingsDialog(on), tabs: { list, on, go: settingsDialog } });
}
$("#settings").onclick = () => settingsDialog();

async function appearanceDialog(back) {
  const { conf } = await api("/api/settings/cartouche");
  const m = modal({
    title: "Apparence", back,
    body: `${part("ecran", "#2563eb", "Thème de l'application", "Propre à ce poste, appliqué tout de suite.", `<div class="app-th-row">
        <button type="button" class="app-th" data-th="verre"><span class="ath-mini ath-verre"><i></i><b></b><em></em></span><b>Verre lumineux</b><small>Le thème d'origine : transparence et couleurs vives</small></button>
        <button type="button" class="app-th" data-th="doux"><span class="ath-mini ath-doux"><i></i><b></b><em></em></span><b>Doux</b><small>Blanc cassé en relief, arborescence repliable, mode nuit</small></button>
        <label class="app-th-nuit"><input type="checkbox" data-nuit> Mode nuit <small>(thème Doux)</small></label>
      </div>`)}
      ${part("etoile", "#f6610e", "Logo", "Affiché dans la barre du haut, à la place du livre.", `<label class="logo-box" data-logo-wrap title="Cliquez pour choisir ou changer le logo"><span data-logo></span><input type="file" accept="image/png,image/jpeg" data-lf hidden></label>
      <div class="row" style="margin-top:6px"><button class="btn sm" data-lch>📁 Changer le logo</button><button class="btn sm ghost danger" data-lrm>Retirer le logo</button></div>`)}`,
  });
  const renderLogo = () => { $("[data-logo]", m.el).innerHTML = conf.logo_id ? `<img src="/api/images/${conf.logo_id}" alt=""><small class="logo-hint">Cliquer pour changer</small>` : `<span class="empty-hint">＋ Cliquez pour ajouter un logo (PNG ou JPEG)</span>`; $("[data-lrm]", m.el).disabled = !conf.logo_id; };
  const setLogo = async (id) => { await api("/api/settings/cartouche", { method: "PUT", json: { ...conf, logo_id: id } }); conf.logo_id = id; renderLogo(); renderBrand(conf); toast(id ? "Logo enregistré" : "Logo retiré"); };
  $("[data-lch]", m.el).onclick = () => $("[data-lf]", m.el).click();
  $("[data-lf]", m.el).onchange = async (e) => {
    const f = e.target.files[0]; if (!f) return;
    try { await setLogo((await uploadImage(f)).id); } catch (err) { toast(err.message, true); }
    e.target.value = "";
  };
  $("[data-lrm]", m.el).onclick = () => setLogo(null);
  renderLogo();
  const renderTh = () => {
    $$("[data-th]", m.el).forEach((b) => b.classList.toggle("on", b.dataset.th === appTheme()));
    const n = $("[data-nuit]", m.el); n.checked = localStorage.getItem("nuit") === "1"; n.disabled = appTheme() !== "doux";
  };
  $$("[data-th]", m.el).forEach((b) => (b.onclick = () => { localStorage.setItem("theme", b.dataset.th); applyTheme(); renderTh(); }));
  $("[data-nuit]", m.el).onchange = (e) => { localStorage.setItem("nuit", e.target.checked ? "1" : "0"); applyTheme(); };
  renderTh();
}

async function templateDialog(back) {
  const name = (await api("/api/settings/template").catch(() => null))?.template?.name || "Cahier des charges";
  const m = modal({
    title: "Template Word et PDF", back,
    body: `${part("fichier", "#2563eb", `Modèle « ${esc(name)} »`, "Le même pour tous les exports. Son nom se change dans l'éditeur.", `<ul class="set-list"><li><b>Couverture</b> et classification</li><li><b>Historique</b> des versions</li><li><b>Sommaire</b></li><li><b>Cartouche d'en-tête</b> et pied de page</li></ul>`)}
      ${part("engrenage", "#7c3aed", "Personnaliser", "Couleurs, logos, textes et position de chaque élément, avec aperçu.", `<button class="btn primary" data-tpl>🎨 Ouvrir l'éditeur du template</button>`)}`,
  });
  $("[data-tpl]", m.el).onclick = () => { m.close(); openFrom("#/modele", back); };
}

function menuDialog(back) {
  const m0 = menuPrefs();
  const opt = (k, v, label) => `<label class="mp-opt"><input type="radio" name="${k}" value="${v}" ${String(m0[k]) === v ? "checked" : ""}> ${label}</label>`;
  const chk = (k, label) => `<label class="mp-opt"><input type="checkbox" data-k="${k}" ${m0[k] ? "checked" : ""}> ${label}</label>`;
  const m = modal({
    title: "Menu de la documentation", back,
    body: `${part("etiquette", "#2563eb", "Titres", "Propre à ce poste, appliqué tout de suite.", `<label class="lbl">Nom du programme (code)</label><div class="mp-row">${opt("code", "below", "En petit sous le titre")}${opt("code", "side", "À droite du titre")}${opt("code", "hide", "Masqué")}</div>
      <label class="lbl">Titres longs</label><div class="mp-row">${opt("wrap", "false", "Coupés avec « … »")}${opt("wrap", "true", "Sur plusieurs lignes")}</div>`)}
      ${part("menu", "#7c3aed", "Présentation", "Taille du texte et repères de chaque ligne.", `<label class="lbl">Taille du texte</label><div class="mp-row">${opt("size", "compact", "Compacte")}${opt("size", "normal", "Normale")}${opt("size", "large", "Grande")}</div>
      <label class="lbl">Repères</label><div class="mp-row">${chk("dot", "Pastille de couleur du type de page")}${chk("add", "Bouton « + » de sous-page au survol")}</div>`)}
      ${part("fenetre", "#0e7490", "Largeur", "Glissez le bord droit du menu pour l'élargir ou le rétrécir.", `<button class="btn sm" data-w>Largeur d'origine</button>`)}`,
    footer: `<button class="btn ghost" data-def>Valeurs par défaut</button><span class="grow"></span><button class="btn primary" data-ok>Fermer</button>`,
  });
  const save = () => {
    const v = { code: $("input[name=code]:checked", m.el).value, wrap: $("input[name=wrap]:checked", m.el).value === "true", size: $("input[name=size]:checked", m.el).value };
    $$("[data-k]", m.el).forEach((c) => (v[c.dataset.k] = c.checked));
    localStorage.setItem("menuPrefs", JSON.stringify(v)); applyMenuPrefs(); renderTree();
  };
  $$("input", m.el).forEach((i) => (i.onchange = save));
  $("[data-w]", m.el).onclick = resetSideWidth;
  $("[data-def]", m.el).onclick = () => { localStorage.setItem("menuPrefs", "{}"); resetSideWidth(); renderTree(); m.close(); menuDialog(back); };
  $("[data-ok]", m.el).onclick = () => m.close();
}
