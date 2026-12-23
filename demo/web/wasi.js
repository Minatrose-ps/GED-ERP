// Système de fichiers en mémoire et appels système (WASI) dont SilverDoc a besoin. Sert dans la page et dans construire-donnees.mjs.
const E = { BADF: 8, EXIST: 20, INVAL: 28, ISDIR: 31, NOENT: 44, NOTDIR: 54, NOTEMPTY: 55 };
const now = () => BigInt(Date.now()) * 1000000n;
const parts = (p) => { const r = []; for (const x of p.split("/")) { if (x === "..") r.pop(); else if (x && x !== ".") r.push(x); } return r; };

/** Fichiers et dossiers en mémoire. `changed` retient les chemins à enregistrer. */
export class Disk {
  constructor() { this.ino = 1n; this.root = this.dir(); this.changed = new Set(); }
  dir(m) { return { kids: new Map(), mtime: m ?? now(), ino: this.ino++ }; }
  file(data = new Uint8Array(0), m) { return { data, size: data.length, mtime: m ?? now(), ino: this.ino++ }; }
  find(path) { let n = this.root; for (const x of parts(path)) { if (!n.kids) return E.NOTDIR; n = n.kids.get(x); if (!n) return E.NOENT; } return n; }
  /** Dossier parent et nom. */
  at(path) { const p = parts(path), name = p.pop(); if (!name) return E.INVAL; const d = this.find(p.join("/")); return typeof d === "number" ? d : d.kids ? { d, name, path: [...p, name].join("/") } : E.NOTDIR; }
  put(path, data, mtime) {
    let n = this.root; const p = parts(path), name = p.pop();
    for (const x of p) { if (!n.kids.has(x)) n.kids.set(x, this.dir(mtime)); n = n.kids.get(x); }
    n.kids.set(name, data ? this.file(data, mtime) : this.dir(mtime)); this.changed.add([...p, name].join("/"));
  }
  /** Tout le contenu : [chemin, données ou null pour un dossier, date]. */
  *all(n = this.root, path = "") { for (const [k, v] of n.kids) { const p = path ? `${path}/${k}` : k; yield [p, v.kids ? null : v.data.slice(0, v.size), v.mtime]; if (v.kids) yield* this.all(v, p); } }
  touch(path) { this.changed.add(parts(path).join("/")); }
}
function room(f, size) { if (f.data.length < size) { const d = new Uint8Array(Math.max(size, f.data.length * 1.5 | 0, 4096)); d.set(f.data.subarray(0, f.size)); f.data = d; } }

