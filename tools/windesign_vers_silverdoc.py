#!/usr/bin/env python3
"""Convertit la documentation d'analyse Win'Design de SilverCS (export HTML « SILVER-CS V3 Net »)
en fichier d'import SilverDoc (format silverdoc-schema/1).

Usage : python3 windesign_vers_silverdoc.py "<dossier Base_CS_…>" silvercs-schema.json

Reprend : tables (libellé, description), champs (type, obligatoire, clé primaire, libellé,
description), clés étrangères déclarées, modules (diagrammes / sous-modèles), et déduit les
relations logiques non déclarées (colonne = clé primaire ou index unique d'une autre table,
colonnes « de rôle » comme CLICODLIV).
"""
import sys, re, glob, json, collections, os
from html.parser import HTMLParser
def log(*a): print(*a, file=sys.stderr)
D = sys.argv[1]
OUT = sys.argv[2] if len(sys.argv) > 2 else 'silvercs-schema.json'
class P(HTMLParser):
    def __init__(s):
        super().__init__(); s.rows=[]; s.row=None; s.cell=None; s.depth=0; s.href=None
    def handle_starttag(s,t,a):
        a=dict(a)
        if t=='tr': s.row=[]; s.rows.append(s.row)
        elif t=='td': s.cell=[a.get('class',''),'',[]]; s.row is not None and s.row.append(s.cell)
        elif t=='a' and s.cell is not None and a.get('href'): s.cell[2].append(a['href'])
        elif t=='br' and s.cell is not None: s.cell[1]+='\n'
    def handle_data(s,d):
        if s.cell is not None: s.cell[1]+=d
def rows_of(path):
    p=P(); p.feed(open(path,encoding='latin1').read()); return p.rows

def norm(s): return re.sub(r'\s+', ' ', s or '').strip()
def blk(s): return '\n'.join(l.strip() for l in (s or '').replace('\r', '').split('\n') if l.strip())
tables = {}; fkpages = []; diag = collections.Counter(); kinds = collections.Counter()
for f in sorted(glob.glob(os.path.join(D, '*.htm'))):
    rs = rows_of(f)
    rows = [[(c[0], c[1], c[2]) for c in r] for r in rs]
    first = next((r for r in rows if r and r[0][0] == 'table-title'), None)
    if not first or norm(first[0][1]) != 'Table': continue
    name = norm(first[1][1]) if len(first) > 1 else ''
    t = {'name': name, 'file': os.path.basename(f), 'alias': '', 'notes': '', 'cols': [], 'colinfo': {}, 'fks': [], 'diagrams': [], 'pk': [], 'idx': []}
    sec = None; pend = None; cur = None; fk = None; info = None; ix = None
    for r in rows:
        if not r: continue
        k0, v0 = r[0][0], norm(r[0][1])
        if k0 == 'table-title':
            sec = v0; info = None
            if sec == 'Attribut': cur = {'name': ''}; pend = 'col'
            elif sec == 'Clé étrangère': fk = {'name': '', 'pairs': []}; t['fks'].append(fk); pend = 'fk'
            elif sec == 'Index': ix = {'name': '', 'unique': False, 'cols': []}; pend = 'ix'
            else: pend = None
            continue
        if k0 == 'table-name' and pend:
            if pend == 'col': cur['name'] = v0; t['colinfo'][v0] = cur
            elif pend == 'ix': ix['name'] = v0; t['idx'].append(ix)
            else: fk['name'] = v0
            pend = None; continue
        if k0 == 'info-title': info = v0; continue
        txt = [norm(c[1]) for c in r]
        if sec == 'Description' and k0 == 'feature-heading':
            for i in range(0, len(r) - 1):
                h = norm(r[i][1])
                if r[i][0] == 'feature-heading' and r[i+1][0] == 'feature-detail':
                    if h == 'Alias': t['alias'] = norm(r[i+1][1])
                    if h == 'Texte bloc notes': t['notes'] = blk(r[i+1][1])
        elif sec == 'Clé primaire' and info == 'Composition' and k0 == 'feature-detail' and len(txt) >= 6:
            t['pk'].append(txt[0])
        elif sec == 'Attributs' and k0 == 'feature-detail' and len(txt) >= 8:
            t['cols'].append({'name': txt[0], 'O': txt[1] == 'X', 'flags': txt[2:5], 'type': txt[5], 'alias': txt[6], 'desc': txt[7]})
        elif sec == 'Attribut' and cur is not None:
            for i in range(0, len(r) - 1):
                if r[i][0] == 'feature-heading' and r[i+1][0] == 'feature-detail':
                    cur[norm(r[i][1])] = blk(r[i+1][1])
        elif sec == 'Clé étrangère' and fk is not None:
            if info == 'Intégrité':
                for i in range(0, len(r) - 1):
                    if r[i][0] == 'feature-heading' and r[i+1][0] == 'feature-detail':
                        fk[norm(r[i][1])] = norm(r[i+1][1])
            elif info == 'Jointure' and k0 == 'feature-detail':
                ref = txt[0]; key = txt[1]
                if '.' in ref: fk['pairs'].append((ref.split('.', 1)[0], ref.split('.', 1)[1], key))
        elif sec == 'Index' and ix is not None and ix['name']:
            if info == 'Description':
                for i in range(0, len(r) - 1):
                    if norm(r[i][1]) == 'Unique' and r[i+1][0] == 'feature-detail': ix['unique'] = norm(r[i+1][1]) == 'Oui'
            elif info == 'Composition' and k0 == 'feature-detail': ix['cols'].append(txt[0])
        elif sec == 'Diagrammes' and k0 == 'feature-detail':
            for c in r:
                v = norm(c[1]).lstrip('- ').strip()
                if v and v != '.': t['diagrams'].append(v); diag[v] += 1
    if name in tables: log('DOUBLON', name, file=sys.stderr)
    tables[name] = t
