// Page en cours de modification : brouillon gardé automatiquement, et modification simultanée par quelqu'un d'autre.
import { $, api, confirmBox, esc, frDate, h, modal, toast } from "./util.js";

const FIELDS = ["title", "kind", "code", "summary", "module", "content"];
/** Ce qui est enregistré d'une page modifiée. */
export const editedData = (page) => Object.fromEntries(FIELDS.map((k) => [k, page[k] ?? ""]));

/**
 * Suit la modification de `page` (déjà ouverte dans l'éditeur, version `rev`).
 * `bar` : emplacement de l'état « Brouillon enregistré », `notice` : emplacement des avertissements.
 */
export function watchEditing({ page, rev, bar, notice }) {
  const url = `/api/pages/${page.id}/draft`;
  let timer = null, waiting = false, job = Promise.resolve(true), stopped = false, seen = rev;

  const send = async () => {
    waiting = false;
    const body = JSON.stringify({ base_rev: rev, data: editedData(page) });
    try {
      // « keepalive » : la requête aboutit même si la fenêtre se ferme (64 Ko au plus)
      await api(url, { method: "PUT", body, headers: { "Content-Type": "application/json" }, keepalive: body.length < 20000 });
      if (!stopped && !waiting) bar.textContent = `Brouillon gardé à ${new Date().toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" })}`;
      return true;
    } catch {
      waiting = true;
      if (!stopped) bar.textContent = "Brouillon non gardé : pensez à enregistrer";
      return false;
    }
  };
  /** Garde tout de suite ce qui ne l'est pas encore. Renvoie false si ce n'est pas possible. */
  const flush = () => { clearTimeout(timer); if (waiting && !stopped) job = job.then(send); return job; };
  const touched = () => { waiting = true; bar.textContent = "Modifications en cours…"; clearTimeout(timer); timer = setTimeout(flush, 1500); };

  const onHide = () => { if (document.visibilityState === "hidden") flush(); };
  document.addEventListener("visibilitychange", onHide);
  addEventListener("pagehide", flush);

  const check = async () => {
    if (document.visibilityState === "hidden") return;
    const r = await api(`/api/pages/${page.id}/rev`).catch(() => null);
    if (!r || stopped) return;
    if (r.rev !== seen) { seen = r.rev; changed(r); }
    else if (seen === rev) notice.innerHTML = r.editing.length ? `<div class="ed-note">✏️ ${r.editing.map((n) => `<b>${esc(n || "Quelqu'un")}</b>`).join(", ")} ${r.editing.length > 1 ? "modifient" : "modifie"} aussi cette page en ce moment.</div>` : "";
  };
  const changed = (r) => {
    notice.innerHTML = `<div class="ed-note warn">⚠️ <span><b>${esc(r.updated_by || "Quelqu'un")}</b> a enregistré cette page le ${esc(frDate(r.updated_at))}, pendant que vous la modifiez. Votre saisie est conservée : vous choisirez quoi garder en enregistrant.</span><button class="btn sm" data-see>Voir sa version</button></div>`;
    $("[data-see]", notice).onclick = () => showTheirs(page);
  };
  const poll = setInterval(check, 20000);
  check();

  const stop = () => { stopped = true; clearTimeout(timer); clearInterval(poll); document.removeEventListener("visibilitychange", onHide); removeEventListener("pagehide", flush); };
  return {
    touched, flush, stop,
    /** Attend la fin d'un envoi en cours, pour que le brouillon ne revienne pas après l'enregistrement. */
    settle: () => { clearTimeout(timer); waiting = false; return job; },
    unsent: () => waiting,
    discard: async () => { stop(); await job; await api(url, { method: "DELETE" }).catch(() => {}); },
    rebase: (r) => { rev = r; },
    rev: () => rev,
  };
}

/** Bandeau en tête de l'éditeur quand il reprend un brouillon. `restart` : repart de la page enregistrée. */
export function draftNotice(host, page, draft, restart) {
  const stale = draft.base_rev !== page.rev;
  const el = h(`<div class="ed-note"><span>📝 Vous retrouvez votre brouillon du ${esc(frDate(draft.saved_at))}, pas encore enregistré.${stale ? ` <b>La page a été modifiée depuis${page.updated_by ? ` par ${esc(page.updated_by)}` : ""}.</b>` : ""}</span><button class="btn sm" data-re>Repartir de la page enregistrée</button></div>`);
  $("[data-re]", el).onclick = async () => { if (await confirmBox("Abandonner ce brouillon et repartir de la page enregistrée ?", "Abandonner le brouillon")) restart(); };
  host.prepend(el);
}

async function theirsHtml(id) {
  const [page, { pageHtml }] = await Promise.all([api(`/api/pages/${id}`), import("./viewer.js")]);
  return { page, html: pageHtml({ ...page, breadcrumb: [] }, "print") };
}

async function showTheirs({ id }) {
  const { page, html } = await theirsHtml(id);
  modal({ title: `Version enregistrée par ${page.updated_by || "quelqu'un d'autre"}`, body: html, wide: true });
}

/**
 * L'enregistrement a été refusé : la page a changé entre-temps.
 * Renvoie { action: "mienne", rev } pour enregistrer quand même, { action: "copie", id } si une nouvelle page a été créée, sinon null.
 */
export async function resolveConflict(mine) {
  const { page, html } = await theirsHtml(mine.id);
  const who = page.updated_by || "quelqu'un d'autre";
  return new Promise((done) => {
    const m = modal({
      title: "Cette page a changé pendant que vous la modifiiez", wide: true, onClose: () => done(null),
      body: `<p style="margin-top:0"><b>${esc(who)}</b> l'a enregistrée le ${esc(frDate(page.updated_at))}. Rien n'est perdu : choisissez ce que devient votre version.</p>
        <div class="conflict-acts"><button class="btn" data-mine><b>Enregistrer la mienne</b><small>La version de ${esc(who)} reste dans l'historique de la page.</small></button>
        ${mine.is_template ? "" : `<button class="btn" data-copy><b>Garder les deux</b><small>La mienne devient une nouvelle page, à côté de celle-ci.</small></button>`}
        <button class="btn" data-back><b>Continuer à modifier</b><small>Rien n'est enregistré pour l'instant, votre brouillon est gardé.</small></button></div>
        <details class="conflict-prev"><summary>Voir la version de ${esc(who)}</summary>${html}</details>`,
    });
    const end = (v) => { done(v); m.close(); };
    $("[data-back]", m.el).onclick = () => end(null);
    $("[data-mine]", m.el).onclick = () => end({ action: "mienne", rev: page.rev });
    const copy = $("[data-copy]", m.el);
    if (copy) copy.onclick = async () => {
      copy.disabled = true;
      try {
        const r = await api("/api/pages", { method: "POST", json: { ...editedData(mine), title: `${mine.title} (version de ${new Date().toLocaleDateString("fr-FR")})`, space_id: page.space_id, parent_id: page.parent_id } });
        end({ action: "copie", id: r.id });
      } catch (e) { copy.disabled = false; toast(e.message, true); }
    };
  });
}
