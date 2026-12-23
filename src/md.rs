//! Conversion Markdown -> blocs SilverDoc (utilisé par l'import Copilot et « Coller du Markdown »),
//! et découpage du texte « markdown léger » des blocs en segments pour les exports.
use serde_json::{Value, json};

pub struct IdGen(pub usize, pub String);
impl IdGen {
    pub fn next(&mut self) -> String {
        self.0 += 1;
        format!("{}{}", self.1, self.0)
    }
}

fn callout_variant(tag: &str) -> &'static str {
    match tag.to_uppercase().as_str() {
        "WARNING" | "WARN" | "ATTENTION" | "CAUTION" => "warn",
        "DANGER" | "IMPORTANT" | "ERROR" => "danger",
        "TIP" | "ASTUCE" | "CONSEIL" => "tip",
        _ => "info",
    }
}

fn is_table_sep(line: &str) -> bool {
    let l = line.trim();
    l.starts_with('|') && l.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

fn split_row(line: &str) -> Vec<String> {
    let mut l = line.trim();
    l = l.strip_prefix('|').unwrap_or(l);
    if !l.ends_with("\\|") { l = l.strip_suffix('|').unwrap_or(l); }
    // Une barre protégée (\|) ou dans un lien [[prog:X|libellé]] ne sépare pas deux cellules
    let (mut cells, mut cell, mut link) = (vec![], String::new(), false);
    let mut it = l.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\\' if it.peek() == Some(&'|') => { it.next(); cell.push('|'); }
            '|' if !link => cells.push(std::mem::take(&mut cell).trim().to_string()),
            _ => {
                cell.push(c);
                if cell.ends_with("[[") { link = it.clone().collect::<String>().contains("]]"); } else if cell.ends_with("]]") { link = false; }
            }
        }
    }
    cells.push(cell.trim().to_string());
    cells
}

pub fn to_blocks(md: &str, ids: &mut IdGen) -> Vec<Value> {
    let lines: Vec<&str> = md.lines().collect();
    let mut blocks = Vec::new();
    let mut para: Vec<String> = Vec::new();
    let flush = |para: &mut Vec<String>, blocks: &mut Vec<Value>, ids: &mut IdGen| {
        if !para.is_empty() {
            let text = para.join("\n").trim().to_string();
            if !text.is_empty() {
                blocks.push(json!({"id": ids.next(), "type": "text", "text": text}));
            }
            para.clear();
        }
    };
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            flush(&mut para, &mut blocks, ids);
            let lang = trimmed.trim_start_matches('`').trim().to_string();
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                code.push(lines[i]);
                i += 1;
            }
            blocks.push(json!({"id": ids.next(), "type": "code", "lang": lang, "text": code.join("\n")}));
            i += 1;
            continue;
        }
        if trimmed.is_empty() {
            flush(&mut para, &mut blocks, ids);
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('#') {
            let level = 1 + rest.chars().take_while(|c| *c == '#').count();
            if rest.chars().nth(level - 1).map(|c| c == ' ').unwrap_or(false) {
                flush(&mut para, &mut blocks, ids);
                let text = rest[level - 1..].trim();
                blocks.push(json!({"id": ids.next(), "type": "heading", "level": level.min(3), "text": text}));
                i += 1;
                continue;
            }
        }
        // Capture d'écran placée dans le fil du texte : ligne seule « [[capture:ID]] » ou « [[capture:ID|légende]] »
        if let Some(inner) = trimmed.strip_prefix("[[capture:").and_then(|r| r.strip_suffix("]]")) {
            flush(&mut para, &mut blocks, ids);
            let (id, caption) = inner.split_once('|').map(|(a, b)| (a.trim(), b.trim())).unwrap_or((inner.trim(), ""));
            blocks.push(json!({"id": ids.next(), "type": "screenshot", "ref": id, "image_id": null, "caption": caption, "zones": []}));
            i += 1;
            continue;
        }
        if trimmed == "---" || trimmed == "***" {
            flush(&mut para, &mut blocks, ids);
            blocks.push(json!({"id": ids.next(), "type": "divider"}));
            i += 1;
            continue;
        }
        if trimmed.starts_with('>') {
            flush(&mut para, &mut blocks, ids);
            let mut body = Vec::new();
            while i < lines.len() && lines[i].trim().starts_with('>') {
                body.push(lines[i].trim().trim_start_matches('>').trim().to_string());
                i += 1;
            }
            let mut variant = "info";
            if let Some(first) = body.first() {
                if first.starts_with("[!") {
                    if let Some(end) = first.find(']') {
                        variant = callout_variant(&first[2..end]);
                        let remain = first[end + 1..].trim().to_string();
                        body[0] = remain;
                    }
                }
            }
            let text = body.join("\n").trim().to_string();
            blocks.push(json!({"id": ids.next(), "type": "callout", "variant": variant, "text": text}));
            continue;
        }
        if trimmed.starts_with('|') && i + 1 < lines.len() && is_table_sep(lines[i + 1]) {
            flush(&mut para, &mut blocks, ids);
            let mut rows = vec![split_row(trimmed)];
            i += 2;
            while i < lines.len() && lines[i].trim().starts_with('|') {
                rows.push(split_row(lines[i]));
                i += 1;
            }
            let w = rows.iter().map(Vec::len).max().unwrap_or(1);
            for r in rows.iter_mut() {
                r.resize(w, String::new());
            }
            blocks.push(json!({"id": ids.next(), "type": "table", "header": true, "rows": rows}));
            continue;
        }
        // Les listes "* " sont normalisées en "- "
        let normalized = if let Some(r) = trimmed.strip_prefix("* ") { format!("- {r}") } else { line.trim_end().to_string() };
        para.push(normalized);
        i += 1;
    }
    flush(&mut para, &mut blocks, ids);
    blocks
}

