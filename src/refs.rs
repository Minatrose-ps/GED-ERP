//! Extraction des références `[[type:cible]]` contenues dans une page.
use serde_json::Value;

pub const REF_KINDS: &[&str] = &["ve", "param", "menu", "prog", "ecran", "procedure", "page", "table", "db"];

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Ref {
    pub kind: String,
    pub target: String,
    pub usage: String,
}

/// Trouve toutes les occurrences `[[kind:cible]]` ou `[[kind:cible|libellé]]` d'un texte.
pub fn scan_text(s: &str, out: &mut Vec<Ref>) {
    let mut rest = s;
    while let Some(start) = rest.find("[[") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("]]") else { break };
        let inner = &after[..end];
        if let Some((k, target)) = inner.split_once(':') {
            let k = k.trim().to_lowercase();
            let target = target.split('|').next().unwrap_or("").trim();
            if REF_KINDS.contains(&k.as_str()) && !target.is_empty() {
                out.push(Ref { kind: k, target: target.to_string(), usage: String::new() });
            }
        }
        rest = &after[end + 2..];
    }
}

fn scan_value(v: &Value, out: &mut Vec<Ref>) {
    match v {
        Value::String(s) => scan_text(s, out),
        Value::Array(a) => a.iter().for_each(|x| scan_value(x, out)),
        Value::Object(o) => o.values().for_each(|x| scan_value(x, out)),
        _ => {}
    }
}

/// Toutes les références d'un contenu de page (texte, dépendances déclarées, colonnes des champs).
pub fn extract(content: &Value) -> Vec<Ref> {
    let mut out = Vec::new();
    if let Some(blocks) = content.get("blocks") {
        scan_value(blocks, &mut out);
        if let Some(arr) = blocks.as_array() {
            for b in arr {
                if b.get("type").and_then(Value::as_str) == Some("field") {
                    if let Some(c) = b.get("column").and_then(Value::as_str) {
                        if !c.trim().is_empty() {
                            out.push(Ref { kind: "table".into(), target: c.trim().into(), usage: "champ".into() });
                        }
                    }
                }
            }
        }
    }
    if let Some(meta) = content.get("meta") {
        if let Some(deps) = meta.get("deps").and_then(Value::as_array) {
            for d in deps {
                let kind = d.get("kind").and_then(Value::as_str).unwrap_or("").to_lowercase();
                let code = d.get("code").and_then(Value::as_str).unwrap_or("").trim();
                if REF_KINDS.contains(&kind.as_str()) && !code.is_empty() {
                    out.push(Ref { kind, target: code.into(), usage: d.get("note").and_then(Value::as_str).unwrap_or("").into() });
                }
            }
        }
        if let Some(tables) = meta.get("tables").and_then(Value::as_array) {
            for d in tables {
                let table = d.get("table").and_then(Value::as_str).unwrap_or("").trim();
                if !table.is_empty() {
                    out.push(Ref { kind: "table".into(), target: table.into(), usage: d.get("usage").and_then(Value::as_str).unwrap_or("").into() });
                }
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|r| seen.insert((r.kind.clone(), r.target.to_uppercase(), r.usage.clone())));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scan() {
        let mut v = vec![];
        scan_text("Voir [[ve:CLI_DEV]] et [[table:CLIENT.CODE|code]] mais pas [[foo:bar]] [[x", &mut v);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].target, "CLI_DEV");
        assert_eq!(v[1].target, "CLIENT.CODE");
    }
}
