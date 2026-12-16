//! Exports Word (.docx), Excel (.xlsx) et PDF (via le navigateur Edge/Chrome installé).
use crate::annotate::annotate;
use crate::api::{AppError, AppState, R, bad, load_image, not_found, page_row, resolve_page, resolve_table};
use crate::md::{Line, Seg, classify, inline, plain};
use axum::{
    Router,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use docx_rs::*;
use rusqlite::Connection;
use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Image, Workbook, Worksheet};
use serde_json::{Value, json};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/export/page/{id}/{fmt}", get(export_page))
        .route("/api/export/space/{id}/{fmt}", get(export_space))
        .route("/api/export/db/{id}/xlsx", get(export_db))
        .route("/api/pages/{id}/shot/{block}", get(annotated_shot))
}

pub fn kind_label(k: &str) -> &'static str {
    match k {
        "menu" => "Menu",
        "prog" => "Programme",
        "ve" => "Variable d'environnement",
        "param" => "Table de paramétrage",
        "ecran" => "Écran",
        "procedure" => "Procédure",
        "dossier" => "Dossier",
        "table" => "Table BDD",
        "db" => "Schéma BDD",
        "page" => "Page",
        _ => "Page",
    }
}
fn kind_color(k: &str) -> &'static str {
    match k {
        "ve" => "C2410C",
        "param" => "7E22CE",
        "menu" => "0369A1",
        "prog" => "15803D",
        "ecran" => "0F766E",
        "procedure" => "A16207",
        "table" => "BE185D",
        "db" => "4338CA",
        "zone" => "E11D48",
        _ => "475569",
    }
}

// ---------- Préparation commune ----------

/// Une page prête à exporter, avec son niveau dans l'arborescence.
struct ExportPage {
    page: Value,
    depth: usize,
}

