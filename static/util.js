// Utilitaires partagés : appels API, rendu du markdown léger, références, dialogues.
import { iconSvg } from "./diagram-icons.js";

export const KINDS = {
  libre: "Page", menu: "Menu", prog: "Programme", ve: "Variable d'environnement",
  param: "Table de paramétrage", ecran: "Écran", procedure: "Procédure", fichier: "Document Word",
};
export const SHORT = { libre: "Page", page: "Page", menu: "Menu", prog: "Prog.", ve: "VE", param: "Param.", ecran: "Écran", procedure: "Proc.", table: "Table", db: "BDD", dossier: "Dossier", fichier: "Doc." };
export const KIND_COLORS = { libre: "#475569", page: "#475569", menu: "#0369a1", prog: "#15803d", ve: "#c2410c", param: "#7e22ce", ecran: "#0f766e", procedure: "#a16207", table: "#be185d", db: "#4338ca", dossier: "#1e3a8a", fichier: "#2b579a" };
export const REF_KINDS = ["ve", "param", "menu", "prog", "ecran", "procedure", "page", "table", "db"];

/** Forme de recherche : minuscules sans accents, même longueur que le texte d'origine (« Désignation » → « designation »). */
export const fold = (s) => { const t = String(s ?? ""); return ASCII.test(t) ? t.toLowerCase() : Array.from(t, foldChar).join(""); };
const ASCII = /^[\x00-\x7f]*$/;
const foldChar = (c) => { const d = c.normalize("NFD")[0].toLowerCase(); return d === "œ" ? "o" : d === "æ" ? "a" : d === "’" ? "'" : d.length === 1 ? d : c; };

/** Encadre chaque occurrence de `q` (sans tenir compte des accents ni des majuscules) dans `root`. Renvoie les marques posées. */
export function highlightText(root, q) {
  const needle = fold(q.trim());
  if (needle.length < 2) return [];
  const skip = (n) => n.parentElement?.closest("script, style, textarea, input, select, button, .page-actions, .ariane, mark.hl, svg");
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, { acceptNode: (n) => (n.nodeValue.trim() && !skip(n) ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT) });
  const nodes = []; while (walker.nextNode()) nodes.push(walker.currentNode);
  const marks = [];
  for (const node of nodes) {
    const text = node.nodeValue, f = fold(text);
    if (f.length !== text.length) continue;
    let i = f.indexOf(needle), last = 0;
    if (i < 0) continue;
    const frag = document.createDocumentFragment();
    while (i >= 0) {
      frag.appendChild(document.createTextNode(text.slice(last, i)));
      const m = document.createElement("mark"); m.className = "hl"; m.textContent = text.slice(i, i + needle.length);
      frag.appendChild(m); marks.push(m);
      last = i + needle.length; i = f.indexOf(needle, last);
    }
    frag.appendChild(document.createTextNode(text.slice(last)));
    node.parentNode.replaceChild(frag, node);
  }
  return marks;
}

/** Utilisateur courant (nom saisi une fois, gardé dans le navigateur) : envoyé à chaque appel pour l'historique. */
export const currentUser = () => localStorage.getItem("user") || "";
export const setCurrentUser = (n) => localStorage.setItem("user", n.trim());

/** Date SQLite UTC « 2026-12-13 12:16:00 » → « 13/12/2026 13:16 » à l'heure locale. */
export function frDate(ts, withTime = true) {
  if (!ts) return "";
  const d = new Date(ts.replace(" ", "T") + (/[zZ]|[+-]\d\d:?\d\d$/.test(ts) ? "" : "Z"));
  if (isNaN(d)) return ts;
  return d.toLocaleDateString("fr-FR") + (withTime ? " " + d.toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" }) : "");
}

export async function api(path, opts = {}) {
  const o = { ...opts, headers: { ...(opts.headers || {}) } };
  if (currentUser()) o.headers["X-SilverDoc-User"] = encodeURIComponent(currentUser());
  if (o.json !== undefined) { o.body = JSON.stringify(o.json); o.headers["Content-Type"] = "application/json"; delete o.json; }
  const r = await fetch(path, o).catch(() => { throw new Error("SilverDoc ne répond plus : relancez l'application."); });
  const ct = r.headers.get("content-type") || "";
  const data = ct.includes("json") ? await r.json() : await r.text();
  if (r.status === 401 && data?.login) dispatchEvent(new Event("silverdoc:connexion")); // session expirée
  if (!r.ok) throw Object.assign(new Error((data && data.error) || `Erreur ${r.status}`), { status: r.status, data });
  return data;
}

export const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
export const $ = (sel, root = document) => root.querySelector(sel);
export const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];
export function h(html) { const t = document.createElement("template"); t.innerHTML = html.trim(); return t.content.firstElementChild; }

