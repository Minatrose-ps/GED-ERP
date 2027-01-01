// Comptes (facultatifs) : connexion, mot de passe, gestion par l'administrateur.
import { $, $$, api, confirmBox, esc, frDate, h, modal, part, popMenu, setCurrentUser, toast } from "./util.js";

const ROLES = { lecteur: ["Lecteur", "consulte et exporte"], editeur: ["Éditeur", "modifie la documentation"], admin: ["Administrateur", "gère aussi les comptes, les mises à jour et le nettoyage"] };
const roleOptions = (now) => Object.entries(ROLES).map(([k, [l]]) => `<option value="${k}" ${k === now ? "selected" : ""}>${l}</option>`).join("");

/** Compte connecté : { id, name, role }, ou null quand SilverDoc s'utilise sans comptes. */
export let account = null;
export const canEdit = () => !account || account.role !== "lecteur";
export const isAdmin = () => !account || account.role === "admin";

async function readSession() {
  const s = await api("/api/session");
  account = s.user;
  document.documentElement.classList.toggle("lecture", !canEdit());
  if (account) setCurrentUser(account.name);
  return s;
}

/** Au démarrage : demande de se connecter si des comptes existent. */
export async function start() {
  const s = await readSession();
  if (s.accounts && !s.user) await askLogin();
}

let asking = null;
function askLogin() {
  return (asking ??= new Promise((done) => {
    const el = h(`<div class="login-bg"><form class="login-box"><div class="login-ico">📘</div><h2>SilverDoc</h2><p>Connectez-vous pour ouvrir la documentation.</p>
      <label class="lbl" for="lg-n">Nom</label><input class="input" id="lg-n" autocomplete="username" required>
      <label class="lbl" for="lg-p">Mot de passe</label><input class="input" id="lg-p" type="password" autocomplete="current-password" required>
      <p class="login-err" role="alert"></p><button class="btn primary">Se connecter</button></form></div>`);
    document.body.appendChild(el);
    const name = $("#lg-n", el), pass = $("#lg-p", el), err = $(".login-err", el), go = $("button", el);
    name.value = localStorage.getItem("user") || "";
    (name.value ? pass : name).focus();
    $("form", el).onsubmit = async (e) => {
      e.preventDefault(); err.textContent = ""; go.disabled = true;
      try {
        await api("/api/session", { method: "POST", json: { name: name.value, password: pass.value } });
        await readSession();
        el.remove(); asking = null; done();
        dispatchEvent(new Event("silverdoc:connecte"));
      } catch (x) { err.textContent = x.message; pass.select(); }
      go.disabled = false;
    };
  }));
}
// Session expirée en cours de route : la saisie en cours reste à l'écran sous la fenêtre de connexion
addEventListener("silverdoc:connexion", () => askLogin());

/** Menu du nom d'utilisateur quand on est connecté. */
export function accountMenu(anchor) {
  popMenu(anchor, [
    { label: "🔑 Changer mon mot de passe", run: passwordDialog },
    ...(isAdmin() ? [{ label: "👥 Comptes", run: () => accountsDialog() }] : []),
    "-", { label: "Se déconnecter", run: async () => { await api("/api/session", { method: "DELETE" }); location.reload(); } },
  ]);
}

function passwordDialog() {
  const m = modal({ title: "Changer mon mot de passe", body: `<label class="lbl">Mot de passe actuel</label><input class="input" type="password" data-o autocomplete="current-password"><label class="lbl">Nouveau mot de passe <small>(8 caractères au moins)</small></label><input class="input" type="password" data-n autocomplete="new-password"><label class="lbl">Encore une fois</label><input class="input" type="password" data-n2 autocomplete="new-password">`, footer: `<button class="btn primary" data-ok>Changer</button>` });
  const val = (k) => $(`[data-${k}]`, m.el).value;
  $("[data-ok]", m.el).onclick = async () => {
    if (val("n") !== val("n2")) return toast("Les deux nouveaux mots de passe sont différents", true);
    await api("/api/session", { method: "PUT", json: { old: val("o"), new: val("n") } });
    m.close(); toast("Mot de passe changé");
  };
}

