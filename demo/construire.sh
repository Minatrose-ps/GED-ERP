#!/bin/bash
# Construit la démo : le code de SilverDoc tel quel, compilé pour le navigateur (voir README.md).
set -euo pipefail
D=$(cd "$(dirname "$0")" && pwd); W=${1:-$D/target/crate}; mkdir -p "$W"
rm -rf "$W/src" "$W/static" "$W/docs"; cp -r "$D/../src" "$D/../static" "$D/../docs" "$W/"; cp "$D/src/pont.rs" "$W/src/"
rm "$W"/static/tpl/*; cp "$D"/tpl/* "$W/static/tpl/" # images neutres, sans marque
cd "$W"
python3 - "$D" <<'P'
import re, sys, pathlib
D = sys.argv[1]
def sub(f, *pairs):
    p = pathlib.Path(f); s = p.read_text()
    for a, b in pairs:
        assert a in s, (f, a); s = s.replace(a, b)
    p.write_text(s)
sub("src/main.rs", ("#[tokio::main]\nasync fn main()", "#[cfg(any())]\nasync fn main()"), ("mod annotate;", "#[allow(dead_code)]\nmod annotate;\nmod pont;"))
pathlib.Path("src/main.rs").rename("src/lib.rs")
sub("src/comptes.rs", ("extract::{ConnectInfo, Path,", "extract::{Path,"), ("use rusqlite::{Connection, Opt", "use crate::pont::ConnectInfo;\nuse rusqlite::{Connection, Opt"))
sub("src/update.rs", ("self_replace::self_replace(&tmp)", "Err::<(), _>(std::io::Error::other(\"indisponible dans la démo\"))"))
sub("src/db.rs", ("std::thread::spawn(", "crate::pont::tout_de_suite("))
sub("src/fichiers.rs", ("std::thread::spawn(", "crate::pont::tout_de_suite("))
# Aucun nom réel dans la démo : société, sites et personnes d'exemple
for f in [*pathlib.Path("src").glob("*.rs"), *pathlib.Path("static").glob("*.*")]:
    if f.suffix not in (".rs", ".js", ".html", ".css"): continue
    s = f.read_text()
    for a, b in [("logo-hutchinson", "logo-societe"), ("logo-itpss", "logo-service"), ("Hutchinson S.A.", "Exemple Industrie"), ("Hutchinson", "Exemple Industrie"), ("CYCLING", "ATELIER"), ("DCI / BRI", "Atelier Nord"), ("Briare", "Atelier Nord"), ("Nicolas Pauporté", "Camille Durand"), ("N. Pauporté", "C. Durand"), ("Rodolphe Morin", "Alex Bernard"), ("Nicolas P.", "Camille D.")]: s = s.replace(a, b)
    f.write_text(s)
c = pathlib.Path(D, "../Cargo.toml").read_text()
c = re.sub(r'^axum = .*$', 'axum = { version = "0.8", default-features = false, features = ["form", "json", "matched-path", "original-uri", "query"] }\ntower = { version = "0.5", features = ["util"] }', c, flags=re.M)
c = re.sub(r'^tokio = .*$', f'tokio = {{ path = "{D}/tokio" }}', c, flags=re.M)
c = re.sub(r'^reqwest = .*$', f'reqwest = {{ path = "{D}/reqwest" }}', c, flags=re.M)
c = re.sub(r'^self-replace = .*\n', '', c, flags=re.M)
c = re.sub(r'\[build-dependencies\][\s\S]*', '', c)
c = c.replace('edition = "2024"\n', 'edition = "2024"\nbuild = false\n\n[lib]\ncrate-type = ["cdylib"]\n', 1).replace("opt-level = 3", 'opt-level = "s"')
c += "\n[workspace]\n"
pathlib.Path("Cargo.toml").write_text(c)
P
cp -n "$D/../Cargo.lock" . || true
Z=$(python3 -c "import ziglang,os;print(os.path.dirname(ziglang.__file__)+'/zig')")
mkdir -p outils
printf '#!/bin/bash\na=(); for x in "$@"; do case "$x" in --target=*) ;; *) a+=("$x");; esac; done\nexec "%s" cc -target wasm32-wasi "${a[@]}"\n' "$Z" > outils/cc
printf '#!/bin/bash\nexec "%s" ar "$@"\n' "$Z" > outils/ar; chmod +x outils/*
export CC_wasm32_wasip1="$W/outils/cc" AR_wasm32_wasip1="$W/outils/ar" CFLAGS_wasm32_wasip1="-fno-sanitize=all"
cargo build --release --target wasm32-wasip1

# ---------- Page web ----------
P=${2:-$D/target/page}; rm -rf "$P"; mkdir -p "$P/demo" "$P/tpl"
cp "$W"/static/*.* "$P/"; cp "$W"/static/tpl/* "$P/tpl/"; cp "$D"/web/* "$P/demo/"
cp "$W/target/wasm32-wasip1/release/silverdoc.wasm" "$P/demo/"
cp "$W/docs/exemple-doc-complete.json" "$P/demo/pages.json"; cp "$W/docs/exemple-erp-33-tables.json" "$P/demo/schema.json"
python3 - "$P" <<'F'
import pathlib, re, sys
P = pathlib.Path(sys.argv[1])
def sub(f, *pairs):
    p = P / f; s = p.read_text()
    for a, b in pairs:
        assert a in s, (f, a); s = s.replace(a, b)
    p.write_text(s)
for f in P.glob("*.js"):
    s = f.read_text()
    s = re.sub(r'from "/(\w)', r'from "./\1', s).replace('"/tpl/', '"./tpl/').replace("location.reload()", "demoRecharger()")
    f.write_text(s)
sub("demo/pages.json", ('"SilverCS (démo)"', '"SilverCS"'))
sub("maj.js", ('Pour le rouvrir, lancez SilverDoc depuis ${navigator.platform.startsWith("Mac") ? "le Launchpad ou le dossier Applications" : "le menu Démarrer ou le bureau"}.', "Dans la démo, rechargez la page pour le rouvrir."))
sub("print.html", ("async function waitImages(root) {", "async function waitImages(root) {\n  while (root.querySelector('img[data-api],img[data-wait]')) await new Promise((r) => setTimeout(r, 20)); // images fournies par la page"), ('<html lang="fr">', '<html lang="fr" data-apercu>'), ('href="/app.css"', 'href="app.css"'), ('<script type="module">', '<script src="demo/demo.js"></script>\n<script type="module">'), *[(f'"/{m}.js"', f'"./{m}.js"') for m in ("util", "viewer", "cdc")])
sub("index.html", ('href="/app.css"', 'href="app.css"'), ('href="/theme-doux.css"', 'href="theme-doux.css"'), ('src="/app.js"', 'src="app.js"'), ('src="/effects.js"', 'src="effects.js"'))
s = (P / "index.html").read_text()
s = re.sub(r"<title>.*?</title>", '<title>SilverDoc démo</title>\n<meta name="claude:search" content="Version de démonstration de SilverDoc, outil de documentation d\'un ERP. On y parcourt et modifie des pages, un schéma de base de données et un projet avec documents Word, sur des données fictives.">\n<link rel="stylesheet" href="demo/demo.css">\n<script src="demo/demo.js"></script>', s, count=1)
s = re.sub(r"(<body[^>]*>)", r'\1\n<div id="demo-attente"><b>SilverDoc</b><span>Version de démonstration</span><span id="demo-avance" role="status">Chargement…</span></div>', s, count=1)
(P / "index.html").write_text(s)
F
du -sh "$P"