/** Message bref en bas de l'écran. `action` : { label, run } ajoute un bouton (ex. « Annuler ») et le laisse plus longtemps. */
export function toast(msg, err = false, action = null) {
  document.querySelector(".toast")?.remove();
  const t = h(`<div class="toast ${err ? "err" : ""}" role="status">${esc(msg)}${action ? `<button>${esc(action.label)}</button>` : ""}</div>`);
  if (action) t.querySelector("button").onclick = () => { t.remove(); action.run(); };
  document.body.appendChild(t);
  setTimeout(() => t.remove(), action ? 10000 : err ? 6000 : 2600);
}

// ---------- Références ----------
export function refKey(kind, target) { return `${kind}:${String(target).toUpperCase()}`; }

/** HTML d'une puce de référence cliquable. `resolved` = map renvoyée par l'API pour la page. */
export function refHtml(kind, target, label, resolved = {}) {
  const r = resolved[refKey(kind, target)];
  let href = "#", missing = !r, title = "";
  if (r && r.type === "page") { href = `#/page/${r.id}`; title = r.title; }
  if (r && r.type === "table") {
    const col = target.includes(".") ? target.split(".").slice(1).join(".") : "";
    href = `#/db/${r.info.db_id}?table=${encodeURIComponent(r.info.table)}${col ? "&col=" + encodeURIComponent(col) : ""}`;
    title = r.info.column ? `${r.info.column.type}${r.info.column.description ? " — " + r.info.column.description : ""}` : r.info.label || r.info.description;
    if (r.info.column_missing) missing = true;
  }
  if (r && r.type === "db") {
    const i = r.info;
    href = `#/db/${i.db_id}${i.module ? "?focus=" + encodeURIComponent(i.module) : ""}`;
    title = i.module ? `${i.custom ? "Schéma personnalisé" : "Domaine"} « ${i.module} » de la base ${i.db}` : `Schéma complet de la base ${i.db}`;
    if (i.module_missing) missing = true;
  }
  if (missing) title = kind === "table" ? "Absente du schéma importé" : kind === "db" ? "Base ou domaine introuvable" : "Page pas encore documentée : cliquer pour la créer";
  if (kind === "db") return `<a class="ref r-db ${missing ? "missing" : ""}" href="${href}" data-kind="db" data-target="${esc(target)}" title="${esc(title)}"><span class="rk">🗺</span>${esc(label || target)}</a>`;
  const rk = kind === "table" ? "" : `<span class="rk">${esc(SHORT[kind] || kind)}</span>`;
  return `<a class="ref r-${esc(kind)} ${missing ? "missing" : ""}" href="${href}" data-kind="${esc(kind)}" data-target="${esc(target)}" title="${esc(title)}">${rk}${esc(label || target)}</a>`;
}