export async function accountsDialog(back) {
  const list = await api("/api/accounts");
  const first = !list.length;
  const m = modal({
    title: "Comptes et mots de passe", wide: true, back,
    body: `${first ? part("info", "#0e7490", "À quoi servent les comptes", "Facultatifs : utiles à plusieurs.", `<p class="sp-txt">SilverDoc s'ouvre aujourd'hui sans mot de passe, uniquement sur ce poste. Les comptes servent quand <b>plusieurs personnes</b> utilisent la même documentation : chacun se connecte, et l'historique porte le bon nom.</p><p class="sp-txt">Dès que vous créez le premier compte (administrateur), il faut se connecter pour ouvrir SilverDoc.</p>`)
      : part("groupe", "#00863d", "Comptes existants", `${list.length} compte(s)`, `<div class="acc-list">${list.map((u) => `<div class="folder-row acc" data-u="${u.id}"><span class="avatar">${esc(u.name[0].toUpperCase())}</span><span class="tr-main"><b>${esc(u.name)}${account?.id === u.id ? " (vous)" : ""}</b><small>${u.active ? (u.last_login ? `dernière connexion le ${esc(frDate(u.last_login))}` : "jamais connecté") : "compte coupé"}</small></span>
        <select class="input" data-role aria-label="Rôle de ${esc(u.name)}">${roleOptions(u.role)}</select><button class="btn sm" data-more aria-label="Actions sur ${esc(u.name)}">⋯</button></div>`).join("")}</div>`)}
      ${part("utilisateur", "#2563eb", first ? "Votre compte administrateur" : "Nouveau compte", first ? "Le premier compte gère les autres." : "Donnez ensuite son mot de passe à la personne.", `<div class="row" style="flex-wrap:wrap"><input class="input grow" data-n placeholder="Nom (ex. Marie D.)" autocomplete="off"><input class="input grow" type="password" data-p placeholder="Mot de passe, 8 caractères au moins" autocomplete="new-password">
        ${first ? "" : `<select class="input" data-r style="width:auto">${roleOptions("editeur")}</select>`}<button class="btn primary" data-add>Créer</button></div>`)}
      ${part("droits", "#7c3aed", "Les trois rôles", "Ce que chacun peut faire.", `<ul class="acc-help">${Object.values(ROLES).map(([l, d]) => `<li><b>${l}</b> : ${d}.</li>`).join("")}</ul>`)}`,
    footer: first ? "" : `<button class="btn ghost danger" data-off>Revenir sans comptes</button><span class="grow"></span><button class="btn" data-close>Fermer</button>`,
  });
  const again = () => { m.close(); accountsDialog(back); };
  if (first) $("[data-n]", m.el).value = localStorage.getItem("user") || "";
  $("[data-add]", m.el).onclick = async () => {
    const r = await api("/api/accounts", { method: "POST", json: { name: $("[data-n]", m.el).value, password: $("[data-p]", m.el).value, role: $("[data-r]", m.el)?.value } });
    if (r.first) { m.close(); await readSession(); dispatchEvent(new Event("silverdoc:connecte")); toast("Compte administrateur créé : vous êtes connecté"); return accountsDialog(back); }
    toast("Compte créé : donnez-lui son mot de passe, il pourra le changer"); again();
  };
  $$("[data-u]", m.el).forEach((row) => {
    const u = list.find((x) => x.id === +row.dataset.u), put = (json) => api(`/api/accounts/${u.id}`, { method: "PUT", json });
    const role = $("[data-role]", row);
    role.onchange = async () => { try { await put({ role: role.value }); toast(`${u.name} : ${ROLES[role.value][0].toLowerCase()}`); } catch (e) { role.value = u.role; toast(e.message, true); } };
    $("[data-more]", row).onclick = (e) => popMenu(e.currentTarget, [
      { label: "🔑 Nouveau mot de passe", run: () => {
        const d = modal({ title: `Nouveau mot de passe de ${u.name}`, body: `<input class="input" type="password" data-p placeholder="8 caractères au moins" autocomplete="new-password">`, footer: `<button class="btn primary" data-ok>Enregistrer</button>` });
        $("[data-ok]", d.el).onclick = async () => { await put({ password: $("[data-p]", d.el).value }); d.close(); toast("Mot de passe remplacé"); if (account?.id === u.id) location.reload(); };
      } },
      { label: u.active ? "Couper le compte" : "Rétablir le compte", run: async () => { await put({ active: !u.active }); again(); } },
      "-", { label: "🗑 Supprimer le compte", danger: true, run: async () => { if (await confirmBox(`Supprimer le compte de ${u.name} ? Son nom reste dans l'historique des pages.`, "Supprimer")) { await api(`/api/accounts/${u.id}`, { method: "DELETE" }); again(); } } },
    ]);
  });
  const off = $("[data-off]", m.el);
  if (off) off.onclick = async () => {
    if (!(await confirmBox("Supprimer tous les comptes ? SilverDoc s'ouvrira de nouveau sans mot de passe, et seulement sur le poste où il est installé.", "Supprimer les comptes"))) return;
    await api("/api/accounts", { method: "DELETE" }); location.reload();
  };
  const close = $("[data-close]", m.el); if (close) close.onclick = m.close;
}
