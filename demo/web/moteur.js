// Fil séparé de la page : fait tourner SilverDoc et garde ses fichiers dans ce navigateur (IndexedDB).
import { Disk, Program } from "./wasi.js";
import { fill } from "./donnees.js";
let program, db = null, saving = Promise.resolve();

const open = () => new Promise((ok) => { try { const r = indexedDB.open("silverdoc-demo", 1); r.onupgradeneeded = () => r.result.createObjectStore("fichiers"); r.onsuccess = () => ok(r.result); r.onerror = r.onblocked = () => ok(null); } catch { ok(null); } });
const done = (t) => new Promise((ok, no) => { t.oncomplete = ok; t.onerror = t.onabort = () => no(t.error); });
async function load(disk) {
  if (!db) return false;
  const t = db.transaction("fichiers"), s = t.objectStore("fichiers"), k = s.getAllKeys(), v = s.getAll(); await done(t);
  if (!k.result.includes("@pret")) return false;
  k.result.forEach((p, i) => { if (p === "@cookies") program.jar = new Map(v.result[i]); else if (p !== "@pret") disk.put(p, v.result[i].data, v.result[i].mtime); });
  disk.changed.clear(); return true;
}
/** Enregistre en une seule fois ce qu'une demande a changé : la base n'est jamais gardée à moitié. */
function save() {
  const { disk } = program;
  if (!db || (!disk.changed.size && program.jarSaved === String([...program.jar]))) return;
  const list = [...disk.changed]; disk.changed.clear(); program.jarSaved = String([...program.jar]);
  const t = db.transaction("fichiers", "readwrite"), s = t.objectStore("fichiers");
  for (const p of list) { const n = disk.find(p); if (typeof n === "number") s.delete(p); else s.put({ data: n.kids ? null : n.data.slice(0, n.size), mtime: n.mtime }, p); }
  s.put([...program.jar], "@cookies"); s.put(1, "@pret");
  saving = done(t).catch((e) => { db = null; postMessage({ lost: String(e?.message || e) }); });
}
let timer = 0;
const later = () => { clearTimeout(timer); timer = setTimeout(save, 150); };

const actions = {
  async start({ wasm, texts }) {
    db = await open();
    const module = await WebAssembly.compile(wasm), log = (x) => console.info("SilverDoc :", x);
    program = new Program(module, new Disk(), log);
    let kept = false;
    try { kept = await load(program.disk); } catch (e) { console.warn(e); }
    if (!kept) { program.disk = new Disk(); fill(program, texts); save(); await saving; }
    program.start();
    return { kept, durable: !!db };
  },
  ask(m) { const r = program.ask({ ...m, body: new Uint8Array(m.body || 0) }); later(); return r; },
  read({ path }) { const n = program.disk.find(path); return { body: typeof n === "number" || n.kids ? null : n.data.slice(0, n.size) }; },
  folders() { return { list: [...program.disk.all()].filter(([p, d]) => !d && p.startsWith("Exemple Industrie")).map(([p]) => "/" + p) }; },
  async flush() { clearTimeout(timer); save(); await saving; return {}; },
  async reset() { clearTimeout(timer); await saving; if (db) { const t = db.transaction("fichiers", "readwrite"); t.objectStore("fichiers").clear(); await done(t); } program.disk.changed.clear(); db = null; return {}; },
};
let queue = Promise.resolve();
onmessage = ({ data: { id, act, ...m } }) => (queue = queue.then(() => actions[act](m)).then((r) => postMessage({ id, ...r }, r.body ? [r.body.buffer] : []), (e) => postMessage({ id, error: String(e?.message || e) })));