// ---------- Markdown léger ----------
/** Rendu inline : **gras**, *italique*, `code`, [[type:cible|libellé]], [texte](url). */
export function inline(src, resolved = {}) {
  let out = "", i = 0, bold = false, ital = false;
  const s = String(src ?? "");
  while (i < s.length) {
    if (s.startsWith("[[", i)) {
      const end = s.indexOf("]]", i + 2);
      const inner = end > 0 ? s.slice(i + 2, end) : "";
      const colon = inner.indexOf(":");
      if (end > 0 && colon > 0) {
        const kind = inner.slice(0, colon).trim().toLowerCase();
        let [target, label] = inner.slice(colon + 1).split("|");
        target = (target || "").trim();
        if (kind === "zone" && target) {
          // Renvoi vers une zone numérotée de la capture affichée à droite
          out += `<span class="zref" data-zn="${esc(target)}" title="${esc(label ? label.trim() : "Zone " + target + " de la capture")}">${esc(target)}</span>`;
          i = end + 2; continue;
        }
        if (REF_KINDS.includes(kind) && target) {
          out += refHtml(kind, target, (label || target).trim(), resolved);
          i = end + 2; continue;
        }
      }
    }
    const c = s[i];
    if (c === "[") {
      const mid = s.indexOf("](", i + 1), end = mid > 0 ? s.indexOf(")", mid + 2) : -1;
      if (mid > 0 && end > 0 && !s.slice(i + 1, mid).includes("[")) {
        const url = s.slice(mid + 2, end);
        const safe = /^(https?:|mailto:|#|\/)/i.test(url) ? url : "#";
        out += `<a href="${esc(safe)}" ${safe.startsWith("http") ? 'target="_blank" rel="noopener"' : ""}>${esc(s.slice(i + 1, mid))}</a>`;
        i = end + 1; continue;
      }
    }
    if (c === "`") {
      const end = s.indexOf("`", i + 1);
      if (end > 0) { out += `<code>${esc(s.slice(i + 1, end))}</code>`; i = end + 1; continue; }
    }
    if (c === "*" && s[i + 1] === "*") { out += bold ? "</strong>" : "<strong>"; bold = !bold; i += 2; continue; }
    if (c === "*") { out += ital ? "</em>" : "<em>"; ital = !ital; i++; continue; }
    out += esc(c); i++;
  }
  if (ital) out += "</em>";
  if (bold) out += "</strong>";
  return out;
}

/** Rendu d'un texte multi-lignes : paragraphes, listes à puces et numérotées. */
export function mdText(src, resolved = {}) {
  const lines = String(src ?? "").split("\n");
  let out = "", list = null, para = [];
  const flushP = () => { if (para.length) { out += `<p>${para.map((l) => inline(l, resolved)).join("<br>")}</p>`; para = []; } };
  const closeL = () => { if (list) { out += `</${list}>`; list = null; } };
  for (const line of lines) {
    const b = line.match(/^\s*-\s+(.*)$/), n = line.match(/^\s*\d+\.\s+(.*)$/);
    if (b || n) {
      flushP();
      const want = b ? "ul" : "ol";
      if (list !== want) { closeL(); out += want === "ol" && +n[0].trim().split(".")[0] > 1 ? `<ol start="${+n[0].trim().split(".")[0]}">` : `<${want}>`; list = want; }
      out += `<li>${inline((b || n)[1], resolved)}</li>`;
    } else if (!line.trim()) { flushP(); closeL(); }
    else { closeL(); para.push(line); }
  }
  flushP(); closeL();
  return out;
}

export function plain(src) { return String(src ?? "").replace(/\[\[[a-z]+:([^\]|]+)(\|([^\]]+))?\]\]/gi, (_, t, __, l) => l || t).replace(/[*`]/g, ""); }

// ---------- Dialogues ----------
/** `back` : { label, run }, fenêtre d'où l'on vient ; ajoute « ← … » en haut à gauche.
 *  Une fenêtre ouverte par-dessus une autre y ramène d'elle-même, sauf si elle a déjà un bouton Annuler (data-c). */
export const ico = (id, color, size = 20) => `<span class="sp-ico" style="--ic:${color}"><svg viewBox="0 0 24 24" width="${size}" height="${size}" aria-hidden="true">${iconSvg(id, 0, 0, 24, "currentColor", 2)}</svg></span>`;
/** Partie d'une fenêtre : pastille de couleur, titre, une ligne d'explication, puis les champs. */
export const part = (id, color, title, hint, body, attr = "") => `<section class="sp-part" ${attr}><header>${ico(id, color)}<div><h4>${title}</h4><p>${hint}</p></div></header>${body}</section>`;
/** `back.tabs` ({ list: [[id, libellé, à signaler]], on, go }) : la fenêtre est un onglet, et remplace celui déjà ouvert. */
export function modal({ title, body, footer = "", wide = false, onClose, back }) {
  const under = $$(".modal-bg").pop(), tabs = back?.tabs, before = tabs && $(".modal-bg[data-tabs]");
  if (!back && under?.dataset.title && !footer.includes("data-c>")) back = { label: under.dataset.title, run: () => {} };
  const bg = h(`<div class="modal-bg" data-title="${esc(title)}"><div class="modal ${tabs ? "tabbed" : wide ? "wide" : ""}"><header>${back && !tabs ? `<button class="btn sm m-back" data-back title="Revenir à : ${esc(back.label)}">←&nbsp;${esc(back.label)}</button>` : ""}<span>${esc(tabs ? back.label : title)}</span><button class="btn ghost x" data-x aria-label="Fermer">✕</button></header>${tabs ? `<nav class="m-tabs" aria-label="${esc(back.label)}">${tabs.list.map(([id, l, dot]) => `<button type="button" data-tab="${id}" ${id === tabs.on ? `aria-current="page"` : ""}>${esc(l)}${dot ? `<i title="À voir"></i>` : ""}</button>`).join("")}</nav>` : ""}<div class="mbody"></div>${footer ? `<footer>${footer}</footer>` : ""}</div></div>`);
  const mb = $(".mbody", bg);
  if (typeof body === "string") mb.innerHTML = body; else if (body) mb.appendChild(body);
  const close = () => { bg.remove(); document.removeEventListener("keydown", onKey); onClose && onClose(); };
  // Échap ne ferme que la fenêtre du dessus
  const onKey = (e) => { if (!bg.isConnected) document.removeEventListener("keydown", onKey); else if (e.key === "Escape" && $$(".modal-bg").pop() === bg) close(); };
  document.addEventListener("keydown", onKey);
  bg.addEventListener("mousedown", (e) => { if (e.target === bg) close(); });
  $("[data-x]", bg).onclick = close;
  if (tabs) {
    bg.dataset.tabs = tabs.on;
    $$("[data-tab]", bg).forEach((b) => (b.onclick = () => b.dataset.tab !== tabs.on && tabs.go(b.dataset.tab)));
  } else if (back) $("[data-back]", bg).onclick = () => { close(); back.run(); };
  if (before) { bg.classList.add("swap"); before.dispatchEvent(new Event("remplace")); }
  bg.addEventListener("remplace", close);
  document.body.appendChild(bg);
  if (before) $("[aria-current]", bg).focus({ preventScroll: true });
  return { el: bg, body: mb, close };
}

export function confirmBox(msg, okLabel = "Confirmer") {
  return new Promise((res) => {
    const m = modal({ title: "Confirmation", body: `<p>${esc(msg)}</p>`, footer: `<button class="btn" data-c>Annuler</button><button class="btn primary" data-ok>${esc(okLabel)}</button>`, onClose: () => res(false) });
    $("[data-c]", m.el).onclick = () => m.close();
    $("[data-ok]", m.el).onclick = () => { res(true); m.el.remove(); };
  });
}

// ---------- Autocomplétion (pages typées, tables, colonnes) ----------
/** Branche une liste de suggestions sur un champ texte. `fetcher(q)` → [{label, value, kind}] */
export function autocomplete(input, fetcher, onPick) {
  let list = null, items = [], sel = 0, timer = null, asked = 0;
  const close = () => { list && list.remove(); list = null; };
  const render = () => {
    close();
    if (!items.length) return;
    const r = input.getBoundingClientRect();
    list = h(`<div class="ac-list"></div>`);
    list.style.left = `${r.left + scrollX}px`; list.style.top = `${r.bottom + scrollY + 2}px`; list.style.width = `${Math.max(r.width, 320)}px`;
    items.forEach((it, i) => {
      const d = h(`<div class="${i === sel ? "sel" : ""}"><span class="kind k-${esc(it.kind || "page")}">${esc(SHORT[it.kind] || it.kind || "")}</span><span>${esc(it.label)}</span></div>`);
      d.onmousedown = (e) => { e.preventDefault(); pick(i); };
      list.appendChild(d);
    });
    document.body.appendChild(list);
  };
  const pick = (i) => { const it = items[i]; close(); if (it) onPick(it); };
  input.addEventListener("input", () => {
    clearTimeout(timer);
    timer = setTimeout(async () => {
      const n = ++asked, found = await fetcher(input.value).catch(() => []);
      // Réponse arrivée après une frappe plus récente, ou après la sortie du champ : ignorée
      if (n !== asked || document.activeElement !== input) return;
      items = found; sel = 0; render();
    }, 150);
  });
  input.addEventListener("keydown", (e) => {
    if (!list) return;
    if (e.key === "ArrowDown") { sel = Math.min(sel + 1, items.length - 1); render(); e.preventDefault(); }
    else if (e.key === "ArrowUp") { sel = Math.max(sel - 1, 0); render(); e.preventDefault(); }
    else if (e.key === "Enter") { pick(sel); e.preventDefault(); }
    else if (e.key === "Escape") close();
  });
  input.addEventListener("blur", () => setTimeout(close, 150));
  input.addEventListener("focus", () => input.dispatchEvent(new Event("input")));
}

export async function lookup(q, kind) {
  const rows = await api(`/api/lookup?q=${encodeURIComponent(q)}${kind ? "&kind=" + kind : ""}`);
  return rows.map((r) => ({ ...r, kind: r.ref_kind === "page" ? (r.kind || "page") : r.ref_kind, value: r.target }));
}

/** Sélecteur de référence : renvoie la syntaxe [[type:cible]] choisie. */
export function pickRef() {
  return new Promise((res) => {
    const m = modal({
      title: "Insérer une référence",
      body: `<p style="margin-top:0;color:var(--muted)">Cherchez une page (menu, programme, VE, table de paramétrage…), une table ou une colonne (<code>TABLE.COLONNE</code>).</p>
        <div class="row"><select class="input" style="width:200px" data-k>
          <option value="">Tout</option><option value="ve">Variable d'environnement</option><option value="param">Table de paramétrage</option>
          <option value="menu">Menu</option><option value="prog">Programme</option><option value="ecran">Écran</option><option value="procedure">Procédure</option>
          <option value="table">Table / colonne BDD</option></select>
        <input class="input grow" data-q placeholder="Rechercher…" autofocus></div>
        <label class="lbl">Ou saisir directement un code non encore documenté</label>
        <div class="row"><input class="input grow" data-code placeholder="ex. VTE_CTRL_ENCOURS"><button class="btn" data-free>Insérer</button></div>`,
      onClose: () => res(null),
    });
    const q = $("[data-q]", m.el), k = $("[data-k]", m.el);
    autocomplete(q, (v) => lookup(v, k.value), (it) => { res(`[[${it.ref_kind}:${it.target}]]`); m.el.remove(); });
    $("[data-free]", m.el).onclick = () => {
      const code = $("[data-code]", m.el).value.trim();
      if (!code) return;
      res(`[[${k.value || "ve"}:${code}]]`); m.el.remove();
    };
    setTimeout(() => q.focus(), 50);
  });
}

export function download(url) {
  const a = document.createElement("a"); a.href = url; a.download = ""; document.body.appendChild(a); a.click(); a.remove();
}

/** Ouvre un fichier ou un dossier du poste (Word, Explorateur). */
export async function openOnPc(json) {
  try { await api("/api/fs/open", { method: "POST", json }); } catch (e) { toast(e.message, true); }
}

/** Fenêtre Windows de choix d'un dossier ; renvoie le chemin ou null. */
export async function pickFolder(start = "", title = "Choisir un dossier") {
  toast("Choisissez le dossier dans la fenêtre Windows…");
  try { const r = await api("/api/fs/pick-folder", { method: "POST", json: { start, title } }); return r.path || null; }
  catch (e) { toast(e.message.includes("Windows") ? "Choix de dossier disponible sous Windows : collez le chemin à la main." : e.message, true); return null; }
}

/** Projet sur OneDrive : l'export va dans le dossier du projet, un dossier au choix, ou est téléchargé. */
export async function exportDoc(scope, id, fmt) {
  const t = await api(`/api/export-target/${scope}/${id}`).catch(() => null);
  if (t?.dir && t.root_ok) {
    const label = { docx: "Word", pdf: "PDF", xlsx: "Excel" }[fmt] || fmt;
    const choice = await new Promise((res) => {
      const m = modal({
        title: `Export ${label} : où l'enregistrer ?`,
        body: `<div class="dest-list">
          <button class="dest" data-d="projet"><b>📁 Dossier du projet (OneDrive / Teams)</b><small class="mono">${esc(t.rel || t.dir)}</small><small>Visible tout de suite par l'équipe dans Teams.</small></button>
          <button class="dest" data-d="choisir"><b>📂 Un dossier de mon PC…</b><small>Choisir le dossier dans la fenêtre Windows.</small></button>
          <button class="dest" data-d="dl"><b>⬇ Téléchargements</b><small>Comme avant, par le navigateur.</small></button></div>`,
        onClose: () => res(null),
      });
      $$("[data-d]", m.el).forEach((b) => (b.onclick = () => { res(b.dataset.d); m.el.remove(); }));
    });
    if (!choice) return;
    if (choice !== "dl") {
      const dir = choice === "choisir" ? await pickFolder(localStorage.getItem("lastExportDir") || "", "Dossier où enregistrer l'export") : "";
      if (choice === "choisir" && !dir) return;
      if (dir) localStorage.setItem("lastExportDir", dir);
      toast(`Export ${label} en cours…`);
      try {
        const r = await saveExport(`/api/export-save/${scope}/${id}/${fmt}`, dir || "");
        if (r) savedToast(r.path);
      } catch (e) { toast(e.message, true); }
      return;
    }
  }
  return exportDownload(scope, id, fmt);
}