export function wasi(disk, env, log) {
  let mem, view; const td = new TextDecoder(), te = new TextEncoder();
  const V = () => (view?.buffer === mem.buffer ? view : (view = new DataView(mem.buffer))), B = (p, n) => new Uint8Array(mem.buffer, p, n), S = (p, n) => td.decode(B(p, n));
  const fds = new Map([[3, { node: disk.root, path: "" }]]); let next = 4;
  const vars = Object.entries(env).map(([k, v]) => te.encode(`${k}=${v}\0`));
  const full = (fd, p, n) => `${fds.get(fd)?.path ?? ""}/${S(p, n)}`;
  const stat = (n, p) => { const v = V(); B(p, 64).fill(0); v.setBigUint64(p + 8, n.ino, true); v.setUint8(p + 16, n.kids ? 3 : 4); v.setBigUint64(p + 24, 1n, true); v.setBigUint64(p + 32, BigInt(n.size || 0), true); for (const o of [40, 48, 56]) v.setBigUint64(p + o, n.mtime, true); return 0; };
  const iov = (p, n) => Array.from({ length: n }, (_, i) => [V().getUint32(p + i * 8, true), V().getUint32(p + i * 8 + 4, true)]);
  const calls = {
    random_get(p, n) { for (let i = 0; i < n; i += 65536) crypto.getRandomValues(B(p + i, Math.min(65536, n - i))); return 0; },
    environ_sizes_get(c, s) { V().setUint32(c, vars.length, true); V().setUint32(s, vars.reduce((a, x) => a + x.length, 0), true); return 0; },
    environ_get(t, p) { for (const x of vars) { V().setUint32(t, p, true); B(p, x.length).set(x); t += 4; p += x.length; } return 0; },
    clock_time_get(id, _r, p) { V().setBigUint64(p, id === 0 ? now() : BigInt(Math.round(performance.now() * 1e6)), true); return 0; },
    fd_close(fd) { return fds.delete(fd) ? 0 : E.BADF; },
    fd_fdstat_get(fd, p) { const f = fds.get(fd); if (!f && fd > 2) return E.BADF; B(p, 24).fill(0); V().setUint8(p, !f ? 2 : f.node.kids ? 3 : 4); V().setUint16(p + 2, f?.append ? 1 : 0, true); V().setBigUint64(p + 8, (1n << 30n) - 1n, true); V().setBigUint64(p + 16, (1n << 30n) - 1n, true); return 0; },
    fd_fdstat_set_flags(fd, x) { const f = fds.get(fd); if (!f) return E.BADF; f.append = !!(x & 1); return 0; },
    fd_filestat_get(fd, p) { const f = fds.get(fd); if (!f) { if (fd > 2) return E.BADF; B(p, 64).fill(0); V().setUint8(p + 16, 2); return 0; } return stat(f.node, p); },
    fd_filestat_set_size(fd, n) { const f = fds.get(fd); if (!f) return E.BADF; n = Number(n); room(f.node, n); if (n < f.node.size) f.node.data.fill(0, n, f.node.size); f.node.size = n; f.node.mtime = now(); disk.touch(f.path); return 0; },
    fd_prestat_get(fd, p) { if (fd !== 3) return E.BADF; V().setUint8(p, 0); V().setUint32(p + 4, 1, true); return 0; },
    fd_prestat_dir_name(_fd, p) { B(p, 1)[0] = 47; return 0; },
    fd_read(fd, p, n, out) { const f = fds.get(fd); if (!f) return E.BADF; if (f.node.kids) return E.ISDIR; let t = 0; for (const [b, l] of iov(p, n)) { const k = Math.max(0, Math.min(l, f.node.size - f.pos)); B(b, k).set(f.node.data.subarray(f.pos, f.pos + k)); f.pos += k; t += k; if (k < l) break; } V().setUint32(out, t, true); return 0; },
    fd_write(fd, p, n, out) {
      let t = 0; const f = fds.get(fd);
      if (!f) { if (fd > 2) return E.BADF; let s = ""; for (const [b, l] of iov(p, n)) { s += S(b, l); t += l; } if (s.trim()) log(s.trim()); }
      else for (const [b, l] of iov(p, n)) { const x = f.node; if (f.append) f.pos = x.size; room(x, f.pos + l); x.data.set(B(b, l), f.pos); f.pos += l; x.size = Math.max(x.size, f.pos); x.mtime = now(); disk.touch(f.path); t += l; }
      V().setUint32(out, t, true); return 0;
    },
    fd_seek(fd, off, how, out) { const f = fds.get(fd); if (!f) return E.BADF; const p = Number(off) + (how === 0 ? 0 : how === 1 ? f.pos : f.node.size); if (p < 0) return E.INVAL; f.pos = p; V().setBigUint64(out, BigInt(p), true); return 0; },
    fd_sync() { return 0; },
    fd_readdir(fd, p, len, cookie, out) {
      const f = fds.get(fd); if (!f?.node.kids) return E.NOTDIR; let t = 0;
      if (!cookie || !f.list) f.list = [...f.node.kids]; // liste figée au début de la lecture
      for (let i = Number(cookie); i < f.list.length && t < len; i++) {
        const [name, n] = f.list[i], nm = te.encode(name), d = new Uint8Array(24 + nm.length), v = new DataView(d.buffer);
        v.setBigUint64(0, BigInt(i + 1), true); v.setBigUint64(8, n.ino, true); v.setUint32(16, nm.length, true); v.setUint8(20, n.kids ? 3 : 4); d.set(nm, 24);
        const k = Math.min(d.length, len - t); B(p + t, k).set(d.subarray(0, k)); t += k;
      }
      V().setUint32(out, t, true); return 0;
    },
    path_create_directory(fd, p, n) { const a = disk.at(full(fd, p, n)); if (typeof a === "number") return a; if (a.d.kids.has(a.name)) return E.EXIST; a.d.kids.set(a.name, disk.dir()); a.d.mtime = now(); disk.touch(a.path); return 0; },
    path_filestat_get(fd, _f, p, n, out) { const x = disk.find(full(fd, p, n)); return typeof x === "number" ? x : stat(x, out); },
    path_filestat_set_times(fd, _f, p, n, _a, m, fl) { const s = full(fd, p, n), x = disk.find(s); if (typeof x === "number") return x; if (fl & 4) x.mtime = BigInt.asUintN(64, m); else if (fl & 8) x.mtime = now(); disk.touch(s); return 0; },
    path_open(fd, _d, p, n, of, _rb, _ri, ff, out) {
      const s = full(fd, p, n); let x = disk.find(s), path = parts(s).join("/");
      if (x === E.NOENT && of & 1) { const a = disk.at(s); if (typeof a === "number") return a; x = disk.file(); a.d.kids.set(a.name, x); a.d.mtime = now(); disk.touch(path); }
      else if (typeof x === "number") return x; else if (of & 1 && of & 4) return E.EXIST;
      if (of & 2 && !x.kids) return E.NOTDIR;
      if (of & 8 && !x.kids) { x.data = new Uint8Array(0); x.size = 0; x.mtime = now(); disk.touch(path); }
      fds.set(next, { node: x, path, pos: 0, append: !!(ff & 1) }); V().setUint32(out, next++, true); return 0;
    },
    path_readlink() { return E.INVAL; },
    path_remove_directory(fd, p, n) { const a = disk.at(full(fd, p, n)); if (typeof a === "number") return a; const x = a.d.kids.get(a.name); if (!x) return E.NOENT; if (!x.kids) return E.NOTDIR; if (x.kids.size) return E.NOTEMPTY; a.d.kids.delete(a.name); disk.touch(a.path); return 0; },
    path_unlink_file(fd, p, n) { const a = disk.at(full(fd, p, n)); if (typeof a === "number") return a; const x = a.d.kids.get(a.name); if (!x) return E.NOENT; if (x.kids) return E.ISDIR; a.d.kids.delete(a.name); a.d.mtime = now(); disk.touch(a.path); return 0; },
    path_rename(fd, p, n, fd2, p2, n2) {
      const a = disk.at(full(fd, p, n)), b = disk.at(full(fd2, p2, n2)); if (typeof a === "number") return a; if (typeof b === "number") return b;
      const x = a.d.kids.get(a.name), y = b.d.kids.get(b.name); if (!x) return E.NOENT;
      if (y && y !== x) { if (y.kids && !x.kids) return E.ISDIR; if (!y.kids && x.kids) return E.NOTDIR; if (y.kids?.size) return E.NOTEMPTY; }
      const mark = (q, z) => { disk.touch(q); if (z.kids) for (const [k, v] of z.kids) mark(`${q}/${k}`, v); };
      mark(a.path, x); a.d.kids.delete(a.name); b.d.kids.set(b.name, x); mark(b.path, x); a.d.mtime = b.d.mtime = now();
      for (const f of fds.values()) if (f.path === a.path || f.path.startsWith(a.path + "/")) f.path = b.path + f.path.slice(a.path.length);
      return 0;
    },
    poll_oneoff(i, o, n, out) { for (let k = 0; k < n; k++) { B(o + k * 32, 32).fill(0); V().setBigUint64(o + k * 32, V().getBigUint64(i + k * 48, true), true); } V().setUint32(out, n, true); return 0; },
    proc_exit(c) { throw new Error(`arrêt du programme (code ${c})`); },
  };
  return { imports: { wasi_snapshot_preview1: calls }, use: (m) => (mem = m) };
}

