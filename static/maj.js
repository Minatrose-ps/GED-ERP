// Vie de l'application (signe de vie, fermeture) et mises à jour.
import { $, api, confirmBox, esc, frDate, h, modal, part, toast } from "./util.js";
import { state } from "./etat.js";
import { settingsDialog } from "./reglages.js";

// ---------- Vie de l'application : signe de vie et fermeture ----------
let closedEl = null;
function showClosed(msg) {
  if (closedEl) return;
  closedEl = h(`<div class="app-closed"><div><div class="ac-ico">📘</div><h2>SilverDoc est fermé</h2><p>${esc(msg)}</p><p class="muted">Pour le rouvrir, lancez SilverDoc depuis ${navigator.platform.startsWith("Mac") ? "le Launchpad ou le dossier Applications" : "le menu Démarrer ou le bureau"}.</p></div></div>`);
  document.body.appendChild(closedEl);
}
let pingFails = 0, quitting = false;
const WIN_ID = Math.random().toString(36).slice(2);
addEventListener("pagehide", () => navigator.sendBeacon("/api/bye", JSON.stringify({ id: WIN_ID })));
async function heartbeat() {
  try {
    const r = await fetch("/api/ping", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ id: WIN_ID }) });
    if (!r.ok) throw new Error();
    pingFails = 0;
    if (closedEl && !quitting) { closedEl.remove(); closedEl = null; } // de nouveau joignable (redémarrage après mise à jour…)
  } catch {
    // Pas de réponse : on réessaie vite avant de conclure (réveil de l'ordinateur, réseau local lent…)
    if (++pingFails >= 4) showClosed("Le programme ne répond plus.");
    else setTimeout(heartbeat, 3000);
  }
}
heartbeat(); setInterval(heartbeat, 20000);
document.addEventListener("visibilitychange", () => document.visibilityState === "visible" && heartbeat());
addEventListener("focus", heartbeat);
$("#quit").onclick = async () => {
  if (!(await confirmBox("Quitter SilverDoc ? Vos modifications sont conservées, y compris les brouillons.", "Quitter"))) return;
  if (state.editor?.isDirty()) await state.editor.flush();
  quitting = true;
  try { await fetch("/api/quit", { method: "POST" }); } catch { /* déjà arrêté */ }
  showClosed("Vous pouvez fermer cette fenêtre.");
  setTimeout(() => window.close(), 300);
};