/** Enregistre un export ; si un fichier du même nom existe déjà, demande d'abord quoi en faire. Renvoie null si l'on renonce. */
export async function saveExport(url, dir) {
  const r = await api(url, { method: "POST", json: { dir } });
  if (!r.exists) return r;
  const mode = await new Promise((res) => {
    const m = modal({
      title: "Ce fichier existe déjà",
      body: `<p style="margin-top:0"><b class="mono">${esc(r.exists)}</b>${r.mtime ? `<br><small style="color:var(--muted)">modifié le ${esc(new Date(r.mtime * 1000).toLocaleString("fr-FR", { dateStyle: "short", timeStyle: "short" }))}</small>` : ""}</p>
        <p>Quelqu'un l'a peut-être annoté ou complété depuis le dernier export.</p>`,
      footer: `<button class="btn" data-m="">Annuler</button><span class="grow"></span><button class="btn" data-m="replace">Remplacer</button><button class="btn primary" data-m="both">Garder les deux</button>`,
      onClose: () => res(""),
    });
    $$("[data-m]", m.el).forEach((b) => (b.onclick = () => { res(b.dataset.m); m.close(); }));
  });
  if (!mode) return null;
  toast("Export en cours…");
  return api(url, { method: "POST", json: { dir, mode } });
}

