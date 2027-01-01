// Sauvegarde de la base et de la configuration dans un dossier choisi (OneDrive).
import { api, esc, $, $$, toast, modal, part, confirmBox, openOnPc, pickFolder } from "./util.js";
import { isAdmin } from "./comptes.js";

// Préférences du poste gardées par le navigateur : tout sauf la navigation du moment.
const NOT_PREFS = /^(space|collapsed|lastDoc|lastExportDir|updCheck|updAvail|focus-.*|.*recent.*)$/i;
function localPrefs() {
  return Object.fromEntries(Object.keys(localStorage).filter((k) => !NOT_PREFS.test(k)).sort().map((k) => [k, localStorage.getItem(k)]));
}
let sentPrefs = "";
async function sendPrefs() {
  // Seulement depuis le poste où tourne SilverDoc : ce sont ses préférences qui sont sauvegardées
  if (!["127.0.0.1", "localhost"].includes(location.hostname)) return;
  const p = localPrefs(), txt = JSON.stringify(p);
  if (txt === sentPrefs) return;
  await api("/api/backup/prefs", { method: "PUT", json: p });
  sentPrefs = txt;
}

/** Date locale « 2026-12-22 10:05:00 » → « 22/12/2026 à 10:05 » */
const when = (d) => { const m = /^(\d+)-(\d+)-(\d+) (\d+:\d+)/.exec(d || ""); return m ? `${m[3]}/${m[2]}/${m[1]} à ${m[4]}` : d || "date inconnue"; };
const size = (n) => (n >= 1e6 ? `${(n / 1e6).toFixed(1).replace(".", ",")} Mo` : `${Math.max(1, Math.round(n / 1e3))} Ko`);

let lastError = null;
function showAlert(err) {
  $("#settings").classList.toggle("has-alert", !!err);
  if (err && err !== lastError) toast(`Sauvegarde OneDrive en échec : ${err} (⚙ Réglages › Sauvegarde OneDrive)`, true);
  lastError = err;
}

/** Suivi discret : transmet les préférences et signale une sauvegarde en échec. */
export function watchBackup() {
  const tick = async () => {
    if (!isAdmin()) return;
    try { await sendPrefs(); showAlert((await api("/api/backup")).erreur); } catch { /* programme arrêté : déjà signalé ailleurs */ }
  };
  tick(); setTimeout(tick, 30000); setInterval(tick, 120000);
}