log(len(tables), 'tables')
log(sum(len(t['cols']) for t in tables.values()), 'colonnes')
log(sum(len(t['fks']) for t in tables.values()), 'FK', sum(1 for t in tables.values() for f in t['fks'] if not f['pairs']), 'FK sans jointure')
log('sans diagramme', sum(1 for t in tables.values() if not t['diagrams']))
log(diag.most_common(60))

T = dict(tables)
def ty(s): return re.sub(r'\s+', '', s or '')
def clean_alias(a, name):
    a = re.sub(r'^\(\s*' + re.escape(name) + r'\s*\)\s*', '', a or '').strip()
    return a
def clean_notes(n, name):
    n = (n or '').strip()
    n = re.sub(r'\s*\(\s*' + re.escape(name) + r'\s*\)\s*$', '', n).strip()
    return n
FAM = [  # (préfixe du nom de diagramme, couleurs)
    ('Ventes', ['#e5487f', '#d63c6b', '#f06292', '#c2185b', '#ec407a']),
    ('Achats', ['#9b51e0', '#7e3fc0']),
    ('Paramètres', ['#2e9e5b', '#43a047', '#66bb6a', '#7cb342', '#388e3c', '#558b2f', '#9ccc65', '#1b8a5a']),
    ('DT', ['#00897b', '#26a69a', '#00796b', '#4db6ac']),
    ('Stock', ['#2f9ce0', '#1e88e5']),
    ('O.F.', ['#f07c22', '#ef6c00']),
    ('Ordonnancement', ['#fb8c00']), ('Budget', ['#f4a100']), ('GMAO', ['#8d6e63']),
    ('Qualité', ['#d4a017']), ('Affaire', ['#3f51b5']), ('EDI', ['#5c6bc0']),
    ('Système', ['#607d8b', '#78909c']), ('Paramètres Qualité', ['#c0a000']),
]
diags = collections.Counter(d for t in T.values() for d in t['diagrams'][:1])
used = collections.defaultdict(int); colors = {}
for d, _ in sorted(diags.items()):
    fam = max((f for f in FAM if d.startswith(f[0])), key=lambda f: len(f[0]), default=None)
    pal = fam[1] if fam else ['#64748b']
    colors[d] = pal[used[fam[0] if fam else ''] % len(pal)]; used[fam[0] if fam else ''] += 1
