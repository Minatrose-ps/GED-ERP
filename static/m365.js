// Liaison Microsoft 365 (facultative) : un espace projet relié directement à son dossier Teams.
import { $, $$, api, confirmBox, esc, modal, part, toast } from "./util.js";

const plural = (n, one, many) => `${n} ${n > 1 ? many : one}`;
function statusText(s) {
  if (!s) return "En attente du prochain passage";
  const at = new Date(s.at * 1000).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });
  if (s.error) return `⚠️ ${esc(s.error)} (${at})`;
  const done = [
    s.down && plural(s.down, "fichier reçu", "fichiers reçus"), s.up && plural(s.up, "fichier envoyé", "fichiers envoyés"),
    s.moved && plural(s.moved, "renommage suivi", "renommages suivis"),
    s.conflicts && plural(s.conflicts, "fichier gardé en double, car modifié des deux côtés", "fichiers gardés en double, car modifiés des deux côtés"),
    s.set_aside && plural(s.set_aside, "fichier supprimé dans Teams, mis de côté", "fichiers supprimés dans Teams, mis de côté"),
    s.waiting && plural(s.waiting, "fichier ouvert ou occupé, au prochain passage", "fichiers ouverts ou occupés, au prochain passage"),
  ].filter(Boolean);
  return `✅ À jour à ${at}${done.length ? ` : ${done.join(", ")}` : ""}`;
}