/// Segment de texte inline pour les exports.
#[derive(Debug, Clone, PartialEq)]
pub enum Seg {
    Text { text: String, bold: bool, italic: bool },
    Code(String),
    Ref { kind: String, target: String, label: String },
    Link { text: String, url: String },
}

/// Découpe une ligne de markdown léger : **gras**, *italique*, `code`, [[ref]], [texte](url).
pub fn inline(s: &str) -> Vec<Seg> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let (mut bold, mut italic) = (false, false);
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    let push_buf = |buf: &mut String, out: &mut Vec<Seg>, bold: bool, italic: bool| {
        if !buf.is_empty() {
            out.push(Seg::Text { text: std::mem::take(buf), bold, italic });
        }
    };
    let find = |from: usize, pat: &str| -> Option<usize> {
        let p: Vec<char> = pat.chars().collect();
        (from..chars.len()).find(|&k| chars[k..].starts_with(&p))
    };
    while i < chars.len() {
        let c = chars[i];
        if c == '[' && chars.get(i + 1) == Some(&'[') {
            if let Some(end) = find(i + 2, "]]") {
                let inner: String = chars[i + 2..end].iter().collect();
                if let Some((k, t)) = inner.split_once(':') {
                    let (target, label) = match t.split_once('|') {
                        Some((a, b)) => (a.trim().to_string(), b.trim().to_string()),
                        None => (t.trim().to_string(), t.trim().to_string()),
                    };
                    push_buf(&mut buf, &mut out, bold, italic);
                    out.push(Seg::Ref { kind: k.trim().to_lowercase(), target, label });
                    i = end + 2;
                    continue;
                }
            }
        }
        if c == '[' {
            if let Some(mid) = find(i + 1, "](") {
                if let Some(end) = find(mid + 2, ")") {
                    let text: String = chars[i + 1..mid].iter().collect();
                    if !text.contains('[') {
                        push_buf(&mut buf, &mut out, bold, italic);
                        out.push(Seg::Link { text, url: chars[mid + 2..end].iter().collect() });
                        i = end + 1;
                        continue;
                    }
                }
            }
        }
        if c == '`' {
            if let Some(end) = find(i + 1, "`") {
                push_buf(&mut buf, &mut out, bold, italic);
                out.push(Seg::Code(chars[i + 1..end].iter().collect()));
                i = end + 1;
                continue;
            }
        }
        if c == '*' && chars.get(i + 1) == Some(&'*') {
            push_buf(&mut buf, &mut out, bold, italic);
            bold = !bold;
            i += 2;
            continue;
        }
        if c == '*' {
            push_buf(&mut buf, &mut out, bold, italic);
            italic = !italic;
            i += 1;
            continue;
        }
        buf.push(c);
        i += 1;
    }
    push_buf(&mut buf, &mut out, bold, italic);
    out
}

/// Une ligne de paragraphe : type de liste éventuel + contenu.
pub enum Line<'a> {
    Bullet(&'a str),
    Numbered(&'a str),
    Plain(&'a str),
}

pub fn classify(line: &str) -> Line<'_> {
    let t = line.trim_start();
    if let Some(r) = t.strip_prefix("- ") {
        return Line::Bullet(r);
    }
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 && t[digits..].starts_with(". ") {
        return Line::Numbered(&t[digits + 2..]);
    }
    Line::Plain(line)
}

/// Texte brut (sans balises) d'un markdown léger, pour Excel et la recherche.
pub fn plain(s: &str) -> String {
    inline(s)
        .into_iter()
        .map(|seg| match seg {
            Seg::Text { text, .. } => text,
            Seg::Code(c) => c,
            Seg::Ref { label, .. } => label,
            Seg::Link { text, .. } => text,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn table_cells_with_bars() {
        assert_eq!(split_row("| a | [[prog:X|Libellé]] | b \\| c |"), ["a", "[[prog:X|Libellé]]", "b | c"]);
        assert_eq!(split_row("| [[ouvert | b | |"), ["[[ouvert", "b", ""]);
    }

    #[test]
    fn md_blocks() {
        let md = "# Titre\nIntro **gras**\n- a\n- b\n\n> [!WARNING] Attention\n> suite\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n```sql\nSELECT 1\n```\n";
        let b = to_blocks(md, &mut IdGen(0, "x".into()));
        let types: Vec<_> = b.iter().map(|x| x["type"].as_str().unwrap().to_string()).collect();
        assert_eq!(types, ["heading", "text", "callout", "table", "code"]);
        assert_eq!(b[2]["variant"], "warn");
        assert_eq!(b[2]["text"], "Attention\nsuite");
        assert_eq!(b[3]["rows"][1][1], "2");
    }
    #[test]
    fn inline_parse() {
        let s = inline("a **b** *c* `d` [[ve:X|Libellé]] [lien](http://x)");
        assert!(matches!(&s[1], Seg::Text { bold: true, .. }));
        assert!(s.iter().any(|x| matches!(x, Seg::Ref { kind, label, .. } if kind == "ve" && label == "Libellé")));
        assert!(s.iter().any(|x| matches!(x, Seg::Link { url, .. } if url == "http://x")));
        assert_eq!(plain("**a** [[ve:B]]"), "a B");
    }
}