# Ordre des modules : celui de l'arborescence de la documentation (wd_tree.htm), sinon alphabétique
order = []
for tree in glob.glob(os.path.join(D, '..', '*', 'wd_tree.htm')) + glob.glob(os.path.join(D, 'wd_tree.htm')):
    for m in re.findall(r'm_mlr\.gif" alt="([^"]+)"', open(tree, encoding='latin1').read()):
        m = m.strip()
        if m in diags and m not in order: order.append(m)
order += sorted(d for d in diags if d not in order)
log('ordre des modules', 'arborescence' if len(order) and order != sorted(diags) else 'alphabétique')
modules = [{'name': d, 'color': colors[d]} for d in order]
tables = []; inferred = []; skipped = []
for name in sorted(T):
    t = T[name]
    cols = []
    pkset = set(t['pk'])
    for c in t['cols']:
        info = t['colinfo'].get(c['name'], {})
        alias = (info.get('Alias') or c['alias'] or '').strip()
        desc = (info.get('Description') or c['desc'] or '').strip()
        notes = (info.get('Texte bloc notes') or '').strip()
        label = alias if alias and alias.lower() != c['name'].lower() else (desc.split('\n')[0][:60] if desc else '')
        full = desc
        if notes and notes.rstrip('. ') not in desc and desc.rstrip('. ') not in notes: full = (desc + '\n' + notes).strip()
        elif notes and len(notes) > len(desc): full = notes
        if info.get('Contraintes'): full = (full + '\nContraintes : ' + info['Contraintes']).strip()
        if info.get('Défaut') and info['Défaut'] not in ('0', ''): full = (full + f"\nValeur par défaut : {info['Défaut']}").strip()
        cols.append({'name': c['name'], 'type': ty(info.get('Type') or c['type']), 'nullable': (info.get('Obligatoire') or ('Oui' if c['O'] else 'Non')) != 'Oui',
                     'pk': c['flags'][0] == 'X' or c['name'] in pkset, 'label': label, 'description': full})
    names = {c['name'] for c in cols}
    fks = []
    for f in t['fks']:
        ref = f.get('Table mère', '')
        pairs = f['pairs']
        if not pairs and ref in T:
            mpk = T[ref]['pk'] or [c['name'] for c in T[ref]['cols'] if c['flags'][0] == 'X']
            if mpk and all(k in names for k in mpk):
                pairs = [(ref, k, k) for k in mpk]; inferred.append(f"{name} → {ref}")
        if not pairs or ref not in T: skipped.append(f"{name} → {ref} ({f['name']})"); continue
        fks.append({'name': f['name'] or f'FK_{ref}', 'columns': [p[2] for p in pairs], 'references': {'table': pairs[0][0], 'columns': [p[1] for p in pairs]}})
    others = t['diagrams'][1:]
    desc = clean_notes(t['notes'], name)
    if others: desc = (desc + '\nAussi dans : ' + ', '.join(others)).strip()
    tables.append({'name': name, 'module': t['diagrams'][0] if t['diagrams'] else '', 'label': clean_alias(t['alias'], name), 'description': desc, 'columns': cols, 'foreign_keys': fks, **({'also_in': others} if others else {})})
out = {'format': 'silverdoc-schema/1',
       'database': {'name': 'SILVERCS', 'engine': "Modèle Win'Design (SILVER-CS V3 Net)",
                    'description': "Base SilverCS complète, importée depuis la documentation d'analyse Win'Design « SILVER-CS V3 Net ». Types : A = alphanumérique, N = numérique, DEC = décimal (longueur, décimales), D = date, BOO = booléen."},
       'modules': modules, 'tables': tables}