export async function m365Dialog(back) {
  const s = await api("/api/m365");
  const ready = s.client_id && s.tenant;
  const linked = s.spaces.filter((x) => x.linked), free = s.spaces.filter((x) => !x.linked && x.projet);
  const m = modal({
    title: "Liaison Microsoft 365", wide: true, back,
    body: `<p class="sp-txt">Relie un espace projet à son dossier Teams <b>sans passer par OneDrive</b> sur ce poste. Si vos équipes Teams sont déjà synchronisées par OneDrive, vous n'en avez pas besoin.</p>
      ${part("cle", "#f6610e", `1. Application Microsoft ${ready ? `<span class="sp-pill ok">enregistrée</span>` : `<span class="sp-pill">à renseigner</span>`}`, "Deux identifiants donnés par le service informatique.", `<details class="sp-more" ${ready ? "" : "open"}><summary>Identifiants</summary>
        <p>Le service informatique doit inscrire SilverDoc dans Microsoft Entra : application <b>cliente publique</b> (flux d'appareil autorisé), autorisation déléguée <span class="mono">Files.ReadWrite.All</span>. Il vous donne alors ces deux identifiants.</p>
        <div class="row" style="flex-wrap:wrap"><input class="input grow mono" data-c placeholder="ID d'application (client)" aria-label="ID d'application" value="${esc(s.client_id)}"><input class="input grow mono" data-t placeholder="ID de locataire" aria-label="ID de locataire" value="${esc(s.tenant)}"><button class="btn" data-conf>Enregistrer</button></div></details>`)}
      ${part("utilisateur", "#2563eb", "2. Votre compte", "Connexion avec un code, sans mot de passe dans SilverDoc.", `<div data-login aria-live="polite"></div>`)}
      ${s.signed_in ? part("groupe", "#00863d", "3. Espaces reliés", "Chaque espace suit son dossier Teams.", `
        <div class="acc-list">${linked.map((x) => `<div class="folder-row acc" data-s="${x.id}"><span class="tr-main"><b>${esc(x.name)}</b><small>Teams : ${esc(x.folder || "")}</small><small data-st>${statusText(x.status)}</small></span><button class="btn sm" data-sync>Synchroniser</button><button class="btn sm ghost danger" data-un>Délier</button></div>`).join("") || `<small style="color:var(--muted)">Aucun espace relié pour l'instant.</small>`}</div>
        ${free.length ? `<div class="row" style="flex-wrap:wrap"><select class="input" data-sp style="width:auto" aria-label="Espace à relier">${free.map((x) => `<option value="${x.id}">${esc(x.name)}</option>`).join("")}</select><input class="input grow" data-url placeholder="Lien du dossier : Teams, onglet Fichiers, ⋯, Copier le lien" aria-label="Lien du dossier Teams"><button class="btn primary" data-link>Relier</button></div>` : `<small style="color:var(--muted)">Pour en relier un autre, créez d'abord un espace de type projet.</small>`}
        <ul class="acc-help"><li>Synchronisation toutes les deux minutes, tant que SilverDoc est ouvert.</li><li>SilverDoc ne supprime jamais rien dans Teams : un fichier supprimé seulement ici revient.</li><li>Un fichier modifié des deux côtés est gardé en double.</li></ul>`) : ""}`,
    footer: `<span class="grow"></span><button class="btn" data-close>Fermer</button>`,
  });
  const again = () => { m.close(); m365Dialog(back); };
  /** Le bouton est bloqué pendant l'opération, qui peut durer pour un gros dossier. */
  const busy = (b, label, run) => { b.onclick = async () => { const t = b.textContent; b.disabled = true; b.textContent = label; try { await run(); } catch (e) { toast(e.message, true); } b.disabled = false; b.textContent = t; }; };
  $("[data-close]", m.el).onclick = m.close;
  busy($("[data-conf]", m.el), "…", async () => { await api("/api/m365", { method: "PUT", json: { client_id: $("[data-c]", m.el).value, tenant: $("[data-t]", m.el).value } }); toast("Identifiants enregistrés"); again(); });

  const box = $("[data-login]", m.el);
  const showLogin = (l) => {
    if (s.signed_in) {
      box.innerHTML = `✅ Connecté à Microsoft 365 <button class="btn sm ghost" data-out>Se déconnecter</button>`;
      $("[data-out]", box).onclick = async () => { if (await confirmBox("Se déconnecter de Microsoft 365 ? Les fichiers restent sur ce poste et dans Teams, mais ne sont plus synchronisés.", "Se déconnecter")) { await api("/api/m365/login", { method: "DELETE" }); again(); } };
    } else if (l.pending) {
      box.innerHTML = `<p style="margin-top:0">Ouvrez <a href="${esc(l.url)}" target="_blank" rel="noopener">${esc(l.url)}</a> et saisissez ce code :</p><p class="m365-code mono">${esc(l.code)}</p><small style="color:var(--muted)">En attente de votre connexion… SilverDoc ne voit jamais votre mot de passe.</small>`;
    } else {
      box.innerHTML = `${l.error ? `<p class="login-err" role="alert">${esc(l.error)}</p>` : ""}<button class="btn primary" data-in ${ready ? "" : "disabled"}>Se connecter à Microsoft 365</button>`;
      busy($("[data-in]", box), "Demande du code…", async () => { showLogin({ ...(await api("/api/m365/login", { method: "POST" })), pending: true }); wait(); });
    }
  };
  const wait = async () => {
    while (m.el.isConnected) {
      await new Promise((r) => setTimeout(r, 2000));
      if (!m.el.isConnected) return;
      const now = await api("/api/m365").catch(() => null);
      if (now?.signed_in) { toast("Connecté à Microsoft 365"); return again(); }
      if (now && !now.login.pending) return showLogin(now.login);
    }
  };
  showLogin(s.login);
  if (s.login.pending && !s.signed_in) wait();

  const refresh = () => dispatchEvent(new HashChangeEvent("hashchange"));
  const link = $("[data-link]", m.el);
  if (link) busy(link, "Première copie…", async () => {
    const r = await api(`/api/m365/spaces/${$("[data-sp]", m.el).value}`, { method: "POST", json: { url: $("[data-url]", m.el).value } });
    r.error ? toast(r.error, true) : toast("Espace relié à Teams"); again(); refresh();
  });
  $$("[data-s]", m.el).forEach((row) => {
    const url = `/api/m365/spaces/${row.dataset.s}`;
    busy($("[data-sync]", row), "En cours…", async () => { $("[data-st]", row).innerHTML = statusText(await api(`${url}/sync`, { method: "POST" })); refresh(); });
    $("[data-un]", row).onclick = async () => { if (await confirmBox("Arrêter la synchronisation de cet espace ? Les fichiers restent dans Teams et sur ce poste.", "Délier")) { await api(url, { method: "DELETE" }); again(); } };
  });
}