/** Le programme SilverDoc : `ask` lui passe une demande HTTP et rend sa réponse. */
export class Program {
  constructor(module, disk, log = () => {}) { Object.assign(this, { module, disk, log, jar: new Map() }); }
  start() {
    const w = wasi(this.disk, { HOME: "/Mac", SILVERDOC_DATA: "/SilverDoc", TMPDIR: "/tmp", OneDriveCommercial: "/OneDrive - Exemple Industrie", USERPROFILE: "/" }, this.log);
    this.x = new WebAssembly.Instance(this.module, w.imports).exports; w.use(this.x.memory);
    this.x._initialize(); this.x.demarrer();
  }
  ask({ method = "GET", url, headers = {}, body = new Uint8Array(0) }) {
    if (!this.x) this.start();
    const h = { ...headers }; if (this.jar.size) h.cookie = [...this.jar].map(([k, v]) => `${k}=${v}`).join("; ");
    const head = new TextEncoder().encode(JSON.stringify({ method, url, headers: h })), n = 4 + head.length + body.length;
    try {
      const p = this.x.reserver(n), m = new Uint8Array(this.x.memory.buffer, p, n);
      new DataView(this.x.memory.buffer).setUint32(p, head.length, true); m.set(head, 4); m.set(body, 4 + head.length);
      const len = this.x.demander(p, n), r = new Uint8Array(this.x.memory.buffer, this.x.reponse(), len).slice(), k = 4 + new DataView(r.buffer).getUint32(0, true);
      const { status, headers: hs } = JSON.parse(new TextDecoder().decode(r.subarray(4, k)));
      for (const [a, b] of hs) if (a === "set-cookie") { const [kv, ...at] = b.split(";"), i = kv.indexOf("="); if (at.some((x) => /max-age=0\b/i.test(x))) this.jar.delete(kv.slice(0, i)); else this.jar.set(kv.slice(0, i), kv.slice(i + 1)); }
      return { status, headers: hs.filter(([a]) => a !== "set-cookie"), body: r.slice(k) };
    } catch (e) {
      this.x = null; this.log(`Erreur interne : ${e.message}`); // relancé à la prochaine demande, les fichiers sont gardés
      return { status: 500, headers: [["content-type", "application/json"]], body: new TextEncoder().encode(JSON.stringify({ error: "Erreur interne de SilverDoc" })) };
    }
  }
}