export async function backupDialog(back) {
  let c = await api("/api/backup");
  const opts = (list, cur) => [...new Set([...list.map((x) => x[0]), cur])].sort((a, b) => a - b).map((v) => `<option value="${v}" ${v === cur ? "selected" : ""}>${esc(list.find((x) => x[0] === v)?.[1] || v)}</option>`).join("");
  const m = modal({
    title: "Sauvegarde OneDrive", wide: true, back,
    body: `${part("cloud", "#2563eb", "Dossier de sauvegarde", "Choisissez un dossier de votre OneDrive.", `<p class="sp-txt">SilverDoc dépose dans le dossier de votre choix une copie complète de la <b>base</b> (pages, images, schémas) et de la <b>configuration</b> (template, logos, thèmes, préférences). OneDrive l'envoie ensuite en ligne.</p>
      <div class="bak-dir"><input class="input mono" data-dir placeholder="ex. C:\\Users\\vous\\OneDrive - Société"><button class="btn" data-pick>📂 Choisir…</button><button class="btn primary" data-save>Utiliser ce dossier</button></div>
      <div class="bak-dir" data-od></div>
      <div class="upd-st" data-st></div>`)}
      ${part("horloge", "#7c3aed", "Fréquence", "Les copies se font toutes seules.", `<div class="bak-opts"><label>Sauvegarder après une modification : <select class="input" style="width:auto" data-min>${opts([[5, "toutes les 5 min au plus"], [15, "toutes les 15 min au plus"], [30, "toutes les 30 min au plus"], [60, "toutes les heures au plus"]], c.minutes)}</select></label>
        <label>Copies gardées : <select class="input" style="width:auto" data-keep>${opts([[10, "10 jours d'utilisation"], [30, "30 jours d'utilisation"], [90, "90 jours d'utilisation"]], c.garder)}</select></label></div>`)}
      ${part("archive", "#f6610e", "Restaurer une sauvegarde", "Remet la base dans l'état de la copie choisie.", `<div data-list></div>
      <p class="bak-note">La base de travail reste sur ce PC (<span class="mono">${esc(c.local)}</span>) : ouverte directement dans OneDrive, elle pourrait être abîmée par la synchronisation. Les comptes et les jetons de connexion (GitHub, Microsoft 365) ne sont pas copiés : une restauration garde ceux de ce PC.</p>`)}`,
    footer: `<button class="btn ghost danger" data-off>Arrêter la sauvegarde</button><button class="btn" data-open>Ouvrir le dossier</button><span class="grow"></span><button class="btn primary" data-now>Sauvegarder maintenant</button>`,
  });
  const q = (s) => $(s, m.el), dir = q("[data-dir]"), st = q("[data-st]");
  const show = (html, cls = "") => { st.className = `upd-st ${cls}`; st.innerHTML = html; };
  const render = () => {
    dir.value = c.dossier;
    q("[data-od]").innerHTML = c.dossier ? "" : c.onedrives.map((p) => `<button class="btn sm" data-p="${esc(p)}">☁ Utiliser ${esc(p)}</button>`).join("");
    $$("[data-p]", m.el).forEach((b) => (b.onclick = () => use(b.dataset.p)));
    for (const s of ["[data-off]", "[data-open]", "[data-now]"]) q(s).disabled = !c.dossier;
    if (!c.dossier) return show("Aucun dossier choisi : la base est seulement copiée sur ce PC, à chaque démarrage.", "warn");
    const place = `<br><small class="mono">${esc(c.destination)}</small>${c.dans_onedrive || c.erreur ? "" : "<br><small>Ce dossier n'est pas dans votre OneDrive personnel : vérifiez qu'il est bien synchronisé.</small>"}`;
    if (c.erreur) show(esc(c.erreur) + place, "warn");
    else if (c.derniere) show(`Dernière sauvegarde : <b>${esc(when(c.derniere.date))}</b> (${size(c.derniere.taille)})${place}`, "ok");
    else show(`Première sauvegarde à faire${place}`);
  };
  const list = async () => {
    const l = c.dossier ? await api("/api/backup/list") : [];
    q("[data-list]").innerHTML = l.length ? `<div class="bak-list">${l.map((b, i) => `<div class="bak-row"><div>${esc(when(b.date))}${b.actuelle ? ` <span class="ok-pill">dernière</span>` : ""}<br><small>${esc(b.poste)}${b.poste === c.poste ? " (ce PC)" : ""} · ${size(b.taille)}</small></div><button class="btn sm" data-r="${i}">Restaurer</button></div>`).join("")}</div>` : `<p class="bak-note" style="margin-top:0">Aucune sauvegarde pour l'instant.</p>`;
    $$("[data-r]", m.el).forEach((b) => (b.onclick = () => restore(l[+b.dataset.r])));
    return l;
  };
  const refresh = async () => { c = await api("/api/backup"); render(); showAlert(c.erreur); return list(); };
  const put = async (json) => { c = await api("/api/backup", { method: "PUT", json }); };
  const now = async () => {
    q("[data-now]").disabled = true; show("Sauvegarde en cours…");
    try {
      await sendPrefs();
      const r = await api("/api/backup/now", { method: "POST" });
      toast(r.fait ? "Base et configuration sauvegardées" : "La sauvegarde est déjà à jour");
    } catch (e) { toast(e.message, true); }
    await refresh();
  };
  const use = async (path) => {
    try { await put({ dossier: path }); } catch (e) { return toast(e.message, true); }
    const found = (await api("/api/backup/list")).length;
    await now();
    if (found) toast(`Ce dossier contenait déjà ${found} sauvegarde(s) : vous pouvez en restaurer une.`);
  };
  const restore = async (b) => {
    if (!(await confirmBox(`Remplacer toute la base actuelle par la sauvegarde du ${when(b.date)} (${b.poste}) ? Ce qui a été saisi depuis disparaîtra de SilverDoc ; une copie de la base actuelle est gardée sur ce PC.`, "Restaurer"))) return;
    show("Restauration en cours…");
    try {
      const r = await api("/api/backup/restore", { method: "POST", json: { chemin: b.chemin } });
      for (const k of Object.keys(localStorage)) if (/^(space|collapsed|lastDoc|focus-.*|view-.*|.*recent.*)$/i.test(k)) localStorage.removeItem(k);
      for (const [k, v] of Object.entries(r.prefs || {})) localStorage.setItem(k, v);
      location.hash = "#/"; location.reload();
    } catch (e) { toast(e.message, true); render(); }
  };
  q("[data-pick]").onclick = async () => { const p = await pickFolder(dir.value || c.onedrives[0] || "", "Dossier où sauvegarder la base et la configuration"); if (p) use(p); };
  q("[data-save]").onclick = () => (dir.value.trim() ? use(dir.value) : toast("Indiquez un dossier", true));
  q("[data-min]").onchange = (e) => put({ minutes: +e.target.value }).catch((x) => toast(x.message, true));
  q("[data-keep]").onchange = (e) => put({ garder: +e.target.value }).catch((x) => toast(x.message, true));
  q("[data-now]").onclick = now;
  q("[data-open]").onclick = () => openOnPc({ path: c.destination });
  q("[data-off]").onclick = async () => { if (await confirmBox("Arrêter la sauvegarde ? Les copies déjà faites restent dans le dossier.", "Arrêter")) { await put({ dossier: "" }); await refresh(); } };
  render(); await list();
}