/** Message « Enregistré dans … » avec ouverture du fichier ou du dossier. */
export function savedToast(path) {
  document.querySelector(".saved-toast")?.remove();
  const el = h(`<div class="saved-toast"><span>✅ Enregistré : <b class="mono">${esc(path)}</b></span><button class="btn sm" data-o>Ouvrir</button><button class="btn sm" data-f>Dossier</button><button class="btn sm ghost" data-x>✕</button></div>`);
  document.body.appendChild(el);
  $("[data-o]", el).onclick = () => openOnPc({ path });
  $("[data-f]", el).onclick = () => openOnPc({ path: path.replace(/[\\/][^\\/]*$/, "") });
  $("[data-x]", el).onclick = () => el.remove();
  setTimeout(() => el.remove(), 20000);
}

async function exportDownload(scope, id, fmt) {
  if (fmt !== "pdf") return download(`/api/export/${scope}/${id}/${fmt}`);
  toast("Génération du PDF…");
  const r = await fetch(`/api/export/${scope}/${id}/pdf`);
  if (r.status === 501) {
    toast("Pas d'Edge/Chrome côté serveur : utilisez « Enregistrer au format PDF » dans la fenêtre d'impression.");
    window.open(`/print.html?print=1#/${scope}/${id}`, "_blank");
    return;
  }
  if (!r.ok) return toast((await r.json().catch(() => ({}))).error || "Erreur PDF", true);
  const blob = await r.blob();
  const name = (r.headers.get("content-disposition") || "").match(/filename="([^"]+)"/)?.[1] || "export.pdf";
  const a = document.createElement("a"); a.href = URL.createObjectURL(blob); a.download = name; a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 5000);
}

