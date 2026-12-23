// Utilisateur, logo et réglages.
import { m365Dialog } from "./m365.js";
import { $, $$, api, currentUser, esc, modal, setCurrentUser, toast, uploadImage } from "./util.js";
import { openFrom } from "./etat.js";
import { appTheme, applyMenuPrefs, applyTheme, menuPrefs, resetSideWidth } from "./theme.js";
import { renderTree } from "./arbre.js";
import { account, accountMenu, accountsDialog, isAdmin } from "./comptes.js";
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

/** `draft` : logo choisi mais pas encore enregistré, gardé quand on revient d'une fenêtre des réglages. */
export async function settingsDialog(draft) {
  const { conf } = await api("/api/settings/cartouche");
  const tplName = (await api("/api/settings/template").catch(() => null))?.template?.name || "Cahier des charges";
  let logoId = draft === undefined ? conf.logo_id || null : draft;
  const back = { label: "Réglages", run: () => settingsDialog(logoId) };
  const m = modal({
    title: "Réglages", wide: true,
    body: `<label class="lbl" style="margin-top:0">Thème de l'application</label>
      <div class="app-th-row">
        <button type="button" class="app-th" data-th="verre"><span class="ath-mini ath-verre"><i></i><b></b><em></em></span><b>Verre lumineux</b><small>Le thème d'origine : transparence et couleurs vives</small></button>
        <button type="button" class="app-th" data-th="doux"><span class="ath-mini ath-doux"><i></i><b></b><em></em></span><b>Doux</b><small>Blanc cassé en relief, arborescence repliable, mode nuit</small></button>
        <label class="app-th-nuit"><input type="checkbox" data-nuit> Mode nuit <small>(thème Doux)</small></label>
      </div>
      <p class="app-th-note">Propre à ce poste, appliqué tout de suite.</p>
      <div class="set-grid">
        <div><label class="lbl">Template des exports Word et PDF</label>
          <p style="margin:0 0 10px;color:var(--muted)">Un seul modèle, « ${esc(tplName)} » (renommable dans l'éditeur) : couverture, historique, sommaire, cartouche processus et pied de page. Couleurs, logos, textes et position de chaque élément se règlent dans l'éditeur, avec aperçu.</p>
          <button class="btn primary" data-tpl>🎨 Ouvrir l'éditeur du template</button></div>
        <div><label class="lbl">Logo de l'application (barre du haut)</label><label class="logo-box" data-logo-wrap title="Cliquez pour choisir ou changer le logo"><span data-logo></span><input type="file" accept="image/png,image/jpeg" data-lf hidden></label>
          <div class="row" style="margin-top:6px"><button class="btn sm" data-lch>📁 Changer le logo</button><button class="btn sm ghost danger" data-lrm>Retirer le logo</button></div></div>
      </div>
      <label class="lbl">Entretien</label><div class="set-tools"><button class="btn" data-menu>🧭 Menu</button><button class="btn" data-upd>🔄 Mises à jour</button><button class="btn" data-clean>🧹 Nettoyage de la base</button><button class="btn" data-trash>🗑 Corbeille</button>${isAdmin() ? `<button class="btn" data-bak>☁ Sauvegarde OneDrive</button><button class="btn" data-acc>👥 Comptes</button><button class="btn" data-m365>☁ Microsoft 365</button>` : ""}</div>`,
    footer: `<span class="grow"></span><button class="btn primary" data-ok>Enregistrer</button>`,
  });
  const renderLogo = () => { $("[data-logo]", m.el).innerHTML = logoId ? `<img src="/api/images/${logoId}" alt=""><small class="logo-hint">Cliquer pour changer</small>` : `<span class="empty-hint">＋ Cliquez pour ajouter un logo (PNG ou JPEG)</span>`; $("[data-lrm]", m.el).disabled = !logoId; };
  $("[data-lch]", m.el).onclick = () => $("[data-lf]", m.el).click();
  $("[data-lf]", m.el).onchange = async (e) => {
    const f = e.target.files[0]; if (!f) return;
    try { logoId = (await uploadImage(f)).id; renderLogo(); } catch (err) { toast(err.message, true); }
  };
  $("[data-lrm]", m.el).onclick = () => { logoId = null; renderLogo(); };
  $("[data-ok]", m.el).onclick = async () => { const c = { ...conf, logo_id: logoId }; await api("/api/settings/cartouche", { method: "PUT", json: c }); m.close(); renderBrand(c); toast("Réglages enregistrés"); };
  $("[data-tpl]", m.el).onclick = () => { m.close(); openFrom("#/modele", back); };
  $("[data-upd]", m.el).onclick = () => { m.close(); updateDialog(back); };
  const bak = $("[data-bak]", m.el); if (bak) bak.onclick = () => { m.close(); backupDialog(back); };
  const acc = $("[data-acc]", m.el); if (acc) acc.onclick = () => { m.close(); accountsDialog(back); };
  const ms = $("[data-m365]", m.el); if (ms) ms.onclick = () => { m.close(); m365Dialog(back); };
  $("[data-clean]", m.el).onclick = () => { m.close(); cleanupDialog(back); };
  $("[data-trash]", m.el).onclick = () => { m.close(); openFrom("#/corbeille", back); };
  $("[data-menu]", m.el).onclick = () => { m.close(); menuDialog(back); };
  renderLogo();
  const renderTh = () => {
    $$("[data-th]", m.el).forEach((b) => b.classList.toggle("on", b.dataset.th === appTheme()));
    const n = $("[data-nuit]", m.el); n.checked = localStorage.getItem("nuit") === "1"; n.disabled = appTheme() !== "doux";
  };
  $$("[data-th]", m.el).forEach((b) => (b.onclick = () => { localStorage.setItem("theme", b.dataset.th); applyTheme(); renderTh(); }));
  $("[data-nuit]", m.el).onchange = (e) => { localStorage.setItem("nuit", e.target.checked ? "1" : "0"); applyTheme(); };
  renderTh();
}
$("#settings").onclick = () => settingsDialog();