// ---------- Mises à jour ----------
const buildLabel = (v) => v ? `${v.version} · compilation ${v.build || "locale"}${v.sha ? ` (${v.sha})` : ""}` : "?";
export function setUpdateBadge(on) { $("#settings").classList.toggle("has-update", !!on); $("#settings").title = on ? "Une mise à jour de SilverDoc est disponible" : "Logo, thème, cartouche et mises à jour"; }
export async function autoCheckUpdate() {
  try {
    const c = await api("/api/update/config");
    if (!c.has_token || !c.current.platform) return;
    const last = +localStorage.getItem("updCheck") || 0;
    if (Date.now() - last < 6 * 3600e3 && localStorage.getItem("updAvail") !== "1") return;
    localStorage.setItem("updCheck", Date.now());
    const r = await api("/api/update/check");
    localStorage.setItem("updAvail", r.available ? "1" : "0");
    setUpdateBadge(r.available);
    if (r.available) toast("Une nouvelle version de SilverDoc est disponible : ⚙ Réglages › Mises à jour");
  } catch { /* hors ligne : on réessaiera */ }
}
export async function updateDialog(back) {
  const c = await api("/api/update/config");
  const m = modal({
    title: "Mises à jour de SilverDoc", back,
    body: `${part("ok", "#00863d", "Version installée", esc(buildLabel(c.current)), `<div data-st class="upd-st"></div>`)}
      ${part("sync", "#2563eb", "Comment se passe une mise à jour", "« Installer et redémarrer » fait tout, en une fois.", `<p class="sp-txt">SilverDoc récupère la dernière version publiée sur GitHub, fait une <b>sauvegarde de la base</b>, remplace le programme et redémarre. Vos données ne sont pas modifiées.</p>`)}
      ${part("cle", "#f6610e", "Connexion au dépôt GitHub", "Nécessaire pour recevoir les nouvelles versions.", `<details ${c.has_token ? "" : "open"} class="upd-conf"><summary>Dépôt et jeton ${c.has_token ? "<span class='ok-pill'>jeton enregistré</span>" : "<span class='warn-pill'>jeton à saisir</span>"}</summary>
        <label class="lbl">Dépôt</label><input class="input" data-repo value="${esc(c.repo)}">
        <label class="lbl">Jeton GitHub (lecture seule)</label><input class="input" type="password" data-tok placeholder="${c.has_token ? "•••••••• (laisser vide pour garder le jeton actuel)" : "github_pat_…"}" autocomplete="off">
        <p class="hint">Le dépôt est privé : créez un jeton sur <b>github.com › Settings › Developer settings › Fine-grained tokens</b>, limité au dépôt ${esc(c.repo)}, avec la seule permission <b>Contents : Read-only</b>. Il reste sur ce poste.</p>
        <div class="row"><button class="btn sm" data-save>Enregistrer</button>${c.has_token ? `<button class="btn sm ghost danger" data-rm>Supprimer le jeton</button>` : ""}</div>
      </details>`)}`,
    footer: `<span class="grow"></span><button class="btn" data-chk>Vérifier</button><button class="btn primary" data-inst disabled>Installer et redémarrer</button>`,
  });
  const st = $("[data-st]", m.el), inst = $("[data-inst]", m.el);
  const show = (html, cls = "") => { st.className = `upd-st ${cls}`; st.innerHTML = html; };
  if (!c.current.platform) show("Mise à jour automatique disponible sur Mac et Windows uniquement.", "warn");
  const save = async (token) => { await api("/api/update/config", { method: "PUT", json: { repo: $("[data-repo]", m.el).value, ...(token !== undefined ? { token } : {}) } }); };
  $("[data-save]", m.el).onclick = async () => { try { const t = $("[data-tok]", m.el).value.trim(); await save(t || undefined); toast("Réglages enregistrés"); m.close(); updateDialog(back); } catch (e) { toast(e.message, true); } };
  const rm = $("[data-rm]", m.el); if (rm) rm.onclick = async () => { await save(""); m.close(); updateDialog(back); };
  const check = async () => {
    show("Recherche de la dernière version…"); inst.disabled = true;
    try {
      const t = $("[data-tok]", m.el).value.trim(); if (t) await save(t);
      const r = await api("/api/update/check");
      localStorage.setItem("updAvail", r.available ? "1" : "0"); setUpdateBadge(r.available);
      const when = r.latest.date ? ` du ${frDate(r.latest.date, true)}` : "";
      if (r.available) { show(`Nouvelle version disponible : <b>compilation ${r.latest.build}</b>${when}`, "new"); inst.disabled = false; }
      else show(`SilverDoc est à jour (dernière publiée : compilation ${r.latest.build || "?"}${when}).`, "ok");
    } catch (e) { show(esc(e.message), "warn"); }
  };
  $("[data-chk]", m.el).onclick = check;
  inst.onclick = async () => {
    inst.disabled = true; show("Téléchargement et installation… (ne fermez pas SilverDoc)");
    try {
      const r = await api("/api/update/install", { method: "POST" });
      if (r.dry_run) return show(`Essai réussi : ${Math.round(r.bytes / 1e6)} Mo prêts, sauvegarde ${esc(r.backup)}`, "ok");
      show("Redémarrage de SilverDoc…");
      const target = r.latest.build;
      for (let i = 0; i < 60; i++) {
        await new Promise((res) => setTimeout(res, 1000));
        try { const v = await api("/api/version"); if (String(v.build) === String(target) || i > 20) { localStorage.setItem("updAvail", "0"); location.reload(); return; } } catch { /* redémarrage en cours */ }
      }
      show("SilverDoc ne répond pas : relancez-le.", "warn");
    } catch (e) { show(esc(e.message), "warn"); inst.disabled = false; }
  };
  if (c.has_token && c.current.platform) check();
}
// Clic droit (ou Alt+clic) sur le logo de la barre : ouvre directement les réglages
$("#brand").addEventListener("contextmenu", (e) => { e.preventDefault(); settingsDialog(); });
$("#brand").addEventListener("click", (e) => { if (e.altKey) { e.preventDefault(); settingsDialog(); } });
