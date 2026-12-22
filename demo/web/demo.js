// Démo de SilverDoc : l'interface d'origine parle à un serveur local ; ici ses demandes vont au même programme, exécuté dans la page.
(() => {
  const inFrame = document.documentElement.hasAttribute("data-apercu"); // fenêtre d'aperçu avant impression
  try { localStorage.getItem("x"); } catch { const m = new Map(); Object.defineProperty(window, "localStorage", { value: { getItem: (k) => m.get(k) ?? null, setItem: (k, v) => m.set(k, String(v)), removeItem: (k) => m.delete(k), clear: () => m.clear() } }); }
  try { sessionStorage.getItem("x"); } catch { Object.defineProperty(window, "sessionStorage", { value: { getItem: () => null, setItem() {}, removeItem() {} } }); }
  window.confirm = () => true; // les fenêtres du navigateur sont bloquées ici ; « Enregistrer avant de quitter ? » → oui

  // ---------- Dialogue avec le programme ----------
  const waiting = new Map(); let no = 0, send, ready;
  const answer = (d) => { const w = waiting.get(d.id); if (!w) return; waiting.delete(d.id); d.error ? w[1](new Error(d.error)) : w[0](d); };
  const post = (act, m = {}, move = []) => new Promise((ok, ko) => { const id = `${inFrame ? "a" : "p"}${++no}`; waiting.set(id, [ok, ko]); send({ id, act, ...m }, move); });
  const realFetch = window.fetch.bind(window);
  if (inFrame) {
    send = (m) => parent.postMessage({ silverdoc: m }, "*");
    addEventListener("message", (e) => { if (e.source === parent && e.data?.silverdocReponse) answer(e.data.silverdocReponse); });
    ready = Promise.resolve();
  } else ready = start();

  async function start() {
    const bar = () => document.getElementById("demo-avance"), say = (t) => { const x = bar(); if (x) x.textContent = t; };
    try {
      const get = async (u) => { const r = await realFetch(u); if (!r.ok) throw new Error(`${u} : ${r.status}`); return r; };
      const program = async () => {
        const parts = []; let n = 0; const rd = (await get("demo/silverdoc.wasm")).body.getReader();
        for (let x; !(x = await rd.read()).done;) { parts.push(x.value); n += x.value.length; say(`Chargement du programme : ${(n / 1e6).toFixed(1).replace(".", ",")} Mo`); }
        return new Blob(parts).arrayBuffer();
      };
      const [wasm, pages, schema] = await Promise.all([program(), get("demo/pages.json").then((r) => r.text()), get("demo/schema.json").then((r) => r.text())]);
      say("Démarrage…");
      const w = new Worker("demo/moteur.js", { type: "module" });
      w.onmessage = ({ data }) => { if (data.lost) { durable = false; note(); } else if (String(data.id).startsWith("a")) frame?.contentWindow.postMessage({ silverdocReponse: data }, "*"); else answer(data); };
      w.onerror = (e) => fail(e.message);
      send = (m, move) => w.postMessage(m, move);
      const r = await post("start", { wasm, texts: { pages, schema } }, [wasm]);
      durable = r.durable; note();
      document.getElementById("demo-attente")?.remove();
    } catch (e) { fail(e.message); throw e; }
  }
  function fail(msg) { const x = document.getElementById("demo-avance"); if (x) x.textContent = `La démo n'a pas pu démarrer (${msg}). Rechargez la page.`; }

  // ---------- Demandes de l'interface ----------
  const ours = (u) => { const m = /^(?:https?:\/\/[^/]+)?(\/(?:api|docs)\/.*)$/.exec(String(u)); return m && m[1]; };
  const bytes = async (b) => (b == null ? new ArrayBuffer(0) : new Response(b).arrayBuffer());
  const pictures = new Map(); // images déjà lues
  async function ask(url, o = {}) {
    await ready;
    const headers = Object.fromEntries(new Headers(o.headers || {})), body = await bytes(o.body);
    if (o.body instanceof Blob && o.body.type && !headers["content-type"]) headers["content-type"] = o.body.type;
    const r = await post("ask", { method: (o.method || "GET").toUpperCase(), url, headers, body }, [body]);
    return new Response([204, 304].includes(r.status) ? null : r.body, { status: r.status, headers: r.headers });
  }
  const json = (v, status = 200) => new Response(JSON.stringify(v), { status, headers: { "content-type": "application/json" } });
  window.fetch = async (u, o = {}) => {
    const url = ours(typeof u === "string" ? u : u.url || u);
    if (!url) return realFetch(u, o);
    if (url === "/api/fs/pick-folder") return json(await pickFolder(JSON.parse(o.body || "{}")));
    const r = await ask(url, o);
    if (url === "/api/fs/open" && r.ok) return json(await openFile(await r.json()));
    // Images du modèle d'export : adresses utilisables dans la page
    if (/^\/api\/(doc-data|settings\/template)/.test(url) && r.ok && (o.method || "GET") === "GET") {
      const d = await r.json();
      for (const k in d.urls || {}) d.urls[k] = d.urls[k].startsWith("/tpl/") ? new URL("." + d.urls[k], location.href.split("#")[0]).href : await picture(d.urls[k]);
      return json(d);
    }
    return r;
  };
  navigator.sendBeacon = () => { if (!inFrame && send) post("flush"); return true; };

  // ---------- Images servies par le programme ----------
  const picture = (url) => { if (!pictures.has(url)) pictures.set(url, ask(url).then(async (r) => (r.ok ? URL.createObjectURL(await r.blob()) : ""))); return pictures.get(url); };
  const BLANK = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='8' height='5'/%3E";
  // L'interface écrit ses écrans en HTML : les adresses /api/ des images y sont mises de côté avant que le navigateur ne les demande
  const put = Object.getOwnPropertyDescriptor(Element.prototype, "innerHTML");
  Object.defineProperty(Element.prototype, "innerHTML", { ...put, set(v) { put.set.call(this, String(v).replace(/(<img\b[^>]*?\s)src="(\/api\/[^"]+)"/g, `$1src="${BLANK}" data-api="$2"`)); if (this.isConnected) show(this); } });
  function show(root) {
    for (const i of root.querySelectorAll?.("img[data-api]") || []) {
      const u = i.dataset.api; delete i.dataset.api; i.dataset.wait = "1";
      picture(u).then((b) => { i.addEventListener("load", () => delete i.dataset.wait, { once: true }); if (b) i.src = b; else delete i.dataset.wait; });
    }
  }
  new MutationObserver((l) => { for (const m of l) for (const n of m.addedNodes) if (n.nodeType === 1) show(n.parentNode || n); }).observe(document, { childList: true, subtree: true });

  // ---------- Fichiers à télécharger ----------
  async function give(blob, filename) {
    const d = window.claude?.use ? await window.claude.use("downloads").catch(() => null) : null;
    if (d) return d.save({ filename, data: blob }).then(() => true, () => false);
    const a = document.createElement("a"); a.href = URL.createObjectURL(blob); a.download = filename; a.dataset.direct = "1"; click.call(a); setTimeout(() => URL.revokeObjectURL(a.href), 9000); return true;
  }
  const click = HTMLElement.prototype.click;
  async function fromLink(a) {
    const url = ours(a.getAttribute("href")), r = await (url ? fetch(url) : realFetch(a.href));
    if (!r.ok) return message((await r.json().catch(() => ({}))).error || "Téléchargement impossible");
    const cd = r.headers.get("content-disposition") || "";
    give(await r.blob(), decodeURIComponent(/filename\*=UTF-8''([^;]+)/.exec(cd)?.[1] || "") || a.download || (url || "fichier").split("/").pop());
  }
  HTMLAnchorElement.prototype.click = function () { if (this.hasAttribute("download") && !this.dataset.direct) fromLink(this); else click.call(this); };
  addEventListener("click", (e) => { const a = e.target.closest?.("a[download]"); if (a && !a.dataset.direct) { e.preventDefault(); e.stopPropagation(); fromLink(a); } }, true);

  if (inFrame) {
    // Copie autonome de l'aperçu, demandée par la page : images comprises, à ouvrir puis imprimer en PDF
    addEventListener("message", async (e) => {
      if (e.source !== parent || !e.data?.silverdocCopie) return;
      const url64 = async (u) => { const b = await (await realFetch(u)).blob(); return new Promise((ok) => { const r = new FileReader(); r.onload = () => ok(r.result); r.readAsDataURL(b); }); };
      const doc = document.documentElement.cloneNode(true); doc.querySelectorAll("script,link").forEach((x) => x.remove());
      for (const i of doc.querySelectorAll("img")) if (!i.src.startsWith("data:")) i.src = await url64(i.src);
      let css = ""; for (const l of document.querySelectorAll("link[rel=stylesheet]")) css += await (await realFetch(l.href)).text();
      const seen = new Map(), swap = async (s) => { for (const [, u] of s.matchAll(/url\(["']?((?:blob:|https?:)[^"')]+)["']?\)/g)) { if (!seen.has(u)) seen.set(u, await url64(u)); s = s.replaceAll(u, seen.get(u)); } return s; };
      for (const s of doc.querySelectorAll("style")) s.textContent = await swap(s.textContent);
      for (const x of doc.querySelectorAll("[style*='url(']")) x.setAttribute("style", await swap(x.getAttribute("style")));
      doc.querySelector("head").insertAdjacentHTML("beforeend", "<style></style>"); doc.querySelector("head").firstElementChild.after(Object.assign(document.createElement("style"), { textContent: css }));
      parent.postMessage({ silverdocCopie: "<!doctype html>" + doc.outerHTML, titre: document.title }, "*");
    });
    return;
  }

  // ---------- Ce que fait Windows dans la vraie application ----------
  let durable = true, frame = null;
  const el = (html) => { const t = document.createElement("template"); t.innerHTML = html.trim(); return t.content.firstElementChild; };
  function message(t) { document.querySelector(".toast")?.remove(); const x = el(`<div class="toast" role="status"></div>`); x.textContent = t; document.body.append(x); setTimeout(() => x.remove(), 7000); }
  const OFFICE = "application/vnd.openxmlformats-officedocument.", MIME = { docx: OFFICE + "wordprocessingml.document", xlsx: OFFICE + "spreadsheetml.sheet", pptx: OFFICE + "presentationml.presentation", pdf: "application/pdf" };
  async function openFile(r) {
    const { body } = await post("read", { path: r.path });
    if (body) { const name = r.path.split("/").pop(); message("Sur votre PC, ce document s'ouvre dans Word ou Excel. Ici, une copie est proposée en téléchargement."); give(new Blob([body], { type: MIME[name.split(".").pop().toLowerCase()] || "application/octet-stream" }), name); }
    else message(`Sur votre PC, ce dossier s'ouvre dans l'Explorateur : ${r.path}`);
    return r;
  }
  function pickFolder({ title, start }) {
    return post("folders").then(({ list }) => new Promise((ok) => {
      const m = el(`<div class="demo-voile"><div class="demo-boite" role="dialog" aria-modal="true"><h3></h3><p>Dossiers fictifs de la démo. Sur votre PC, la fenêtre de Windows s'ouvre ici.</p><select class="input" id="demo-dossier" size="10"></select><div class="demo-bas"><button class="btn" data-non>Annuler</button><button class="btn primary" data-oui>Choisir</button></div></div></div>`);
      m.querySelector("h3").textContent = title || "Choisir un dossier";
      const s = m.querySelector("select"); for (const p of list) s.add(new Option(p, p, false, p === start)); if (s.selectedIndex < 0) s.selectedIndex = 0;
      const end = (v) => { m.remove(); ok(v); };
      m.querySelector("[data-non]").onclick = () => end({ cancel: true }); m.querySelector("[data-oui]").onclick = () => end(s.value ? { path: s.value } : { cancel: true });
      document.body.append(m); s.focus();
    }));
  }

  // ---------- Aperçu avant impression (à la place du PDF fabriqué par Edge) ----------
  const realOpen = window.open.bind(window);
  window.open = (u, ...x) => {
    const m = /^\/print\.html[^#]*(#.*)$/.exec(String(u)); if (!m) return realOpen(u, ...x);
    const v = el(`<div class="demo-voile demo-impr"><div class="demo-barre"><b>Aperçu du PDF</b><span>Sur votre PC, SilverDoc crée le fichier PDF directement.</span><button class="btn" data-copie>Télécharger pour imprimer</button><button class="btn primary" data-fin>Fermer</button></div><iframe title="Aperçu du PDF"></iframe></div>`);
    frame = v.querySelector("iframe"); frame.src = "print.html" + m[1];
    v.querySelector("[data-fin]").onclick = () => { v.remove(); frame = null; };
    v.querySelector("[data-copie]").onclick = () => frame.contentWindow.postMessage({ silverdocCopie: 1 }, "*");
    document.body.append(v); return null;
  };
  addEventListener("message", (e) => {
    if (!frame || e.source !== frame.contentWindow) return;
    const q = e.data?.silverdoc; if (q && q.act === "ask") ready.then(() => send(q, []));
    if (e.data?.silverdocCopie) { give(new Blob([e.data.silverdocCopie], { type: "text/html" }), `${(e.data.titre || "SilverDoc").replace(/[\\/:*?"<>|]/g, "-")}.html`); message("Ouvrez le fichier téléchargé, puis Fichier › Imprimer › PDF."); }
  });

  // ---------- Rappel « version de démonstration » ----------
  window.demoRecharger = async () => { await post("flush").catch(() => {}); location.reload(); };
  function note() {
    document.getElementById("demo-note")?.remove();
    const n = el(`<details id="demo-note"><summary>Démo</summary><div><b>Version de démonstration</b><p>C'est le vrai programme SilverDoc, avec des données fictives.</p><p data-g></p><p>À essayer seulement sur votre PC : ouverture dans Word, OneDrive et Teams réels, PDF direct, mises à jour.</p><button class="btn" data-zero>Remettre les données d'exemple</button></div></details>`);
    n.querySelector("[data-g]").textContent = durable ? "Ce que vous saisissez reste dans ce navigateur, sur cet ordinateur. Rien n'est envoyé ailleurs." : "Ce navigateur ne permet pas de garder les données : votre saisie sera perdue en fermant la page.";
    const z = n.querySelector("[data-zero]");
    z.onclick = async () => { if (!z.dataset.sur) { z.dataset.sur = "1"; z.textContent = "Tout effacer et recommencer ?"; return; } await post("reset"); try { localStorage.clear(); } catch { /* rien à effacer */ } location.hash = "#/"; location.reload(); };
    document.body.append(n);
  }
  addEventListener("pointerdown", (e) => { const n = document.getElementById("demo-note"); if (n?.open && !n.contains(e.target)) n.open = false; });
})();
