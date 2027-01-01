// Nettoyage de la base : aperçu, puis effacement des versions très anciennes et des images inutilisées.
import { $, api, esc, modal, part, toast } from "./util.js";

const size = (n) => (n >= 1e6 ? `${(n / 1e6).toLocaleString("fr-FR", { maximumFractionDigits: 1 })} Mo` : `${Math.round(n / 1e3).toLocaleString("fr-FR")} Ko`);

export function cleanupDialog(back) {
  const m = modal({
    title: "Nettoyage de la base", back,
    body: `${part("archive", "#2563eb", "Quoi effacer", "Une sauvegarde complète est faite juste avant.", `<p class="sp-txt">SilverDoc garde toutes les versions des pages et toutes les images collées. Ce nettoyage efface ce qui ne sert plus.</p>
      <label class="lbl">Versions des pages de plus de</label><select class="input" data-m style="width:auto"><option value="6">6 mois</option><option value="12" selected>1 an</option><option value="24">2 ans</option><option value="36">3 ans</option></select>`)}
      ${part("bdd", "#7c3aed", "Ce qui sera effacé", "Calculé avec la durée choisie.", `<div data-res class="clean-res" aria-live="polite"></div>`)}`,
    footer: `<span class="grow"></span><button class="btn" data-no>Fermer</button><button class="btn primary" data-ok disabled>Nettoyer</button>`,
  });
  const res = $("[data-res]", m.el), ok = $("[data-ok]", m.el), months = $("[data-m]", m.el);
  const look = async () => {
    ok.disabled = true; res.textContent = "Calcul en cours…";
    const asked = months.value;
    const r = await api(`/api/cleanup?months=${asked}`);
    if (asked !== months.value) return;
    res.innerHTML = `<p><b>${r.revisions}</b> ancienne(s) version(s) de pages (${size(r.revisions_bytes)}). Les ${r.keep} dernières versions de chaque page sont toujours gardées.</p>
      <p><b>${r.images}</b> image(s) que plus rien n'utilise (${size(r.images_bytes)}) : ni page, ni version gardée, ni corbeille, ni brouillon, ni logo.</p><p style="color:var(--muted)">Taille actuelle de la base : ${size(r.db_bytes)}.</p>`;
    ok.disabled = !(r.revisions + r.images);
    if (ok.disabled) res.insertAdjacentHTML("beforeend", "<p>Rien à nettoyer.</p>");
  };
  months.onchange = look; look();
  $("[data-no]", m.el).onclick = m.close;
  ok.onclick = async () => {
    ok.disabled = true; months.disabled = true; res.textContent = "Sauvegarde puis nettoyage…";
    try {
      const r = await api(`/api/cleanup?months=${months.value}`, { method: "POST" });
      res.innerHTML = `<p>✅ ${r.revisions} version(s) et ${r.images} image(s) effacées, ${size(r.freed)} rendus.</p><p style="color:var(--muted)">Sauvegarde : <span class="mono">${esc(r.backup)}</span></p>`;
    } catch (e) { months.disabled = false; toast(e.message, true); look(); }
  };
}