fn space_pages(c: &Connection, space: i64) -> R<Vec<ExportPage>> {
    let mut st = c.prepare("SELECT id, parent_id FROM pages WHERE space_id=?1 AND is_template=0 ORDER BY position, title")?;
    let rows: Vec<(i64, Option<i64>)> = st.query_map([space], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let mut out = vec![];
    fn walk(c: &Connection, rows: &[(i64, Option<i64>)], parent: Option<i64>, depth: usize, out: &mut Vec<ExportPage>) -> R<()> {
        for (id, p) in rows.iter().filter(|(_, p)| *p == parent) {
            let _ = p;
            let mut sub = depth + 1;
            if let Some(page) = page_row(c, *id)? {
                // Les pages rangées dans un dossier gardent le niveau du dossier (chapitres)
                if page["kind"] == "dossier" {
                    sub = depth;
                }
                out.push(ExportPage { page, depth });
            }
            walk(c, rows, Some(*id), sub, out)?;
        }
        Ok(())
    }
    walk(c, &rows, None, 0, &mut out)?;
    Ok(out)
}

/// Un dossier et tout ce qui est rangé dedans (export d'un dossier).
fn folder_pages(c: &Connection, folder: Value) -> R<Vec<ExportPage>> {
    let id = folder["id"].as_i64().unwrap_or(0);
    let space = folder["space_id"].as_i64().unwrap_or(0);
    let all = space_pages(c, space)?;
    let start = all.iter().position(|e| e.page["id"].as_i64() == Some(id));
    let mut out = vec![];
    if let Some(i) = start {
        let d0 = all[i].depth;
        out.push(ExportPage { page: folder, depth: 0 });
        for e in all.into_iter().skip(i + 1).take_while(|e| is_inside(c, e.page["id"].as_i64().unwrap_or(0), id)) {
            let depth = e.depth - d0;
            out.push(ExportPage { page: e.page, depth });
        }
    }
    Ok(out)
}

fn is_inside(c: &Connection, mut id: i64, folder: i64) -> bool {
    while let Ok(Some(p)) = c.query_row("SELECT parent_id FROM pages WHERE id=?1", [id], |r| r.get::<_, Option<i64>>(0)) {
        if p == folder {
            return true;
        }
        id = p;
    }
    false
}

/// Liste des dépendances d'une page : (type, code, libellé résolu, usage).
fn deps_of(c: &Connection, page: &Value) -> Vec<(String, String, String, String)> {
    let mut out = vec![];
    for r in crate::refs::extract(&page["content"]) {
        let label = if r.kind == "table" {
            resolve_table(c, &r.target).map(|t| t["label"].as_str().unwrap_or("").to_string()).unwrap_or_else(|| "(absente du schéma)".into())
        } else {
            resolve_page(c, &r.kind, &r.target).map(|(_, t)| t).unwrap_or_else(|| "(non documentée)".into())
        };
        if !out.iter().any(|(k, t, _, _): &(String, String, String, String)| *k == r.kind && t.eq_ignore_ascii_case(&r.target)) {
            out.push((r.kind, r.target, label, r.usage));
        }
    }
    out
}

fn blocks(page: &Value) -> Vec<Value> {
    page["content"]["blocks"].as_array().cloned().unwrap_or_default()
}

/// Numéro de la zone liée à un champ (même numéro que sur la capture).
fn field_number(blocks: &[Value], field: &Value) -> Option<u64> {
    let zone = field["zone"].as_str()?;
    blocks
        .iter()
        .filter(|b| b["type"] == "screenshot")
        .filter(|b| field["shot"].is_null() || b["id"] == field["shot"])
        .flat_map(|b| b["zones"].as_array().cloned().unwrap_or_default())
        .enumerate()
        .find(|(_, z)| z["id"].as_str() == Some(zone))
        .map(|(i, z)| z["n"].as_u64().unwrap_or(i as u64 + 1))
}

fn shot_png(c: &Connection, block: &Value) -> Option<(Vec<u8>, u32, u32)> {
    let id = block["image_id"].as_i64()?;
    let (_, data) = load_image(c, id).ok()??;
    let png = annotate(&data, &block["zones"]).ok()?;
    let dims = image::load_from_memory(&png).ok().map(|i| (i.width(), i.height()))?;
    Some((png, dims.0, dims.1))
}

fn image_png(c: &Connection, id: i64) -> Option<(Vec<u8>, u32, u32)> {
    let (_, data) = load_image(c, id).ok()??;
    let img = image::load_from_memory(&data).ok()?;
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some((out.into_inner(), img.width(), img.height()))
}

// ---------- Word ----------

const FONT: &str = "Calibri";
const MONO: &str = "Consolas";

fn runs_for(text: &str, base_size: Option<usize>) -> Vec<ParagraphChild> {
    let mut out = vec![];
    for seg in inline(text) {
        let mut run = match &seg {
            Seg::Text { text, bold, italic } => {
                let mut r = Run::new().add_text(text);
                if *bold {
                    r = r.bold();
                }
                if *italic {
                    r = r.italic();
                }
                r
            }
            Seg::Code(code) => Run::new().add_text(code).fonts(RunFonts::new().ascii(MONO).hi_ansi(MONO)).shading(Shading::new().fill("F1F5F9")).color("BE185D"),
            Seg::Ref { kind, label, .. } => Run::new().add_text(format!(" {label} ")).bold().color("FFFFFF").shading(Shading::new().fill(kind_color(kind))).size(18),
            Seg::Link { text, url } => {
                let mut r = Run::new().add_text(text).color("2563EB").underline("single");
                if let Some(sz) = base_size {
                    r = r.size(sz);
                }
                out.push(ParagraphChild::Hyperlink(Hyperlink::new(url, HyperlinkType::External).add_run(r)));
                continue;
            }
        };
        if let (Some(sz), false) = (base_size, matches!(seg, Seg::Ref { .. })) {
            run = run.size(sz);
        }
        out.push(ParagraphChild::Run(Box::new(run)));
    }
    out
}

fn para_with(text: &str, size: Option<usize>) -> Paragraph {
    let mut p = Paragraph::new();
    for child in runs_for(text, size) {
        p = match child {
            ParagraphChild::Run(r) => p.add_run(*r),
            ParagraphChild::Hyperlink(h) => p.add_hyperlink(h),
            _ => p,
        };
    }
    p
}

/// Paragraphes d'un texte en markdown léger (listes à puces et numérotées comprises).
fn text_paragraphs(text: &str, size: Option<usize>) -> Vec<Paragraph> {
    let mut out = vec![];
    let mut counter = 0;
    for line in text.lines() {
        match classify(line) {
            Line::Bullet(t) => {
                counter = 0;
                out.push(para_with(&format!("•\u{00A0}\u{00A0}{t}"), size).indent(Some(360), Some(SpecialIndentType::Hanging(220)), None, None));
            }
            Line::Numbered(t) => {
                counter += 1;
                out.push(para_with(&format!("{counter}.\u{00A0}{t}"), size).indent(Some(360), Some(SpecialIndentType::Hanging(260)), None, None));
            }
            Line::Plain(t) => {
                counter = 0;
                if !t.trim().is_empty() {
                    out.push(para_with(t, size));
                }
            }
        }
    }
    out
}

fn shaded_box(paras: Vec<Paragraph>, fill: &str, border: &str) -> Table {
    let mut cell = TableCell::new().shading(Shading::new().fill(fill)).width(9600, WidthType::Dxa);
    for p in paras {
        cell = cell.add_paragraph(p);
    }
    let b = |pos| TableCellBorder::new(pos).color(border).size(12);
    cell = cell
        .set_border(b(TableCellBorderPosition::Left).size(36))
        .set_border(b(TableCellBorderPosition::Top))
        .set_border(b(TableCellBorderPosition::Bottom))
        .set_border(b(TableCellBorderPosition::Right));
    Table::new(vec![TableRow::new(vec![cell])]).width(9600, WidthType::Dxa)
}

fn pic(png: Vec<u8>, w: u32, h: u32, max_w_cm: f64) -> Pic {
    let max_w = (max_w_cm * 360000.0) as u32;
    let max_h = (20.0 * 360000.0) as u32;
    let (mut ew, mut eh) = (w * 9525, h * 9525);
    if ew > max_w {
        eh = (eh as f64 * max_w as f64 / ew as f64) as u32;
        ew = max_w;
    }
    if eh > max_h {
        ew = (ew as f64 * max_h as f64 / eh as f64) as u32;
        eh = max_h;
    }
    Pic::new(&png).size(ew, eh)
}

fn docx_page(c: &Connection, mut doc: Docx, ep: &ExportPage, first: bool) -> Docx {
    let p = &ep.page;
    let lvl = ep.depth.min(2);
    let title_style = ["Title", "Heading1", "Heading2"][lvl];
    let kind = p["kind"].as_str().unwrap_or("libre");
    if kind == "dossier" {
        // Dossier de rangement : simple titre de chapitre, sans bandeau ni contenu
        let col = p["content"]["folder"]["color"].as_str().map(|c| c.trim_start_matches('#').to_uppercase()).filter(|c| c.len() == 6 && c.chars().all(|x| x.is_ascii_hexdigit())).unwrap_or_else(|| "1E3A8A".into());
        return doc.add_paragraph(Paragraph::new().add_run(Run::new().add_text(p["title"].as_str().unwrap_or("")).bold().color(col).size(if ep.depth == 0 { 48 } else { 36 })).style(title_style).page_break_before(!first))
            .add_paragraph(Paragraph::new().add_run(Run::new().add_text(" ")).style("Normal"));
    }
    doc = doc.add_paragraph(Paragraph::new().add_run(Run::new().add_text(p["title"].as_str().unwrap_or(""))).style(title_style).page_break_before(!first && ep.depth == 0));
    // Bandeau type / code
    let mut meta = Paragraph::new().add_run(Run::new().add_text(format!(" {} ", kind_label(kind))).bold().color("FFFFFF").shading(Shading::new().fill(kind_color(kind))).size(18));
    if !p["code"].as_str().unwrap_or("").is_empty() {
        meta = meta.add_run(Run::new().add_text(format!("  {}", p["code"].as_str().unwrap())).fonts(RunFonts::new().ascii(MONO).hi_ansi(MONO)).color("334155").size(20));
    }
    doc = doc.add_paragraph(meta);
    if !p["summary"].as_str().unwrap_or("").is_empty() {
        doc = doc.add_paragraph(para_with(p["summary"].as_str().unwrap(), None).italic().color("475569"));
    }
    // Dépendances, regroupées par type comme à l'écran
    let deps = deps_of(c, p);
    if !deps.is_empty() {
        let order = [("ve", "Variables d'environnement"), ("param", "Tables de paramétrage"), ("table", "Tables de la base"), ("menu", "Menus"), ("prog", "Programmes"), ("ecran", "Écrans"), ("procedure", "Procédures"), ("db", "Schémas de base de données"), ("page", "Pages liées")];
        let mut rows = vec![];
        for (k, label) in order {
            let mut seen: Vec<String> = vec![];
            let mut para = Paragraph::new();
            let mut group: Vec<_> = deps.iter().filter(|d| d.0 == k).collect();
            group.sort_by_key(|d| d.3.is_empty() || d.3 == "champ");
            for (dk, code, _, usage) in group {
                // Les colonnes citées par les champs sont regroupées sous leur table
                let code = if k == "table" && usage == "champ" { code.split('.').next().unwrap_or(code).to_string() } else { code.clone() };
                if seen.iter().any(|x| x.eq_ignore_ascii_case(&code)) {
                    continue;
                }
                seen.push(code.clone());
                para = para
                    .add_run(Run::new().add_text(format!(" {code} ")).bold().size(18).color(kind_color(dk)).shading(Shading::new().fill("F8FAFC")))
                    .add_run(Run::new().add_text(if usage.is_empty() || usage == "champ" { "   ".to_string() } else { format!(" {usage}   ") }).size(16).color("64748B"));
            }
            if !seen.is_empty() {
                rows.push(TableRow::new(vec![
                    TableCell::new().width(2600, WidthType::Dxa).add_paragraph(Paragraph::new().add_run(Run::new().add_text("■ ").color(kind_color(k)).size(18)).add_run(Run::new().add_text(label).bold().size(18).color("334155"))),
                    TableCell::new().width(7000, WidthType::Dxa).add_paragraph(para),
                ]));
            }
        }
        let grey = |pos| TableBorder::new(pos).color("E2E8F0");
        let header = TableRow::new(vec![TableCell::new().grid_span(2).shading(Shading::new().fill("F8FAFC")).add_paragraph(Paragraph::new().add_run(Run::new().add_text(if kind == "prog" { "CE PROGRAMME FAIT APPEL À" } else { "DÉPENDANCES" }).bold().size(16).color("64748B")))]);
        rows.insert(0, header);
        doc = doc.add_table(
            Table::new(rows)
                .width(9600, WidthType::Dxa)
                .set_grid(vec![2600, 7000])
                .set_border(grey(TableBorderPosition::Top))
                .set_border(grey(TableBorderPosition::Bottom))
                .set_border(grey(TableBorderPosition::Left))
                .set_border(grey(TableBorderPosition::Right))
                .set_border(grey(TableBorderPosition::InsideH))
                .set_border(TableBorder::new(TableBorderPosition::InsideV).border_type(BorderType::None)),
        );
        doc = doc.add_paragraph(Paragraph::new());
    }
    let bl = blocks(p);
    for b in &bl {
        let text = b["text"].as_str().unwrap_or("");
        match b["type"].as_str().unwrap_or("") {
            "heading" => {
                let level = b["level"].as_u64().unwrap_or(2) as usize;
                let style = ["Heading1", "Heading2", "Heading3", "Heading4"][(level + lvl).saturating_sub(1).min(3)];
                doc = doc.add_paragraph(Paragraph::new().add_run(Run::new().add_text(text)).style(style).keep_next(true));
            }
            "text" => {
                for para in text_paragraphs(text, None) {
                    doc = doc.add_paragraph(para);
                }
            }
            "callout" => {
                let (fill, border, icon) = match b["variant"].as_str().unwrap_or("info") {
                    "warn" => ("FEF3C7", "F59E0B", "⚠ Attention"),
                    "danger" => ("FEE2E2", "DC2626", "⛔ Important"),
                    "tip" => ("DCFCE7", "16A34A", "💡 Astuce"),
                    _ => ("DBEAFE", "2563EB", "ℹ Information"),
                };
                let mut paras = vec![Paragraph::new().add_run(Run::new().add_text(icon).bold().color(border).size(18))];
                paras.extend(text_paragraphs(text, None));
                doc = doc.add_table(shaded_box(paras, fill, border)).add_paragraph(Paragraph::new());
            }
            "code" => {
                let paras = text.lines().map(|l| Paragraph::new().add_run(Run::new().add_text(l).fonts(RunFonts::new().ascii(MONO).hi_ansi(MONO)).size(18))).collect();
                doc = doc.add_table(shaded_box(paras, "F8FAFC", "CBD5E1")).add_paragraph(Paragraph::new());
            }
            "table" => {
                let rows_v = b["rows"].as_array().cloned().unwrap_or_default();
                let header = b["header"].as_bool().unwrap_or(true);
                let rows: Vec<TableRow> = rows_v
                    .iter()
                    .enumerate()
                    .map(|(i, r)| {
                        TableRow::new(
                            r.as_array()
                                .cloned()
                                .unwrap_or_default()
                                .iter()
                                .map(|cell| {
                                    let mut tc = TableCell::new();
                                    let paras = text_paragraphs(cell.as_str().unwrap_or(""), Some(20));
                                    if i == 0 && header {
                                        tc = tc.shading(Shading::new().fill("E2E8F0"));
                                        tc = tc.add_paragraph(Paragraph::new().add_run(Run::new().add_text(plain(cell.as_str().unwrap_or(""))).bold().size(20)));
                                    } else if paras.is_empty() {
                                        tc = tc.add_paragraph(Paragraph::new());
                                    } else {
                                        for p in paras {
                                            tc = tc.add_paragraph(p);
                                        }
                                    }
                                    tc
                                })
                                .collect(),
                        )
                    })
                    .collect();
                if !rows.is_empty() {
                    doc = doc.add_table(Table::new(rows).width(9600, WidthType::Dxa)).add_paragraph(Paragraph::new());
                }
            }
            "image" | "diagram" => {
                if let Some((png, w, h)) = b["image_id"].as_i64().and_then(|id| image_png(c, id)) {
                    doc = doc.add_paragraph(Paragraph::new().add_run(Run::new().add_image(pic(png, w, h, 16.5))).align(AlignmentType::Center));
                }
                if !b["caption"].as_str().unwrap_or("").is_empty() {
                    doc = doc.add_paragraph(Paragraph::new().add_run(Run::new().add_text(b["caption"].as_str().unwrap()).italic().size(18).color("64748B")).align(AlignmentType::Center));
                }
            }
            "screenshot" => {
                if let Some((png, w, h)) = shot_png(c, b) {
                    doc = doc.add_paragraph(Paragraph::new().add_run(Run::new().add_image(pic(png, w, h, 16.5))).align(AlignmentType::Center).keep_next(true));
                }
                if !b["caption"].as_str().unwrap_or("").is_empty() {
                    doc = doc.add_paragraph(Paragraph::new().add_run(Run::new().add_text(b["caption"].as_str().unwrap()).italic().size(18).color("64748B")).align(AlignmentType::Center));
                }
            }
            "field" => {
                let n = field_number(&bl, b).map(|n| n.to_string()).unwrap_or_else(|| "•".into());
                let num = TableCell::new()
                    .width(600, WidthType::Dxa)
                    .shading(Shading::new().fill("E11D48"))
                    .vertical_align(VAlignType::Center)
                    .add_paragraph(Paragraph::new().add_run(Run::new().add_text(n).bold().color("FFFFFF")).align(AlignmentType::Center));
                let mut head = Paragraph::new().add_run(Run::new().add_text(b["name"].as_str().unwrap_or("")).bold());
                if !b["column"].as_str().unwrap_or("").is_empty() {
                    let col = b["column"].as_str().unwrap();
                    let ty = resolve_table(c, col).and_then(|t| t["column"]["type"].as_str().map(String::from)).unwrap_or_default();
                    head = head.add_run(Run::new().add_text(format!("   {col}{}", if ty.is_empty() { String::new() } else { format!(" ({ty})") })).fonts(RunFonts::new().ascii(MONO).hi_ansi(MONO)).size(18).color("BE185D"));
                }
                if b["mandatory"].as_bool().unwrap_or(false) {
                    head = head.add_run(Run::new().add_text("   Obligatoire").bold().size(16).color("DC2626"));
                }
                let mut cell = TableCell::new().width(9000, WidthType::Dxa).add_paragraph(head);
                if !b["default"].as_str().unwrap_or("").is_empty() {
                    cell = cell.add_paragraph(Paragraph::new().add_run(Run::new().add_text(format!("Valeur par défaut : {}", b["default"].as_str().unwrap())).size(18).color("475569")));
                }
                for para in text_paragraphs(text, Some(20)) {
                    cell = cell.add_paragraph(para);
                }
                let grey = |pos| TableCellBorder::new(pos).color("E2E8F0");
                let cell = cell.set_border(grey(TableCellBorderPosition::Top)).set_border(grey(TableCellBorderPosition::Bottom)).set_border(grey(TableCellBorderPosition::Right));
                doc = doc.add_table(Table::new(vec![TableRow::new(vec![num, cell])]).width(9600, WidthType::Dxa).set_grid(vec![600, 9000])).add_paragraph(Paragraph::new().size(8));
            }
            "divider" => {
                doc = doc.add_paragraph(Paragraph::new().add_run(Run::new().add_text("─".repeat(60)).color("CBD5E1")).align(AlignmentType::Center));
            }
            _ => {}
        }
    }
    doc
}

fn docx_styles(doc: Docx) -> Docx {
    let st = |id: &str, name: &str, size: usize, color: &str| {
        Style::new(id, StyleType::Paragraph).name(name).size(size).bold().color(color).fonts(RunFonts::new().ascii(FONT).hi_ansi(FONT))
    };
    doc.default_fonts(RunFonts::new().ascii(FONT).hi_ansi(FONT).cs(FONT))
        .default_size(22)
        .add_style(st("Title", "Title", 44, "0F172A"))
        .add_style(st("Heading1", "heading 1", 34, "1E3A8A").outline_lvl(0))
        .add_style(st("Heading2", "heading 2", 28, "1D4ED8").outline_lvl(1))
        .add_style(st("Heading3", "heading 3", 24, "334155").outline_lvl(2))
        .add_style(st("Heading4", "heading 4", 22, "475569").outline_lvl(3))
}

fn footer(label: &str) -> Footer {
    Footer::new().add_paragraph(
        Paragraph::new()
            .add_run(Run::new().add_text(format!("{label} — page ")).size(16).color("94A3B8"))
            .add_run(Run::new().add_field_char(FieldCharType::Begin, false))
            .add_run(Run::new().add_instr_text(InstrText::PAGE(InstrPAGE::new())))
            .add_run(Run::new().add_field_char(FieldCharType::Separate, false))
            .add_run(Run::new().add_text("1").size(16).color("94A3B8"))
            .add_run(Run::new().add_field_char(FieldCharType::End, false))
            .align(AlignmentType::Right),
    )
}

/// Une ligne de cartouche : texte avec les champs Word PAGE / NUMPAGES à la place de {page} / {pages}.
fn cart_para(line: &str, align: AlignmentType, size: usize, bold: bool, color: &str) -> Paragraph {
    let mut p = Paragraph::new().align(align);
    let txt = |t: &str| { let r = Run::new().add_text(t).size(size).color(color); if bold { r.bold() } else { r } };
    let mut rest = line;
    while !rest.is_empty() {
        let (pos, field) = match (rest.find("{page}"), rest.find("{pages}")) {
            (Some(a), Some(b)) if b <= a => (b, Some(true)),
            (Some(a), _) => (a, Some(false)),
            (None, Some(b)) => (b, Some(true)),
            (None, None) => (rest.len(), None),
        };
        if pos > 0 { p = p.add_run(txt(&rest[..pos])); }
        let Some(total) = field else { break };
        let instr = if total { InstrText::NUMPAGES(InstrNUMPAGES::new()) } else { InstrText::PAGE(InstrPAGE::new()) };
        let fr = |r: Run| { let r = r.size(size).color(color); if bold { r.bold() } else { r } };
        p = p.add_run(fr(Run::new().add_field_char(FieldCharType::Begin, false)))
            .add_run(fr(Run::new().add_instr_text(instr)))
            .add_run(fr(Run::new().add_field_char(FieldCharType::Separate, false)))
            .add_run(txt("1"))
            .add_run(fr(Run::new().add_field_char(FieldCharType::End, false)));
        rest = &rest[pos + if total { 7 } else { 6 }..];
    }
    p
}

/// Cartouche à 3 cases (gauche, centre, droite) selon le thème choisi.
fn cart_table(cells: &[String], header: bool, k: &crate::cartouche::Cart, logo: Option<&(Vec<u8>, u32, u32)>) -> Table {
    let widths = [2900, 3800, 2900];
    let aligns = [AlignmentType::Left, AlignmentType::Center, AlignmentType::Right];
    let (theme, accent) = (k.theme.as_str(), k.accent.as_str());
    let row: Vec<TableCell> = (0..3).map(|i| {
        let text = cells.get(i).map(String::as_str).unwrap_or("");
        let mut cell = TableCell::new().width(widths[i], WidthType::Dxa).vertical_align(VAlignType::Center);
        let none = |pos| TableCellBorder::new(pos).border_type(BorderType::None).size(0);
        let line = |pos, color: &str, size| TableCellBorder::new(pos).color(color).size(size);
        use TableCellBorderPosition as P;
        cell = match (theme, header) {
            ("classique", _) => {
                if header && i == 1 { cell = cell.shading(Shading::new().fill("F1F5F9")); }
                cell.set_border(line(P::Left, "94A3B8", 6)).set_border(line(P::Top, "94A3B8", 6)).set_border(line(P::Bottom, "94A3B8", 6)).set_border(line(P::Right, "94A3B8", 6))
            }
            ("bandeau", true) => cell.shading(Shading::new().fill(accent)).set_border(none(P::Left)).set_border(none(P::Top)).set_border(none(P::Bottom)).set_border(none(P::Right)),
            ("bandeau", false) => cell.shading(Shading::new().fill("F1F5F9")).set_border(none(P::Left)).set_border(none(P::Top)).set_border(none(P::Bottom)).set_border(none(P::Right)),
            ("verre", true) => cell.shading(Shading::new().fill("EEF4FF")).set_border(none(P::Left)).set_border(none(P::Top)).set_border(none(P::Right)).set_border(line(P::Bottom, "FFFFFF", 12)),
            ("verre", false) => cell.shading(Shading::new().fill("F3F6FB")).set_border(none(P::Left)).set_border(none(P::Top)).set_border(none(P::Bottom)).set_border(none(P::Right)),
            (_, true) => cell.set_border(none(P::Left)).set_border(none(P::Top)).set_border(none(P::Right)).set_border(line(P::Bottom, accent, 18)),
            (_, false) => cell.set_border(none(P::Left)).set_border(none(P::Bottom)).set_border(none(P::Right)).set_border(line(P::Top, "CBD5E1", 6)),
        };
        // Couleurs du texte
        let (main_c, sub_c) = match (theme, header) {
            ("bandeau", true) => ("FFFFFF", "FFFFFF"),
            ("classique", _) => ("334155", "334155"),
            ("verre", true) => ("1E293B", "475569"),
            (_, true) => ("0F172A", "64748B"),
            _ => ("64748B", "64748B"),
        };
        if header && i == 0 {
            if let Some((png, w, h)) = logo {
                let hh = (1.1 * 360000.0) as u32;
                let ww = ((*w as f64 / (*h).max(1) as f64) * hh as f64).min(4.5 * 360000.0) as u32;
                let hh = ((*h as f64 / (*w).max(1) as f64) * ww as f64) as u32;
                // Logo et première ligne (société) sur la même ligne
                let mut p = Paragraph::new().add_run(Run::new().add_image(Pic::new(png).size(ww, hh)));
                let mut ls = text.lines();
                if let Some(first) = ls.next() { p = p.add_run(Run::new().add_text(format!("  {first}")).size(16).color(sub_c)); }
                cell = cell.add_paragraph(p);
                for l in ls { cell = cell.add_paragraph(cart_para(l, aligns[i], 16, false, sub_c)); }
                return cell;
            }
        }
        let lines: Vec<&str> = if text.is_empty() { vec![""] } else { text.lines().collect() };
        for (j, l) in lines.iter().enumerate() {
            let title = header && i == 1 && j == 0;
            let color = if !header && i == 2 && theme != "classique" && theme != "bandeau" { accent } else if title || (header && i == 2 && j == 0 && theme == "moderne") { if theme == "moderne" && i == 2 { accent } else { main_c } } else { sub_c };
            let size = if title { if theme == "classique" { 20 } else { 24 } } else { 16 };
            cell = cell.add_paragraph(cart_para(l, aligns[i], size, title || (!header && i == 2 && theme != "classique"), color));
        }
        cell
    }).collect();
    Table::new(vec![TableRow::new(row)]).width(9600, WidthType::Dxa).set_grid(widths.to_vec())
}

/// Thème « verre » : grand cartouche de première page (logo, module, titre, version, puis
/// auteur / création / modification), en deux tableaux aux teintes claires.
fn verre_card(k: &crate::cartouche::Cart, logo: Option<&(Vec<u8>, u32, u32)>) -> Vec<Table> {
    use TableCellBorderPosition as P;
    let none = |cell: TableCell, color: &str, size: usize| {
        let b = |pos| TableCellBorder::new(pos).color(color).size(size).border_type(if size == 0 { BorderType::None } else { BorderType::Single });
        cell.set_border(b(P::Left)).set_border(b(P::Top)).set_border(b(P::Bottom)).set_border(b(P::Right))
    };
    let run = |t: &str, size: usize, color: &str, bold: bool| { let r = Run::new().add_text(t).size(size).color(color); if bold { r.bold() } else { r } };
    let dash = |v: &str| if v.trim().is_empty() { "—".to_string() } else { v.to_string() };
    // Ligne 1 : logo | module + titre | version
    let logo_cell = {
        let p = match logo {
            Some((png, w, h)) => {
                let hh = (1.2 * 360000.0) as u32;
                let ww = ((*w as f64 / (*h).max(1) as f64) * hh as f64).min(3.4 * 360000.0) as u32;
                let hh = ((*h as f64 / (*w).max(1) as f64) * ww as f64) as u32;
                Paragraph::new().align(AlignmentType::Center).add_run(Run::new().add_image(Pic::new(png).size(ww, hh)))
            }
            None => Paragraph::new().align(AlignmentType::Center).add_run(run(&dash(k.val("societe")), 18, "64748B", false)),
        };
        none(TableCell::new().width(2300, WidthType::Dxa).vertical_align(VAlignType::Center).shading(Shading::new().fill("F8FAFD")).add_paragraph(p), "EAF2FF", 24)
    };
    let mut mid = TableCell::new().width(5500, WidthType::Dxa).vertical_align(VAlignType::Center).shading(Shading::new().fill("EAF2FF"));
    if !k.val("module").trim().is_empty() {
        mid = mid.add_paragraph(Paragraph::new().add_run(run(&format!(" {} ", k.val("module")), 17, "1E3A5F", true).highlight("white")));
    }
    mid = mid.add_paragraph(Paragraph::new().add_run(run(&dash(k.val("titre")), 32, "0F172A", true)));
    let ver = TableCell::new().width(1800, WidthType::Dxa).vertical_align(VAlignType::Center).shading(Shading::new().fill("24375A"))
        .add_paragraph(Paragraph::new().align(AlignmentType::Center).add_run(run("VERSION", 14, "CBD5E1", true)))
        .add_paragraph(Paragraph::new().align(AlignmentType::Center).add_run(run(&dash(k.val("version")), 30, "FFFFFF", true)));
    let top = Table::new(vec![TableRow::new(vec![logo_cell, none(mid, "EAF2FF", 0), none(ver, "EAF2FF", 24)])])
        .width(9600, WidthType::Dxa).set_grid(vec![2300, 5500, 1800])
        .margins(TableCellMargins::new().margin(140, 160, 140, 160));
    // Ligne 2 : trois cases
    let boxes: Vec<TableCell> = [("AUTEUR", "auteur"), ("CRÉÉ LE", "cree_le"), ("MODIFIÉ LE", "modifie_le")].iter().map(|(label, key)| {
        none(TableCell::new().width(3200, WidthType::Dxa).shading(Shading::new().fill("F7FAFF"))
            .add_paragraph(Paragraph::new().add_run(run(label, 14, "64748B", true)))
            .add_paragraph(Paragraph::new().add_run(run(&dash(k.val(key)), 20, "0F172A", false))), "EAF2FF", 36)
    }).collect();
    let bottom = Table::new(vec![TableRow::new(boxes)]).width(9600, WidthType::Dxa).set_grid(vec![3200, 3200, 3200])
        .margins(TableCellMargins::new().margin(90, 160, 90, 160));
    vec![top, bottom]
}

fn build_docx(c: &Connection, pages: &[ExportPage], label: &str, cart: &crate::cartouche::Cart) -> R<Vec<u8>> {
    let mut doc = docx_styles(Docx::new()).page_margin(PageMargin::new().top(1134).bottom(1134).left(1134).right(1134).header(500).footer(400));
    let logo = cart.logo.and_then(|id| image_png(c, id));
    doc = if cart.enabled && cart.theme == "verre" {
        let mut first = Header::new();
        for t in verre_card(cart, logo.as_ref()) { first = first.add_table(t); }
        let foot = || Footer::new().add_paragraph(Paragraph::new()).add_table(cart_table(&cart.footer, false, cart, None));
        // Ordre important : docx-rs numérote les images d'en-tête dans l'ordre normal puis première page.
        // Logo seulement en première page (deux en-têtes avec image se mélangent dans docx-rs).
        doc.header(Header::new().add_table(cart_table(&cart.header, true, cart, None)).add_paragraph(Paragraph::new()))
            .first_header(first.add_paragraph(Paragraph::new()))
            .footer(foot()).first_footer(foot())
    } else if cart.enabled {
        doc.header(Header::new().add_table(cart_table(&cart.header, true, cart, logo.as_ref())).add_paragraph(Paragraph::new()))
            .footer(Footer::new().add_paragraph(Paragraph::new()).add_table(cart_table(&cart.footer, false, cart, None)))
    } else {
        doc.footer(footer(label))
    };
    for (i, ep) in pages.iter().enumerate() {
        doc = docx_page(c, doc, ep, i == 0);
    }
    let mut buf = std::io::Cursor::new(Vec::new());
    doc.build().pack(&mut buf).map_err(|e| AppError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(buf.into_inner())
}

// ---------- Excel ----------

struct XlsxFormats {
    head: Format,
    wrap: Format,
    mono: Format,
}

fn fmts() -> XlsxFormats {
    XlsxFormats {
        head: Format::new().set_bold().set_font_color(Color::White).set_background_color(Color::RGB(0x1E3A8A)).set_border(FormatBorder::Thin).set_align(FormatAlign::VerticalCenter),
        wrap: Format::new().set_text_wrap().set_align(FormatAlign::Top).set_border(FormatBorder::Thin).set_border_color(Color::RGB(0xE2E8F0)),
        mono: Format::new().set_font_name("Consolas").set_align(FormatAlign::Top).set_border(FormatBorder::Thin).set_border_color(Color::RGB(0xE2E8F0)),
    }
}

fn header_row(ws: &mut Worksheet, f: &XlsxFormats, cols: &[(&str, f64)]) -> Result<(), rust_xlsxwriter::XlsxError> {
    for (i, (name, w)) in cols.iter().enumerate() {
        ws.write_with_format(0, i as u16, *name, &f.head)?;
        ws.set_column_width(i as u16, *w)?;
    }
    ws.set_freeze_panes(1, 0)?;
    Ok(())
}

fn build_xlsx(c: &Connection, pages: &[ExportPage]) -> Result<Vec<u8>, anyhow::Error> {
    let f = fmts();
    let mut wb = Workbook::new();
    let multi = pages.len() > 1;
    // Feuille 1 : contenu des pages, bloc par bloc, captures annotées incluses
    {
        let ws = wb.add_worksheet().set_name("Contenu")?;
        let mut cols = vec![];
        if multi {
            cols.push(("Page", 30.0));
        }
        cols.extend([("Élément", 18.0), ("Contenu", 100.0)]);
        header_row(ws, &f, &cols)?;
        let off = multi as u16;
        let mut row = 1u32;
        for ep in pages {
            let p = &ep.page;
            let title = p["title"].as_str().unwrap_or("");
            let put = |ws: &mut Worksheet, row: &mut u32, el: &str, content: &str, fmt: &Format| -> Result<(), rust_xlsxwriter::XlsxError> {
                if multi {
                    ws.write_with_format(*row, 0, title, &f.wrap)?;
                }
                ws.write_with_format(*row, off, el, &f.wrap)?;
                ws.write_with_format(*row, off + 1, content, fmt)?;
                *row += 1;
                Ok(())
            };
            put(ws, &mut row, "Titre", &format!("{} — {} {}", title, kind_label(p["kind"].as_str().unwrap_or("")), p["code"].as_str().unwrap_or("")), &Format::new().set_bold().set_font_size(13))?;
            if !p["summary"].as_str().unwrap_or("").is_empty() {
                put(ws, &mut row, "Résumé", p["summary"].as_str().unwrap(), &f.wrap)?;
            }
            let bl = blocks(p);
            for b in &bl {
                let text = plain(b["text"].as_str().unwrap_or(""));
                match b["type"].as_str().unwrap_or("") {
                    "heading" => put(ws, &mut row, "Titre de section", &text, &Format::new().set_bold().set_font_color(Color::RGB(0x1D4ED8)))?,
                    "text" => put(ws, &mut row, "Texte", &text, &f.wrap)?,
                    "callout" => put(ws, &mut row, "Encadré", &text, &f.wrap.clone().set_background_color(Color::RGB(0xFEF3C7)))?,
                    "code" => put(ws, &mut row, "Code", b["text"].as_str().unwrap_or(""), &f.mono)?,
                    "table" => {
                        let rows: Vec<String> = b["rows"].as_array().cloned().unwrap_or_default().iter().map(|r| r.as_array().cloned().unwrap_or_default().iter().map(|x| plain(x.as_str().unwrap_or(""))).collect::<Vec<_>>().join(" | ")).collect();
                        put(ws, &mut row, "Tableau", &rows.join("\n"), &f.mono)?
                    }
                    "field" => {
                        let n = field_number(&bl, b).map(|n| format!("[{n}] ")).unwrap_or_default();
                        put(ws, &mut row, "Champ", &format!("{n}{} — {} {}\n{text}", b["name"].as_str().unwrap_or(""), b["column"].as_str().unwrap_or(""), if b["mandatory"].as_bool().unwrap_or(false) { "(obligatoire)" } else { "" }), &f.wrap)?
                    }
                    "screenshot" | "image" => {
                        let img = if b["type"] == "screenshot" { shot_png(c, b) } else { b["image_id"].as_i64().and_then(|id| image_png(c, id)) };
                        put(ws, &mut row, if b["type"] == "screenshot" { "Capture" } else { "Image" }, b["caption"].as_str().unwrap_or(""), &f.wrap)?;
                        if let Some((png, w, h)) = img {
                            let scale = (900.0 / w as f64).min(1.0);
                            let mut image = Image::new_from_buffer(&png)?;
                            image = image.set_scale_width(scale).set_scale_height(scale);
                            ws.insert_image(row, off + 1, &image)?;
                            row += ((h as f64 * scale) / 20.0).ceil() as u32 + 1;
                        }
                    }
                    _ => {}
                }
            }
            row += 1;
        }
    }
    // Feuille 2 : champs
    {
        let ws = wb.add_worksheet().set_name("Champs")?;
        header_row(ws, &f, &[("Page", 30.0), ("N°", 5.0), ("Champ", 28.0), ("Colonne", 28.0), ("Type", 16.0), ("Obligatoire", 11.0), ("Défaut", 16.0), ("Description", 70.0)])?;
        let mut row = 1u32;
        for ep in pages {
            let bl = blocks(&ep.page);
            for b in bl.iter().filter(|b| b["type"] == "field") {
                let col = b["column"].as_str().unwrap_or("");
                let ty = resolve_table(c, col).and_then(|t| t["column"]["type"].as_str().map(String::from)).unwrap_or_default();
                ws.write_with_format(row, 0, ep.page["title"].as_str().unwrap_or(""), &f.wrap)?;
                if let Some(n) = field_number(&bl, b) {
                    ws.write_with_format(row, 1, n as f64, &f.wrap)?;
                }
                ws.write_with_format(row, 2, b["name"].as_str().unwrap_or(""), &f.wrap)?;
                ws.write_with_format(row, 3, col, &f.mono)?;
                ws.write_with_format(row, 4, ty.as_str(), &f.mono)?;
                ws.write_with_format(row, 5, if b["mandatory"].as_bool().unwrap_or(false) { "Oui" } else { "Non" }, &f.wrap)?;
                ws.write_with_format(row, 6, b["default"].as_str().unwrap_or(""), &f.wrap)?;
                ws.write_with_format(row, 7, plain(b["text"].as_str().unwrap_or("")).as_str(), &f.wrap)?;
                row += 1;
            }
        }
        ws.autofilter(0, 0, row.max(1) - 1, 7)?;
    }
    // Feuille 3 : dépendances
    {
        let ws = wb.add_worksheet().set_name("Dépendances")?;
        header_row(ws, &f, &[("Page", 30.0), ("Type de la page", 22.0), ("Code page", 16.0), ("Dépendance", 24.0), ("Code", 26.0), ("Libellé", 36.0), ("Usage", 16.0)])?;
        let mut row = 1u32;
        for ep in pages {
            for (k, code, label, usage) in deps_of(c, &ep.page) {
                ws.write_with_format(row, 0, ep.page["title"].as_str().unwrap_or(""), &f.wrap)?;
                ws.write_with_format(row, 1, kind_label(ep.page["kind"].as_str().unwrap_or("")), &f.wrap)?;
                ws.write_with_format(row, 2, ep.page["code"].as_str().unwrap_or(""), &f.mono)?;
                ws.write_with_format(row, 3, kind_label(&k), &f.wrap)?;
                ws.write_with_format(row, 4, code.as_str(), &f.mono)?;
                ws.write_with_format(row, 5, label.as_str(), &f.wrap)?;
                ws.write_with_format(row, 6, usage.as_str(), &f.wrap)?;
                row += 1;
            }
        }
        ws.autofilter(0, 0, row.max(1) - 1, 6)?;
    }
    Ok(wb.save_to_buffer()?)
}

fn build_db_xlsx(c: &Connection, id: i64) -> Result<Vec<u8>, anyhow::Error> {
    let schema = crate::schema::load_schema(c, id).map_err(|e| anyhow::anyhow!(e.1))?;
    let f = fmts();
    let mut wb = Workbook::new();
    let tables = schema["tables"].as_array().cloned().unwrap_or_default();
    {
        let ws = wb.add_worksheet().set_name("Tables")?;
        header_row(ws, &f, &[("Module", 16.0), ("Table", 28.0), ("Libellé", 32.0), ("Description", 60.0), ("Colonnes", 10.0)])?;
        for (i, t) in tables.iter().enumerate() {
            let r = i as u32 + 1;
            ws.write_with_format(r, 0, t["module"].as_str().unwrap_or(""), &f.wrap)?;
            ws.write_with_format(r, 1, t["name"].as_str().unwrap_or(""), &f.mono)?;
            ws.write_with_format(r, 2, t["label"].as_str().unwrap_or(""), &f.wrap)?;
            ws.write_with_format(r, 3, t["description"].as_str().unwrap_or(""), &f.wrap)?;
            ws.write_with_format(r, 4, t["columns"].as_array().map(|a| a.len()).unwrap_or(0) as f64, &f.wrap)?;
        }
        ws.autofilter(0, 0, tables.len() as u32, 4)?;
    }
    {
        let ws = wb.add_worksheet().set_name("Colonnes")?;
        header_row(ws, &f, &[("Table", 28.0), ("Colonne", 28.0), ("Type", 18.0), ("PK", 5.0), ("Null", 6.0), ("Libellé", 30.0), ("Description", 60.0)])?;
        let mut r = 1u32;
        for t in &tables {
            for col in t["columns"].as_array().into_iter().flatten() {
                ws.write_with_format(r, 0, t["name"].as_str().unwrap_or(""), &f.mono)?;
                ws.write_with_format(r, 1, col["name"].as_str().unwrap_or(""), &f.mono)?;
                ws.write_with_format(r, 2, col["type"].as_str().unwrap_or(""), &f.mono)?;
                ws.write_with_format(r, 3, if col["pk"].as_bool().unwrap_or(false) { "PK" } else { "" }, &f.wrap)?;
                ws.write_with_format(r, 4, if col["nullable"].as_bool().unwrap_or(true) { "oui" } else { "non" }, &f.wrap)?;
                ws.write_with_format(r, 5, col["label"].as_str().unwrap_or(""), &f.wrap)?;
                ws.write_with_format(r, 6, col["description"].as_str().unwrap_or(""), &f.wrap)?;
                r += 1;
            }
        }
        ws.autofilter(0, 0, r - 1, 6)?;
    }
    {
        let ws = wb.add_worksheet().set_name("Relations")?;
        header_row(ws, &f, &[("Table source", 26.0), ("Colonnes source", 30.0), ("Table cible", 26.0), ("Colonnes cible", 30.0), ("Type", 10.0), ("Cardinalité", 11.0), ("Jointure SQL", 70.0), ("Description", 50.0)])?;
        let rels = schema["relations"].as_array().cloned().unwrap_or_default();
        for (i, rel) in rels.iter().enumerate() {
            let r = i as u32 + 1;
            let fc: Vec<String> = rel["from_columns"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
            let tc: Vec<String> = rel["to_columns"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
            let (ft, tt) = (rel["from_table"].as_str().unwrap_or(""), rel["to_table"].as_str().unwrap_or(""));
            let join = fc.iter().zip(tc.iter()).map(|(a, b)| format!("{ft}.{a} = {tt}.{b}")).collect::<Vec<_>>().join(" AND ");
            ws.write_with_format(r, 0, ft, &f.mono)?;
            ws.write_with_format(r, 1, fc.join(", ").as_str(), &f.mono)?;
            ws.write_with_format(r, 2, tt, &f.mono)?;
            ws.write_with_format(r, 3, tc.join(", ").as_str(), &f.mono)?;
            ws.write_with_format(r, 4, rel["kind"].as_str().unwrap_or(""), &f.wrap)?;
            ws.write_with_format(r, 5, rel["cardinality"].as_str().unwrap_or(""), &f.wrap)?;
            ws.write_with_format(r, 6, join.as_str(), &f.mono)?;
            ws.write_with_format(r, 7, rel["description"].as_str().unwrap_or(""), &f.wrap)?;
        }
        ws.autofilter(0, 0, rels.len() as u32, 7)?;
    }
    Ok(wb.save_to_buffer()?)
}

// ---------- PDF ----------

/// Navigateur utilisé pour produire le PDF (même moteur que l'affichage → mise en page identique).
pub fn find_browser() -> Option<std::path::PathBuf> {
    if let Ok(p) = std::env::var("SILVERDOC_BROWSER") {
        return Some(p.into());
    }
    let candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    ];
    for c in candidates {
        if std::path::Path::new(c).exists() {
            return Some(c.into());
        }
    }
    for name in ["chromium", "chromium-browser", "google-chrome", "google-chrome-stable", "microsoft-edge", "msedge"] {
        if let Ok(out) = std::process::Command::new("which").arg(name).output() {
            if out.status.success() {
                return Some(String::from_utf8_lossy(&out.stdout).trim().into());
            }
        }
    }
    None
}

async fn render_pdf(port: u16, route: &str) -> R<Vec<u8>> {
    let browser = find_browser().ok_or_else(|| AppError(StatusCode::NOT_IMPLEMENTED, "Aucun navigateur Edge/Chrome trouvé pour générer le PDF".into()))?;
    let dir = std::env::temp_dir().join(format!("silverdoc-pdf-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
    std::fs::create_dir_all(&dir)?;
    let out = dir.join("out.pdf");
    let url = format!("http://127.0.0.1:{port}/print.html#{route}");
    let status = tokio::process::Command::new(&browser)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            "--no-pdf-header-footer",
            "--run-all-compositor-stages-before-draw",
            "--virtual-time-budget=20000",
            &format!("--user-data-dir={}", dir.join("profile").display()),
            &format!("--print-to-pdf={}", out.display()),
            &url,
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .await?;
    let data = std::fs::read(&out).map_err(|_| AppError(StatusCode::INTERNAL_SERVER_ERROR, format!("Le navigateur n'a pas produit de PDF (code {status})")))?;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(data)
}

// ---------- Routes ----------

fn file_response(data: Vec<u8>, mime: &str, name: &str) -> Response {
    // En-tête HTTP : nom ASCII (accents retirés) + nom UTF-8 complet (RFC 5987) ; un « é » brut rendait l'en-tête invalide.
    let keep = |c: char| c.is_alphanumeric() || c == '-' || c == '_' || c == '.';
    let ascii: String = name.chars().map(|c| deaccent(c)).map(|c| if c.is_ascii() && keep(c) { c } else { '_' }).collect();
    let utf8: String = name.chars().map(|c| if keep(c) { c } else { '_' }).collect::<String>()
        .bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    ([(header::CONTENT_TYPE, mime.to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{utf8}"))], data).into_response()
}

fn deaccent(c: char) -> char {
    match c {
        'à' | 'â' | 'ä' | 'á' | 'ã' => 'a', 'À' | 'Â' | 'Ä' | 'Á' | 'Ã' => 'A',
        'é' | 'è' | 'ê' | 'ë' => 'e', 'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'î' | 'ï' | 'í' => 'i', 'Î' | 'Ï' | 'Í' => 'I',
        'ô' | 'ö' | 'ó' | 'õ' => 'o', 'Ô' | 'Ö' | 'Ó' | 'Õ' => 'O',
        'ù' | 'û' | 'ü' | 'ú' => 'u', 'Ù' | 'Û' | 'Ü' | 'Ú' => 'U',
        'ç' => 'c', 'Ç' => 'C', 'ñ' => 'n', 'Ñ' => 'N', 'œ' => 'o', 'Œ' => 'O', 'æ' => 'a', 'Æ' => 'A',
        _ => c,
    }
}

const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

async fn export_page(State(s): State<AppState>, Path((id, fmt)): Path<(i64, String)>) -> R<Response> {
    let (title, data) = {
        let c = s.db.lock().unwrap();
        let page = page_row(&c, id)?.ok_or_else(not_found)?;
        let title = page["title"].as_str().unwrap_or("page").to_string();
        let pages = if page["kind"] == "dossier" { folder_pages(&c, page)? } else { vec![ExportPage { page, depth: 0 }] };
        match fmt.as_str() {
            "docx" => (title.clone(), Some(build_docx(&c, &pages, &title, &crate::cartouche::resolve(&c, Some(id), None)?)?)),
            "xlsx" => (title, Some(build_xlsx(&c, &pages)?)),
            "pdf" => (title, None),
            _ => return Err(bad("Format inconnu")),
        }
    };
    match (fmt.as_str(), data) {
        ("docx", Some(d)) => Ok(file_response(d, DOCX, &format!("{title}.docx"))),
        ("xlsx", Some(d)) => Ok(file_response(d, XLSX, &format!("{title}.xlsx"))),
        _ => Ok(file_response(render_pdf(s.port, &format!("/page/{id}")).await?, "application/pdf", &format!("{title}.pdf"))),
    }
}

async fn export_space(State(s): State<AppState>, Path((id, fmt)): Path<(i64, String)>) -> R<Response> {
    let (name, data) = {
        let c = s.db.lock().unwrap();
        let name: String = c.query_row("SELECT name FROM spaces WHERE id=?1", [id], |r| r.get(0)).map_err(|_| not_found())?;
        let pages = space_pages(&c, id)?;
        match fmt.as_str() {
            "docx" => (name.clone(), Some(build_docx(&c, &pages, &name, &crate::cartouche::resolve(&c, None, Some(id))?)?)),
            "xlsx" => (name, Some(build_xlsx(&c, &pages)?)),
            "pdf" => (name, None),
            _ => return Err(bad("Format inconnu")),
        }
    };
    match (fmt.as_str(), data) {
        ("docx", Some(d)) => Ok(file_response(d, DOCX, &format!("{name}.docx"))),
        ("xlsx", Some(d)) => Ok(file_response(d, XLSX, &format!("{name}.xlsx"))),
        _ => Ok(file_response(render_pdf(s.port, &format!("/space/{id}")).await?, "application/pdf", &format!("{name}.pdf"))),
    }
}

async fn export_db(State(s): State<AppState>, Path(id): Path<i64>) -> R<Response> {
    let c = s.db.lock().unwrap();
    let name: String = c.query_row("SELECT name FROM dbs WHERE id=?1", [id], |r| r.get(0)).map_err(|_| not_found())?;
    Ok(file_response(build_db_xlsx(&c, id)?, XLSX, &format!("schema-{name}.xlsx")))
}

async fn annotated_shot(State(s): State<AppState>, Path((id, block)): Path<(i64, String)>) -> R<Response> {
    let c = s.db.lock().unwrap();
    let page = page_row(&c, id)?.ok_or_else(not_found)?;
    let b = blocks(&page).into_iter().find(|b| b["id"].as_str() == Some(block.as_str())).ok_or_else(not_found)?;
    let (png, _, _) = shot_png(&c, &b).ok_or_else(not_found)?;
    Ok(([(header::CONTENT_TYPE, "image/png")], png).into_response())
}

#[allow(dead_code)]
pub fn unused(_: Value) -> Value {
    json!(null)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exports_build() {
        let db = crate::db::open_memory().unwrap();
        let c = db.lock().unwrap();
        crate::db::seed(&c).unwrap();
        let schema: Value = serde_json::from_str(include_str!("../docs/exemple-schema.json")).unwrap();
        crate::schema::import_schema(&c, &schema, false).unwrap();
        let pages: Value = serde_json::from_str(include_str!("../docs/exemple-pages.json")).unwrap();
        crate::import_pages::run_import(&c, &pages, false, None, "test").unwrap();
        // Capture factice 200x100 avec une zone
        let img = image::RgbaImage::from_pixel(200, 100, image::Rgba([240, 240, 240, 255]));
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img).write_to(&mut png, image::ImageFormat::Png).unwrap();
        c.execute("INSERT INTO images(mime, data, width, height) VALUES ('image/png', ?1, 200, 100)", [png.into_inner()]).unwrap();
        let iid = c.last_insert_rowid();
        let id: i64 = c.query_row("SELECT id FROM pages WHERE code='VTE010'", [], |r| r.get(0)).unwrap();
        let mut p = page_row(&c, id).unwrap().unwrap();
        for b in p["content"]["blocks"].as_array_mut().unwrap() {
            if b["type"] == "screenshot" { b["image_id"] = json!(iid); b["zones"] = json!([{"id":"z1","n":1,"x":0.1,"y":0.2,"w":0.3,"h":0.2}]); }
            if b["name"] == "Code client" { b["zone"] = json!("z1"); }
        }
        c.execute("UPDATE pages SET content=?1 WHERE id=?2", rusqlite::params![p["content"].to_string(), id]).unwrap();
        let p = page_row(&c, id).unwrap().unwrap();
        assert_eq!(field_number(&blocks(&p), blocks(&p).iter().find(|b| b["name"] == "Code client").unwrap()), Some(1));
        let pages = vec![ExportPage { page: p, depth: 0 }];
        let d = build_docx(&c, &pages, "test", &crate::cartouche::resolve(&c, Some(1), None).unwrap()).unwrap();
        assert!(d.starts_with(b"PK"));
        let x = build_xlsx(&c, &pages).unwrap();
        assert!(x.starts_with(b"PK"));
        let space: i64 = c.query_row("SELECT id FROM spaces WHERE name='SilverCS'", [], |r| r.get(0)).unwrap();
        let all = space_pages(&c, space).unwrap();
        assert!(all.len() >= 3);
        assert!(build_docx(&c, &all, "SilverCS", &crate::cartouche::Cart::off()).unwrap().starts_with(b"PK"));
        let dbid: i64 = c.query_row("SELECT id FROM dbs", [], |r| r.get(0)).unwrap();
        assert!(build_db_xlsx(&c, dbid).unwrap().starts_with(b"PK"));
        std::fs::write(std::env::temp_dir().join("silverdoc-test.docx"), d).unwrap();
        std::fs::write(std::env::temp_dir().join("silverdoc-test.xlsx"), x).unwrap();
    }
}