log(len(tables), 'tables', sum(len(t['columns']) for t in tables), 'colonnes', sum(len(t['foreign_keys']) for t in tables), 'FK', len(modules), 'modules')
log('FK déduites', inferred); log('FK ignorées', skipped)
log('sans libellé table', sum(1 for t in tables if not t['label']), 'colonnes sans libellé', sum(1 for t in tables for c in t['columns'] if not c['label']))

# ---------- Relations logiques déduites des clés (PK ou index unique sur une seule colonne) ----------
GENERIC = {'NUMENR', 'STECOD'}
TT = {t['name']: t for t in tables}
ctype = {(t['name'], c['name']): c['type'] for t in tables for c in t['columns']}
masters = collections.defaultdict(set)
for name, raw in T.items():
    pk = [c['name'] for c in TT[name]['columns'] if c['pk']]
    keys = [pk] if len(pk) == 1 else []
    keys += [i['cols'] for i in raw['idx'] if i['unique'] and len(i['cols']) == 1]
    for k in keys:
        if k[0] not in GENERIC: masters[k[0]].add(name)
declared = collections.defaultdict(collections.Counter)
fkcols = set()
for t in tables:
    for f in t['foreign_keys']:
        fkcols.update((t['name'], c) for c in f['columns'])
        if len(f['columns']) == 1: declared[f['columns'][0]][f['references']['table']] += 1
rels = []; amb = collections.Counter(); per = collections.Counter()
for t in tables:
    for c in t['columns']:
        k = c['name']
        if k not in masters or (t['name'], k) in fkcols: continue
        cand = [m for m in masters[k] if m != t['name'] and ctype[(m, k)] == c['type']]
        if not cand: continue
        if len(cand) > 1:
            dec = declared.get(k)
            best = dec.most_common(1)[0] if dec else None
            if best and best[1] / sum(dec.values()) >= 0.8 and best[0] in cand and best[0] != t['name']: cand = [best[0]]
            else: amb[k] += 1; continue
        m = cand[0]
        rels.append({'from_table': t['name'], 'from_columns': [k], 'to_table': m, 'to_columns': [k], 'cardinality': 'n-1',
                     'description': f"Déduite du modèle : {k} identifie une ligne de {m} ({TT[m]['label']})."})
        per[f'{k}→{m}'] += 1
# Colonnes « de rôle » : clé + suffixe ou préfixe court (CLICODLIV = client livré, AFFCLICOD…)
done = {(r['from_table'], r['from_columns'][0]) for r in rels}
uniq_master = {k: next(iter(v)) for k, v in masters.items() if len(v) == 1 and len(k) >= 6}
for k in [k for k, v in masters.items() if len(v) > 1 and len(k) >= 6 and declared.get(k)]:
    best = declared[k].most_common(1)[0]
    if best[1] / sum(declared[k].values()) >= 0.8: uniq_master[k] = best[0]
role = collections.Counter()
for t in tables:
    for c in t['columns']:
        n = c['name']
        if (t['name'], n) in done or (t['name'], n) in fkcols or n in masters: continue
        hits = [k for k in uniq_master if len(n) - len(k) in (1, 2, 3, 4) and (n.startswith(k) or n.endswith(k))]
        if len(hits) != 1: continue
        k = hits[0]; m = uniq_master[k]
        if m == t['name'] or ctype[(m, k)] != c['type']: continue
        rels.append({'from_table': t['name'], 'from_columns': [n], 'to_table': m, 'to_columns': [k], 'cardinality': 'n-1',
                     'description': f"Déduite du modèle : {n} ({c['label'] or 'rôle'}) contient un {k} de {m} ({TT[m]['label']})."})
        role[f'{k}→{m}'] += 1
log(sum(role.values()), 'relations de rôle', role.most_common(20))
out['relations'] = rels
log(len(rels), 'relations logiques déduites'); log(per.most_common(25)); log('ambiguës ignorées', amb.most_common(12))

json.dump(out, open(OUT, 'w', encoding='utf-8'), ensure_ascii=False, indent=1)
log('Fichier écrit :', OUT)