function menuDialog(back) {
  const m0 = menuPrefs();
  const opt = (k, v, label) => `<label class="mp-opt"><input type="radio" name="${k}" value="${v}" ${String(m0[k]) === v ? "checked" : ""}> ${label}</label>`;
  const chk = (k, label) => `<label class="mp-opt"><input type="checkbox" data-k="${k}" ${m0[k] ? "checked" : ""}> ${label}</label>`;
  const m = modal({
    title: "Menu de la documentation", back,
    body: `<p style="margin-top:0;color:var(--muted)">Ces réglages sont propres à ce poste et s'appliquent tout de suite.</p>
      <label class="lbl">Nom du programme (code)</label><div class="mp-row">${opt("code", "below", "En petit sous le titre")}${opt("code", "side", "À droite du titre")}${opt("code", "hide", "Masqué")}</div>
      <label class="lbl">Titres longs</label><div class="mp-row">${opt("wrap", "false", "Coupés avec « … »")}${opt("wrap", "true", "Sur plusieurs lignes")}</div>
      <label class="lbl">Taille du texte</label><div class="mp-row">${opt("size", "compact", "Compacte")}${opt("size", "normal", "Normale")}${opt("size", "large", "Grande")}</div>
      <label class="lbl">Affichage</label><div class="mp-row">${chk("dot", "Pastille de couleur du type de page")}${chk("add", "Bouton « + » de sous-page au survol")}</div>
      <label class="lbl">Largeur du menu</label><div class="mp-row"><span style="color:var(--muted);font-size:13px">Glissez le bord droit du menu pour l'élargir ou le rétrécir.</span><button class="btn sm" data-w>Largeur d'origine</button></div>`,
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