export async function uploadImage(file) {
  const r = await fetch("/api/images", { method: "POST", body: file, headers: { "Content-Type": file.type || "image/png" } });
  const d = await r.json();
  if (!r.ok) throw new Error(d.error || "Envoi impossible");
  return d;
}

/** Zone d'import de fichier bien visible : glisser-déposer ou clic. `onFile(texte, nom)` reçoit le contenu. */
export function fileDrop(accept, label, onFile) {
  const el = h(`<div class="file-drop" tabindex="0"><div class="fd-icon">📂</div><div class="fd-main"><b>${esc(label)}</b><span>Glissez le fichier ici ou <u>cliquez pour le choisir</u></span></div><div class="fd-file hidden"></div><input type="file" accept="${esc(accept)}" hidden></div>`);
  const input = $("input", el), info = $(".fd-file", el);
  const take = async (f) => {
    if (!f) return;
    const text = await f.text();
    el.classList.add("has-file");
    info.classList.remove("hidden");
    info.innerHTML = `✅ <b>${esc(f.name)}</b> <small>${(f.size / 1024).toFixed(1)} Ko</small>`;
    onFile(text, f.name);
  };
  el.onclick = () => input.click();
  el.onkeydown = (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); input.click(); } };
  input.onchange = () => take(input.files[0]);
  el.ondragover = (e) => { e.preventDefault(); el.classList.add("over"); };
  el.ondragleave = () => el.classList.remove("over");
  el.ondrop = (e) => { e.preventDefault(); el.classList.remove("over"); take(e.dataTransfer.files[0]); };
  return el;
}

/** Menu contextuel : [{ label, run, danger }] ou « - » pour un trait. */
export function popMenu(anchor, items, ev) {
  document.querySelector(".ctx-menu")?.remove();
  const m = h(`<div class="ctx-menu">${items.map((x, i) => (x === "-" ? "<hr>" : `<button data-i="${i}" class="${x.danger ? "danger" : ""}">${x.label}</button>`)).join("")}</div>`);
  document.body.appendChild(m);
  const r = anchor.getBoundingClientRect();
  m.style.left = `${Math.max(8, Math.min(ev ? ev.clientX : r.right - m.offsetWidth, innerWidth - m.offsetWidth - 8))}px`;
  m.style.top = `${Math.min(ev ? ev.clientY : r.bottom + 4, innerHeight - m.offsetHeight - 8)}px`;
  const close = () => { m.remove(); document.removeEventListener("mousedown", out, true); };
  const out = (e) => { if (!m.contains(e.target)) close(); };
  setTimeout(() => document.addEventListener("mousedown", out, true));
  addEventListener("hashchange", close, { once: true });
  m.onclick = (e) => { const b = e.target.closest("[data-i]"); if (!b) return; close(); items[+b.dataset.i].run(); };
}
