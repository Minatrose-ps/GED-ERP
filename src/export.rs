//! Exports Word (.docx), Excel (.xlsx) et PDF (via le navigateur Edge/Chrome installé).
use crate::annotate::annotate;
use crate::api::{AppError, AppState, R, bad, load_image, not_found, page_row, resolve_page, resolve_table};
use crate::md::{Line, Seg, classify, inline, plain};
use axum::{
    Json, Router,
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
        .route("/api/export-target/{scope}/{id}", get(export_target))
        .route("/api/export-save/{scope}/{id}/{fmt}", axum::routing::post(export_save))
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

const FONT: &str = "Arial";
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

// ---------- Word : template « Cahier des charges » ----------

/// mm → twips (1/20 pt) et mm → EMU (images).
fn tw(mm: f64) -> i32 { (mm * 56.6929).round() as i32 }
fn twu(mm: f64) -> usize { tw(mm).max(0) as usize }
fn emu(mm: f64) -> u32 { (mm * 36000.0).max(0.0) as u32 }
/// « #e30613 » → « E30613 »
fn hexc(v: &Value, fallback: &str) -> String {
    let s: String = v.as_str().unwrap_or("").trim_start_matches('#').chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if s.len() == 6 { s.to_uppercase() } else { fallback.to_string() }
}
fn lighten_hex(hex: &str, k: f64) -> String {
    let n = u32::from_str_radix(hex, 16).unwrap_or(0x1F3A68);
    let ch = |v: u32| (v as f64 + (255.0 - v as f64) * k).round() as u32;
    format!("{:02X}{:02X}{:02X}", ch(n >> 16), ch((n >> 8) & 255), ch(n & 255))
}

/// Couleurs et mise en page du template, prêtes pour Word.
struct Kit {
    rouge: String,
    navy: String,
    bleu: String,
    actif: String,
    actif_clair: String,
    procs: Vec<(String, String, String)>,
    t: Value,
}

impl Kit {
    fn new(t: &Value, d: &Value) -> Kit {
        let col = |k: &str, f: &str| hexc(&t["colors"][k], f);
        let procs: Vec<(String, String, String)> = crate::doc::PROCESSUS.iter().map(|(k, l, c)| (k.to_string(), l.to_string(), col(k, &c[1..].to_uppercase()))).collect();
        let navy = col("navy", "1F3A68");
        let actif = procs.iter().find(|p| d["processus"].as_str() == Some(p.0.as_str())).map(|p| p.2.clone()).unwrap_or_else(|| navy.clone());
        Kit { rouge: col("rouge", "E30613"), bleu: col("bleu", "156082"), actif_clair: lighten_hex(&actif, 0.87), actif, navy, procs, t: t.clone() }
    }
    fn l(&self, el: &str, k: &str, def: f64) -> f64 { self.t["layout"][el][k].as_f64().unwrap_or(def) }
    fn text(&self, k: &str) -> String { self.t["texts"][k].as_str().unwrap_or("").to_string() }
}

/// Image du template : celle choisie dans les réglages, sinon l'image par défaut embarquée.
fn tpl_image(c: &Connection, t: &Value, key: &str) -> Option<(Vec<u8>, u32, u32)> {
    if let Some(id) = t["images"][key].as_i64() {
        if let Some(x) = image_png(c, id) { return Some(x); }
    }
    let raw: &[u8] = match key {
        "cover" => include_bytes!("../static/tpl/couverture.jpg"),
        "logo" => include_bytes!("../static/tpl/logo-hutchinson.png"),
        "logo_header" => include_bytes!("../static/tpl/logo-itpss.png"),
        "wmip" => include_bytes!("../static/tpl/we-make-it-possible.png"),
        "lisere" => include_bytes!("../static/tpl/lisere.png"),
        _ => return None,
    };
    let img = image::load_from_memory(raw).ok()?;
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some((out.into_inner(), img.width(), img.height()))
}

/// Image de couverture recadrée au format de la bande (210 × h mm) avec le bas en biais, comme le PDF.
fn cover_png(src: &[u8], h_mm: f64) -> Option<Vec<u8>> {
    let img = image::load_from_memory(src).ok()?;
    let w = 1260u32;
    let h = ((w as f64) * h_mm / 210.0).round().max(10.0) as u32;
    let mut im = img.resize_to_fill(w, h, image::imageops::FilterType::Triangle).to_rgba8();
    for y in 0..h {
        for x in 0..w {
            let edge = h as f64 - 0.14 * h as f64 * (x as f64 / w as f64);
            let px = im.get_pixel_mut(x, y);
            if y as f64 > edge { px[3] = 0; }
            else {
                // Léger assombrissement vers le bas (dégradé du PDF)
                let k = ((y as f64 / h as f64 - 0.55) / 0.45).clamp(0.0, 1.0) * 0.18;
                for i in 0..3 { px[i] = (px[i] as f64 * (1.0 - k) + 10.0 * k) as u8; }
            }
        }
    }
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(im).write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

fn run(t: &str, size: usize, color: &str) -> Run { Run::new().add_text(t).size(size).color(color) }

fn no_borders(cell: TableCell) -> TableCell {
    use TableCellBorderPosition as P;
    let n = |p| TableCellBorder::new(p).border_type(BorderType::None).size(0);
    cell.set_border(n(P::Top)).set_border(n(P::Bottom)).set_border(n(P::Left)).set_border(n(P::Right))
}

fn table_no_borders(t: Table) -> Table {
    use TableBorderPosition as P;
    let n = |p| TableBorder::new(p).border_type(BorderType::None).size(0);
    t.set_border(n(P::Top)).set_border(n(P::Bottom)).set_border(n(P::Left)).set_border(n(P::Right)).set_border(n(P::InsideH)).set_border(n(P::InsideV))
}

fn tight() -> LineSpacing { LineSpacing::new().before(0).after(0).line(240).line_rule(LineSpacingType::Auto) }

/// Champ Word (PAGE, NUMPAGES) dans un paragraphe.
fn field(p: Paragraph, instr: InstrText, size: usize, color: &str) -> Paragraph {
    let f = |r: Run| r.size(size).color(color).bold();
    p.add_run(f(Run::new().add_field_char(FieldCharType::Begin, false)))
        .add_run(f(Run::new().add_instr_text(instr)))
        .add_run(f(Run::new().add_field_char(FieldCharType::Separate, false)))
        .add_run(f(Run::new().add_text("1")))
        .add_run(f(Run::new().add_field_char(FieldCharType::End, false)))
}

/// Champ DOCPROPERTY : la valeur vient d'une propriété du document, que SilverDoc met à jour
/// dans le fichier Word à chaque nouvelle version (documents de projet sur OneDrive).
fn prop_field(p: Paragraph, name: &str, value: &str, style: impl Fn(Run) -> Run) -> Paragraph {
    p.add_run(style(Run::new().add_field_char(FieldCharType::Begin, false)))
        .add_run(style(Run::new().add_instr_text(InstrText::Unsupported(format!(" DOCPROPERTY {name} \\* MERGEFORMAT ")))))
        .add_run(style(Run::new().add_field_char(FieldCharType::Separate, false)))
        .add_run(style(Run::new().add_text(value)))
        .add_run(style(Run::new().add_field_char(FieldCharType::End, false)))
}

fn sized_pic(png: &[u8], w: u32, h: u32, width_mm: f64) -> Pic {
    let ww = emu(width_mm);
    let hh = (ww as f64 * h as f64 / w.max(1) as f64) as u32;
    Pic::new(png).size(ww, hh)
}

/// Cartouche d'en-tête : logo + site | destination, processus (4 cases), sous-processus, titre | infos.
fn header_table(c: &Connection, k: &Kit, d: &Value) -> Table {
    use TableCellBorderPosition as P;
    let s = |key: &str| d[key].as_str().unwrap_or("").to_string();
    let dash = |v: String| if v.trim().is_empty() { "—".to_string() } else { v };
    let total = k.l("header", "w", 188.0);
    let (wl, wr) = (27.0, 62.0);
    let wc = total - wl - wr;
    let frame = |p| TableCellBorder::new(p).color("94A3B8").size(8);
    let thin = |p| TableCellBorder::new(p).color("CBD5E1").size(4);
    // Gauche
    let mut left = TableCell::new().width(twu(wl), WidthType::Dxa).vertical_align(VAlignType::Center);
    if let Some((png, w, h)) = tpl_image(c, &k.t, "logo_header") {
        left = left.add_paragraph(Paragraph::new().align(AlignmentType::Center).line_spacing(tight()).add_run(Run::new().add_image(sized_pic(&png, w, h, 17.0))));
    }
    left = left.add_paragraph(Paragraph::new().align(AlignmentType::Center).line_spacing(LineSpacing::new().before(60).after(0)).add_run(run(&s("site"), 22, &k.navy).bold()));
    // Centre : tableau imbriqué de 4 colonnes
    let q = twu(wc / 4.0);
    let full = |p: Paragraph, fill: Option<&str>| {
        let mut cell = TableCell::new().grid_span(4).width(q * 4, WidthType::Dxa).vertical_align(VAlignType::Center).add_paragraph(p);
        if let Some(f) = fill { cell = cell.shading(Shading::new().fill(f)); }
        no_borders(cell).set_border(thin(P::Bottom))
    };
    let centered = || Paragraph::new().align(AlignmentType::Center).line_spacing(LineSpacing::new().before(20).after(20));
    let mut rows = vec![
        TableRow::new(vec![full(centered().add_run(run(&s("destination"), 30, &k.navy).bold()), None)]),
        TableRow::new(vec![full(centered().add_run(run(&k.text("processus"), 18, &k.navy).bold()), None)]),
        TableRow::new(k.procs.iter().map(|(key, label, col)| {
            let on = d["processus"].as_str() == Some(key.as_str());
            let cell = TableCell::new().width(q, WidthType::Dxa).vertical_align(VAlignType::Center)
                .add_paragraph(centered().add_run(run(label, 17, if on { "FFFFFF" } else { &k.navy }).bold().italic()));
            let cell = no_borders(cell).set_border(thin(P::Right));
            if on { cell.shading(Shading::new().fill(col)).set_border(thin(P::Bottom)) } else { cell.set_border(TableCellBorder::new(P::Bottom).color(&lighten_hex(col, 0.35)).size(12)) }
        }).collect()),
    ];
    if !s("sous_processus").is_empty() {
        rows.push(TableRow::new(vec![full(centered().add_run(run("Sous-processus : ", 18, &k.navy).bold()).add_run(run(&s("sous_processus"), 18, &k.actif).bold().italic()), Some(&k.actif_clair))]));
    }
    rows.push(TableRow::new(vec![no_borders(TableCell::new().grid_span(4).width(q * 4, WidthType::Dxa).vertical_align(VAlignType::Center).shading(Shading::new().fill(&k.actif_clair))
        .add_paragraph(centered().add_run(run(&s("title"), 21, "0F172A").bold())))]));
    let center_t = table_no_borders(Table::new(rows).width(q * 4, WidthType::Dxa).set_grid(vec![q; 4]).margins(TableCellMargins::new().margin(10, 40, 10, 40)));
    let center = TableCell::new().width(twu(wc), WidthType::Dxa).add_table(center_t).add_paragraph(Paragraph::new().size(2).line_spacing(LineSpacing::new().before(0).after(0).line(20).line_rule(LineSpacingType::Exact)));
    // Droite : 2 colonnes × 4 lignes
    let half = twu(wr / 2.0);
    let info = |label: &str, v: String, span: bool, bold: bool, last: bool, prop: Option<&str>| {
        let style = |r: Run| { let r = r.size(16).color(&k.navy); if bold { r.bold() } else { r.italic() } };
        let vp = Paragraph::new().line_spacing(tight());
        let vp = match prop { Some(n) => prop_field(vp, n, &dash(v), style), None => vp.add_run(style(Run::new().add_text(dash(v)))) };
        let mut cell = TableCell::new().width(if span { half * 2 } else { half }, WidthType::Dxa).vertical_align(VAlignType::Center)
            .add_paragraph(Paragraph::new().line_spacing(tight()).add_run(run(&label.to_uppercase(), 12, "64748B").bold()))
            .add_paragraph(vp);
        if span { cell = cell.grid_span(2); }
        let cell = no_borders(cell);
        let cell = if last { cell } else { cell.set_border(thin(P::Bottom)) };
        if span { cell } else { cell.set_border(thin(P::Right)) }
    };
    let right_t = table_no_borders(Table::new(vec![
        TableRow::new(vec![info("Nature", s("nature"), false, false, false, None), info("Sous-nature", s("sous_nature"), false, false, false, None)]),
        TableRow::new(vec![info("Type de document", s("type_doc"), true, false, false, None)]),
        TableRow::new(vec![info("Rédacteur", s("redacteur"), false, false, false, None), info("Version", s("version"), false, true, false, Some("SD_Version"))]),
        TableRow::new(vec![info("Date création", s("created"), false, false, true, None), info("Date modification", s("updated"), false, false, true, Some("SD_Updated"))]),
    ]).width(half * 2, WidthType::Dxa).set_grid(vec![half, half]).margins(TableCellMargins::new().margin(15, 70, 15, 70)));
    let right = TableCell::new().width(twu(wr), WidthType::Dxa).add_table(right_t).add_paragraph(Paragraph::new().size(2).line_spacing(LineSpacing::new().before(0).after(0).line(20).line_rule(LineSpacingType::Exact)));
    let cells: Vec<TableCell> = [left, center, right].into_iter().map(|c| c.set_border(frame(P::Top)).set_border(frame(P::Bottom)).set_border(frame(P::Left)).set_border(frame(P::Right))).collect();
    Table::new(vec![TableRow::new(cells)])
        .width(twu(total), WidthType::Dxa)
        .set_grid(vec![twu(wl), twu(wc), twu(wr)])
        .indent(tw(k.l("header", "x", 12.0) - k.l("body", "left", 20.0)))
        .margins(TableCellMargins::new().margin(0, 0, 0, 0))
}

/// Pied : nom du document · classification | Page n / N + logo ; mention de propriété dessous.
fn footer_cdc(c: &Connection, k: &Kit, d: &Value) -> Footer {
    use TableCellBorderPosition as P;
    let s = |key: &str| d[key].as_str().unwrap_or("").to_string();
    let x0 = k.l("f_doc", "x", 14.0);
    let total = 210.0 - x0 - 12.0;
    let top = |cell: TableCell| no_borders(cell).set_border(TableCellBorder::new(P::Top).color(&k.navy).size(6));
    let leftc = top(TableCell::new().width(twu(total - 60.0), WidthType::Dxa).vertical_align(VAlignType::Center)
        .add_paragraph(Paragraph::new().line_spacing(LineSpacing::new().before(60).after(0)).add_run(run(&s("title"), 16, &k.rouge).bold()).add_run(run(&format!("  ·  {}", s("classification_label")), 16, "64748B"))));
    let mut p = Paragraph::new().align(AlignmentType::Right).line_spacing(LineSpacing::new().before(40).after(0)).add_run(run("Page ", 18, &k.navy).bold());
    p = field(p, InstrText::PAGE(InstrPAGE::new()), 18, &k.navy);
    p = p.add_run(run(" / ", 18, &k.navy).bold());
    p = field(p, InstrText::NUMPAGES(InstrNUMPAGES::new()), 18, &k.navy);
    if let Some((png, w, h)) = tpl_image(c, &k.t, "wmip") {
        p = p.add_run(run("    ", 18, &k.navy)).add_run(Run::new().add_image(sized_pic(&png, w, h, k.l("f_logo", "w", 26.0).min(40.0))));
    }
    let rightc = top(TableCell::new().width(twu(60.0), WidthType::Dxa).vertical_align(VAlignType::Center).add_paragraph(p));
    let t = table_no_borders(Table::new(vec![TableRow::new(vec![leftc, rightc])]).width(twu(total), WidthType::Dxa).set_grid(vec![twu(total - 60.0), twu(60.0)])
        .indent(tw(x0 - k.l("body", "left", 20.0))).margins(TableCellMargins::new().margin(0, 0, 0, 0)));
    Footer::new().add_table(t).add_paragraph(Paragraph::new().align(AlignmentType::Center).line_spacing(LineSpacing::new().before(40).after(0)).add_run(run(&k.text("property"), 14, &k.rouge).italic()))
}

/// Paragraphe de tête de l'en-tête : liseré de gauche, posé sur la page.
fn lisere_para(c: &Connection, k: &Kit) -> Paragraph {
    let mut p = Paragraph::new().line_spacing(LineSpacing::new().before(0).after(0).line(20).line_rule(LineSpacingType::Exact)).size(2);
    if let Some((png, _, _)) = tpl_image(c, &k.t, "lisere") {
        p = p.add_run(Run::new().add_image(Pic::new(&png).size(emu(4.5), emu(297.0)).floating().overlapping().relative_from_h(RelativeFromHType::Page).relative_from_v(RelativeFromVType::Page).offset_x(0).offset_y(0)));
    }
    p
}

/// Couverture : image en biais, type, titre sans version, tableau d'informations, classification, logo.
fn cover(c: &Connection, mut doc: Docx, k: &Kit, d: &Value) -> Docx {
    use TableCellBorderPosition as P;
    let s = |key: &str| d[key].as_str().unwrap_or("").to_string();
    let dash = |v: String| if v.trim().is_empty() { "—".to_string() } else { v };
    let ch = k.l("cover_img", "h", 152.0);
    // Images flottantes posées sur la page
    let mut anchor = Paragraph::new().line_spacing(tight()).size(2);
    if let Some(png) = tpl_image(c, &k.t, "cover").and_then(|(png, _, _)| cover_png(&png, ch)) {
        anchor = anchor.add_run(Run::new().add_image(Pic::new(&png).size(emu(210.0), emu(ch)).floating().overlapping().relative_from_h(RelativeFromHType::Page).relative_from_v(RelativeFromVType::Page).offset_x(0).offset_y(0)));
    }
    if let Some((png, w, h)) = tpl_image(c, &k.t, "logo") {
        let lw = k.l("c_logo", "w", 72.0);
        anchor = anchor.add_run(Run::new().add_image(sized_pic(&png, w, h, lw).floating().overlapping().relative_from_h(RelativeFromHType::Page).relative_from_v(RelativeFromVType::Page)
            .offset_x(emu(k.l("c_logo", "x", 14.0)) as i32).offset_y(emu(k.l("c_logo", "y", 274.0)) as i32)));
    }
    doc = doc.add_paragraph(anchor);
    let framed = |p: Paragraph, el: &str, w: f64| p.h_anchor("page").v_anchor("page").frame_x(tw(k.l(el, "x", 24.0))).frame_y(tw(k.l(el, "y", 160.0))).frame_width(twu(w) as u32).wrap("around");
    let tfs = k.l("c_type", "fs", 13.0);
    doc = doc.add_paragraph(framed(Paragraph::new().line_spacing(tight())
        .add_run(run(&s("type_doc").to_uppercase(), (tfs * 2.0) as usize, &k.navy).bold().character_spacing((tfs * 2.8) as i32))
        .add_run(Run::new().add_break(BreakType::TextWrapping))
        .add_run(run("▬▬▬", 16, &k.navy)), "c_type", 150.0));
    let fs = k.l("c_title", "fs", 26.0);
    doc = doc.add_paragraph(framed(Paragraph::new().line_spacing(tight()).add_run(run(&s("title"), (fs * 2.0) as usize, &k.rouge)), "c_title", k.l("c_title", "w", 166.0)));
    // Bloc d'informations : tableau posé sur la page, filet bleu marine à gauche
    let iw = k.l("c_info", "w", 128.0);
    let (w1, w2) = (34.0, iw - 34.0 - 6.0);
    let line = |p| TableCellBorder::new(p).color("CBD5E1").size(4);
    let row = |label: &str, v: String, prop: &str| TableRow::new(vec![
        no_borders(TableCell::new().width(twu(w1), WidthType::Dxa).add_paragraph(Paragraph::new().line_spacing(LineSpacing::new().before(70).after(70)).add_run(run(label, 20, "64748B")))).set_border(line(P::Bottom)),
        no_borders(TableCell::new().width(twu(w2), WidthType::Dxa).add_paragraph(prop_field(Paragraph::new().line_spacing(LineSpacing::new().before(70).after(70)), prop, &dash(v), |r: Run| r.size(20).color(&k.navy).italic()))).set_border(line(P::Bottom)),
    ]);
    let cls = s("classification");
    let pill = match cls.as_str() { "C1" => "16A34A", "C3" => "EA580C", "C4" => "B91C1C", _ => "2563EB" };
    let span = |p: Paragraph| TableRow::new(vec![no_borders(TableCell::new().grid_span(2).width(twu(w1 + w2), WidthType::Dxa).add_paragraph(p))]);
    let rows = vec![
        row(&k.text("l_author"), s("last_author"), "SD_LastAuthor"),
        row(&k.text("l_valid"), s("valideur"), "SD_Valideur"),
        row(&k.text("l_created"), s("created"), "SD_Created"),
        row(&k.text("l_updated"), s("updated"), "SD_Updated"),
        row(&k.text("l_version"), if s("version").is_empty() { String::new() } else { format!("V{}", s("version")) }, "SD_VersionV"),
        span(Paragraph::new().line_spacing(LineSpacing::new().before(240).after(0)).add_run(run(&format!("{}   ", k.text("l_class")), 20, "64748B"))
            .add_run(run(&format!(" {cls} "), 18, "FFFFFF").bold().shading(Shading::new().fill(pill)))
            .add_run(run(&format!("   {}", s("classification_label").split_once(" - ").map(|x| x.1.to_string()).unwrap_or_default()), 20, "64748B"))),
        span(Paragraph::new().line_spacing(LineSpacing::new().before(320).after(0)).add_run(run(&k.text("org1"), 22, &k.bleu)).add_run(run(if k.text("org1").is_empty() || k.text("org2").is_empty() { "" } else { " – " }, 22, &k.bleu)).add_run(run(&k.text("org2"), 22, &k.navy).bold())),
        span(Paragraph::new().line_spacing(LineSpacing::new().before(40).after(0)).add_run(run(&k.text("property"), 16, &k.rouge).italic())),
    ];
    let info = table_no_borders(Table::new(rows).width(twu(w1 + w2), WidthType::Dxa).set_grid(vec![twu(w1), twu(w2)]))
        .set_border(TableBorder::new(TableBorderPosition::Left).color(&k.navy).size(14).border_type(BorderType::Single))
        .margins(TableCellMargins::new().margin(0, 0, 0, twu(6.0)))
        .position(TablePositionProperty::new().horizontal_anchor("page").vertical_anchor("page").position_x(tw(k.l("c_info", "x", 62.0))).position_y(tw(k.l("c_info", "y", 204.0))));
    doc.add_table(info).add_paragraph(Paragraph::new().add_run(Run::new().add_break(BreakType::Page)))
}

/// Entrée du sommaire : niveau (1 ou 2), numéro (« 3.1 »), titre, signet et page estimée.
#[derive(Clone)]
struct TocEntry { level: usize, num: String, title: String, bm: String, page: usize }

/// Numérotation des chapitres (1., 2.) et sections (2.1.) ; au-delà, titres sans numéro.
/// Chaque titre numéroté reçoit un signet (cible du sommaire) et une page estimée,
/// affichée dans le sommaire jusqu'à ce que Word recalcule les champs à l'ouverture.
/// `dry` : passage à blanc (sommaire), sans décoder les images ni les captures.
struct Num { n1: usize, n2: usize, bid: usize, log: Vec<TocEntry>, page: usize, y: f64, dry: bool }

/// Hauteur utile d'une page (mm), hors en-tête et pied.
const BODY_H: f64 = 214.0;

impl Num {
    fn new() -> Self { Num { n1: 0, n2: 0, bid: 0, log: vec![], page: 2, y: 0.0, dry: false } }
    /// Avance la position estimée de `mm` (saut de page si la page est pleine).
    fn adv(&mut self, mm: f64) {
        if self.y + mm > BODY_H && self.y > 0.0 { self.page += 1; self.y = 0.0; }
        self.y += mm;
        while self.y > BODY_H { self.page += 1; self.y -= BODY_H; }
    }
    /// Paragraphe de texte : ~95 caractères par ligne de 5 mm.
    fn text(&mut self, t: &str) {
        let lines: f64 = t.lines().map(|l| (l.chars().count() as f64 / 95.0).ceil().max(1.0)).sum();
        self.adv(lines.max(1.0) * 5.0 + 2.0);
    }
    fn heading(&mut self, level: usize, title: &str, k: &Kit, page_break: bool) -> Paragraph {
        let (style, num) = match level {
            0 | 1 => { self.n1 += 1; self.n2 = 0; ("Heading1", format!("{}.", self.n1)) }
            2 => { self.n2 += 1; ("Heading2", format!("{}.{}.", self.n1, self.n2)) }
            _ => ("Heading3", String::new()),
        };
        if page_break && self.y > 0.0 { self.page += 1; self.y = 0.0; }
        self.adv(if level <= 1 { 16.0 } else { 11.0 });
        let mut p = Paragraph::new().style(style).keep_next(true).page_break_before(page_break);
        let bm = format!("_SD_{}", num.trim_end_matches('.').replace('.', "_"));
        if !num.is_empty() {
            self.bid += 1;
            p = p.add_bookmark_start(self.bid, &bm);
            self.log.push(TocEntry { level: level.max(1), num: num.trim_end_matches('.').to_string(), title: title.to_string(), bm, page: self.page });
            p = p.add_run(Run::new().add_text(format!("{num}  ")).bold().color(&k.rouge));
        }
        p = p.add_run(Run::new().add_text(title));
        if !num.is_empty() { p = p.add_bookmark_end(self.bid); }
        p
    }
}

/// Champ PAGEREF vers un signet (valeur estimée en attendant la mise à jour par Word).
fn pageref(mut p: Paragraph, bm: &str, page: usize, style: impl Fn(Run) -> Run) -> Paragraph {
    p = p.add_run(style(Run::new().add_field_char(FieldCharType::Begin, false)))
        .add_run(style(Run::new().add_instr_text(InstrText::Unsupported(format!(" PAGEREF {bm} \\h ")))))
        .add_run(style(Run::new().add_field_char(FieldCharType::Separate, false)))
        .add_run(style(Run::new().add_text(page.to_string())))
        .add_run(style(Run::new().add_field_char(FieldCharType::End, false)));
    p
}

/// Couleur `hex` éclaircie vers le blanc (`t` = part de blanc).
fn lighten(hex: &str, t: f64) -> String {
    let h = hex.trim_start_matches('#');
    let c = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0) as f64;
    let m = |v: f64| (v + (255.0 - v) * t).round() as u8;
    format!("{:02X}{:02X}{:02X}", m(c(0)), m(c(2)), m(c(4)))
}

/// Sommaire au style du modèle PDF : une carte par chapitre (liseré rouge, gros numéro rouge,
/// titre bleu marine, pastille de page), sections en dessous avec points de conduite.
fn toc_cards(mut doc: Docx, entries: &[TocEntry], pages: usize, k: &Kit) -> Docx {
    use TableBorderPosition as B;
    let chapters = entries.iter().filter(|e| e.level == 1).count();
    let sections = entries.len() - chapters;
    let grey = "64748B";
    // Ligne d'introduction : « 4 chapitres · 3 sections · 7 pages »
    let mut intro = Paragraph::new().line_spacing(LineSpacing::new().before(0).after(tw(5.0) as u32))
        .add_run(run(&chapters.to_string(), 18, &k.navy).bold()).add_run(run(if chapters > 1 { " chapitres      " } else { " chapitre      " }, 18, grey))
        .add_run(run(&sections.to_string(), 18, &k.navy).bold()).add_run(run(if sections > 1 { " sections      " } else { " section      " }, 18, grey));
    let st = |r: Run| r.size(18).color(&k.navy).bold();
    intro = intro.add_run(st(Run::new().add_field_char(FieldCharType::Begin, false)))
        .add_run(st(Run::new().add_instr_text(InstrText::Unsupported(" NUMPAGES ".into()))))
        .add_run(st(Run::new().add_field_char(FieldCharType::Separate, false)))
        .add_run(st(Run::new().add_text(pages.to_string())))
        .add_run(st(Run::new().add_field_char(FieldCharType::End, false)))
        .add_run(run(" pages", 18, grey));
    doc = doc.add_paragraph(intro);
    let width = 174.0;
    let (wn, wp) = (13.0, 20.0);
    let wt = width - wn - wp;
    let fill = "F8FAFC";
    let sub_line = lighten(&k.rouge, 0.55);
    let mut i = 0;
    while i < entries.len() {
        let e = &entries[i];
        let mut kids = vec![];
        let mut j = i + 1;
        while j < entries.len() && entries[j].level > 1 { kids.push(&entries[j]); j += 1; }
        if e.level > 1 { kids.insert(0, e); }
        i = j;
        let cell = |w: f64| TableCell::new().width(twu(w), WidthType::Dxa).shading(Shading::new().fill(fill)).vertical_align(VAlignType::Center);
        let tight = |p: Paragraph| p.line_spacing(LineSpacing::new().before(0).after(0));
        let mut rows = vec![];
        if e.level == 1 {
            let n = cell(wn).add_paragraph(tight(Paragraph::new().align(AlignmentType::Center)).add_run(run(&e.num, 34, &k.rouge).bold()));
            let t = cell(wt).add_paragraph(tight(Paragraph::new()).add_hyperlink(Hyperlink::new(&e.bm, HyperlinkType::Anchor).add_run(run(&e.title, 23, &k.navy).bold())));
            let pill = |r: Run| r.size(18).color("FFFFFF").bold().shading(Shading::new().fill(&k.navy));
            let mut pp = tight(Paragraph::new().align(AlignmentType::Right)).add_run(pill(Run::new().add_text("\u{a0}\u{a0}")));
            pp = pageref(pp, &e.bm, e.page, pill).add_run(pill(Run::new().add_text("\u{a0}\u{a0}")));
            let pg = cell(wp).add_paragraph(pp);
            rows.push(TableRow::new(vec![n, t, pg]).row_height(twu(10.0) as f32));
        }
        if !kids.is_empty() {
            let mut c2 = cell(wt + wp).grid_span(2).vertical_align(VAlignType::Top)
                .set_borders(TableCellBorders::with_empty().set(TableCellBorder::new(TableCellBorderPosition::Left).color(&sub_line).size(12)));
            let right = twu(wt + wp - 4.0);
            for s in &kids {
                let mut p = Paragraph::new().line_spacing(LineSpacing::new().before(tw(1.0) as u32).after(tw(1.0) as u32))
                    .indent(Some(tw(2.5)), None, None, None)
                    .add_tab(Tab::new().val(TabValueType::Left).pos(twu(12.0)))
                    .add_tab(Tab::new().val(TabValueType::Right).leader(TabLeaderType::Dot).pos(right))
                    .add_run(run(&s.num, 19, &k.rouge).bold())
                    .add_run(Run::new().add_tab().size(19))
                    .add_hyperlink(Hyperlink::new(&s.bm, HyperlinkType::Anchor).add_run(run(&s.title, 19, "334155")))
                    .add_run(Run::new().add_tab().size(19).color("CBD5E1"));
                p = pageref(p, &s.bm, s.page, |r: Run| r.size(19).color(&k.navy).bold());
                c2 = c2.add_paragraph(p);
            }
            rows.push(TableRow::new(vec![cell(wn).add_paragraph(Paragraph::new().size(4)), c2]));
        }
        let border = |p| TableBorder::new(p).color("E2E8F0").size(4).border_type(BorderType::Single);
        let table = Table::new(rows).width(twu(width), WidthType::Dxa).set_grid(vec![twu(wn), twu(wt), twu(wp)])
            .set_border(border(B::Top)).set_border(border(B::Bottom)).set_border(border(B::Right))
            .set_border(TableBorder::new(B::Left).color(&k.rouge).size(28).border_type(BorderType::Single))
            .set_border(TableBorder::new(B::InsideH).border_type(BorderType::None))
            .set_border(TableBorder::new(B::InsideV).border_type(BorderType::None))
            .margins(TableCellMargins::new().margin(tw(1.6) as usize, tw(3.0) as usize, tw(1.6) as usize, tw(2.0) as usize));
        doc = doc.add_table(table).add_paragraph(Paragraph::new().size(10).line_spacing(LineSpacing::new().before(0).after(0)).add_run(Run::new().add_text(" ").size(10)));
    }
    doc
}

fn docx_page(c: &Connection, mut doc: Docx, p: &Value, base: usize, num: &mut Num, k: &Kit, first_break: &mut bool) -> Docx {
    let kind = p["kind"].as_str().unwrap_or("libre");
    let title = p["title"].as_str().unwrap_or("");
    let mut brk = || std::mem::replace(first_break, false);
    if kind == "dossier" {
        let b = brk();
        return doc.add_paragraph(num.heading(base.max(1), title, k, b));
    }
    // Document Word d'un projet exporté avec son dossier : un renvoi vers le fichier
    if kind == "fichier" && blocks(p).is_empty() {
        let b = brk();
        doc = doc.add_paragraph(num.heading(base.max(1), title, k, b));
        let name = p["content"]["file"]["name"].as_str().unwrap_or("");
        return doc.add_paragraph(Paragraph::new().add_run(Run::new().add_text(format!("Document joint : {name}")).italic().color("64748B")));
    }
    let bl = blocks(p);
    let starts_with_heading = bl.first().is_some_and(|b| b["type"] == "heading");
    let mut intro_done = false;
    let intro = |mut doc: Docx| -> Docx {
        if !p["summary"].as_str().unwrap_or("").is_empty() {
            doc = doc.add_paragraph(para_with(p["summary"].as_str().unwrap(), None).italic().color(&k.bleu));
        }
        deps_table(c, doc, p, kind)
    };
    if base > 0 {
        let b = brk();
        doc = doc.add_paragraph(num.heading(base, title, k, b));
        doc = intro(doc); intro_done = true;
    } else if !starts_with_heading {
        let b = brk();
        doc = doc.add_paragraph(num.heading(1, title, k, b));
        doc = intro(doc); intro_done = true;
    }
    for b in &bl {
        let text = b["text"].as_str().unwrap_or("");
        match b["type"].as_str().unwrap_or("") {
            "heading" => {
                if text.trim().is_empty() { continue; }
                let l = b["level"].as_u64().unwrap_or(2) as usize;
                let lvl = if base > 0 { base + if l <= 2 { 1 } else { 2 } } else if l <= 2 { 1 } else { 2 };
                let br = brk();
                doc = doc.add_paragraph(num.heading(lvl.min(3), &plain(text), k, br));
                if !intro_done { doc = intro(doc); intro_done = true; }
            }
            "text" => {
                num.text(text);
                for para in text_paragraphs(text, None) { doc = doc.add_paragraph(para.align(AlignmentType::Both)); }
            }
            "callout" => {
                let (fill, border, icon) = match b["variant"].as_str().unwrap_or("info") {
                    "warn" => ("FFFBEB", "F59E0B", "⚠ Attention"),
                    "danger" => ("FEF2F2", "DC2626", "⛔ Important"),
                    "tip" => ("F0FDF4", "16A34A", "💡 Astuce"),
                    _ => ("EFF6FF", "156082", "ℹ Information"),
                };
                let mut paras = vec![Paragraph::new().add_run(Run::new().add_text(icon).bold().color(border).size(18))];
                paras.extend(text_paragraphs(text, None));
                num.text(text); num.adv(10.0);
                doc = doc.add_table(shaded_box(paras, fill, border)).add_paragraph(Paragraph::new());
            }
            "code" => {
                num.adv(text.lines().count() as f64 * 4.5 + 8.0);
                let paras = text.lines().map(|l| Paragraph::new().add_run(Run::new().add_text(l).fonts(RunFonts::new().ascii(MONO).hi_ansi(MONO)).size(17))).collect();
                doc = doc.add_table(shaded_box(paras, "F8FAFC", "CBD5E1")).add_paragraph(Paragraph::new());
            }
            "table" => {
                let rows_v = b["rows"].as_array().cloned().unwrap_or_default();
                num.adv(rows_v.len() as f64 * 7.0 + 5.0);
                let header = b["header"].as_bool().unwrap_or(true);
                let ncols = rows_v.iter().map(|r| r.as_array().map(Vec::len).unwrap_or(0)).max().unwrap_or(1).max(1);
                let width = twu(210.0 - k.l("body", "left", 20.0) - k.l("body", "right", 16.0));
                let cw = width / ncols;
                use TableCellBorderPosition as P;
                let rows: Vec<TableRow> = rows_v.iter().enumerate().map(|(i, r)| {
                    let mut cells: Vec<TableCell> = r.as_array().cloned().unwrap_or_default().iter().map(|cell| {
                        let txt = cell.as_str().unwrap_or("");
                        let tc = no_borders(TableCell::new().width(cw, WidthType::Dxa));
                        if i == 0 && header {
                            tc.shading(Shading::new().fill(&k.navy)).add_paragraph(Paragraph::new().add_run(Run::new().add_text(plain(txt)).bold().size(19).color("FFFFFF")))
                        } else {
                            let mut tc = tc.set_border(TableCellBorder::new(P::Bottom).color("CBD5E1").size(4));
                            let paras = text_paragraphs(txt, Some(19));
                            if paras.is_empty() { tc = tc.add_paragraph(Paragraph::new()); }
                            for p in paras { tc = tc.add_paragraph(p); }
                            tc
                        }
                    }).collect();
                    while cells.len() < ncols { cells.push(no_borders(TableCell::new().width(cw, WidthType::Dxa)).add_paragraph(Paragraph::new())); }
                    TableRow::new(cells)
                }).collect();
                if !rows.is_empty() {
                    doc = doc.add_table(table_no_borders(Table::new(rows).width(cw * ncols, WidthType::Dxa).set_grid(vec![cw; ncols]).margins(TableCellMargins::new().margin(50, 100, 50, 100)))).add_paragraph(Paragraph::new());
                }
            }
            "image" | "diagram" => {
                num.adv(95.0);
                if let Some((png, w, h)) = b["image_id"].as_i64().filter(|_| !num.dry).and_then(|id| image_png(c, id)) {
                    doc = doc.add_paragraph(Paragraph::new().add_run(Run::new().add_image(pic(png, w, h, 16.5))).align(AlignmentType::Center));
                }
                if !b["caption"].as_str().unwrap_or("").is_empty() {
                    doc = doc.add_paragraph(Paragraph::new().add_run(Run::new().add_text(b["caption"].as_str().unwrap()).italic().size(17).color("64748B")).align(AlignmentType::Center));
                }
            }
            "screenshot" => {
                num.adv(95.0);
                if let Some((png, w, h)) = (!num.dry).then(|| shot_png(c, b)).flatten() {
                    doc = doc.add_paragraph(Paragraph::new().add_run(Run::new().add_image(pic(png, w, h, 16.5))).align(AlignmentType::Center).keep_next(true));
                }
                if !b["caption"].as_str().unwrap_or("").is_empty() {
                    doc = doc.add_paragraph(Paragraph::new().add_run(Run::new().add_text(b["caption"].as_str().unwrap()).italic().size(17).color("64748B")).align(AlignmentType::Center));
                }
            }
            "field" => {
                num.text(text); num.adv(9.0);
                let n = field_number(&bl, b).map(|n| n.to_string()).unwrap_or_else(|| "•".into());
                let numc = TableCell::new().width(600, WidthType::Dxa).shading(Shading::new().fill("E11D48")).vertical_align(VAlignType::Center)
                    .add_paragraph(Paragraph::new().add_run(Run::new().add_text(n).bold().color("FFFFFF")).align(AlignmentType::Center));
                let mut head = Paragraph::new().add_run(Run::new().add_text(b["name"].as_str().unwrap_or("")).bold().color(&k.navy));
                if !b["column"].as_str().unwrap_or("").is_empty() {
                    let col = b["column"].as_str().unwrap();
                    let ty = resolve_table(c, col).and_then(|t| t["column"]["type"].as_str().map(String::from)).unwrap_or_default();
                    head = head.add_run(Run::new().add_text(format!("   {col}{}", if ty.is_empty() { String::new() } else { format!(" ({ty})") })).fonts(RunFonts::new().ascii(MONO).hi_ansi(MONO)).size(17).color("BE185D"));
                }
                if b["mandatory"].as_bool().unwrap_or(false) {
                    head = head.add_run(Run::new().add_text("   Obligatoire").bold().size(16).color("DC2626"));
                }
                let mut cell = TableCell::new().width(9000, WidthType::Dxa).add_paragraph(head);
                if !b["default"].as_str().unwrap_or("").is_empty() {
                    cell = cell.add_paragraph(Paragraph::new().add_run(Run::new().add_text(format!("Valeur par défaut : {}", b["default"].as_str().unwrap())).size(17).color("475569")));
                }
                for para in text_paragraphs(text, Some(19)) { cell = cell.add_paragraph(para); }
                let grey = |pos| TableCellBorder::new(pos).color("E2E8F0");
                let cell = cell.set_border(grey(TableCellBorderPosition::Top)).set_border(grey(TableCellBorderPosition::Bottom)).set_border(grey(TableCellBorderPosition::Right));
                doc = doc.add_table(Table::new(vec![TableRow::new(vec![numc, cell])]).width(9600, WidthType::Dxa).set_grid(vec![600, 9000])).add_paragraph(Paragraph::new().size(8));
            }
            "divider" => {
                num.adv(6.0);
                doc = doc.add_paragraph(Paragraph::new().add_run(Run::new().add_text("─".repeat(60)).color("CBD5E1")).align(AlignmentType::Center));
            }
            _ => {}
        }
    }
    doc
}

/// Tableau des dépendances (VE, paramètres, tables…), regroupées par type comme à l'écran.
fn deps_table(c: &Connection, mut doc: Docx, p: &Value, kind: &str) -> Docx {
    let deps = deps_of(c, p);
    if deps.is_empty() { return doc; }
    let order = [("ve", "Variables d'environnement"), ("param", "Tables de paramétrage"), ("table", "Tables de la base"), ("menu", "Menus"), ("prog", "Programmes"), ("ecran", "Écrans"), ("procedure", "Procédures"), ("db", "Schémas de base de données"), ("page", "Pages liées")];
    let mut rows = vec![];
    for (k, label) in order {
        let mut seen: Vec<String> = vec![];
        let mut para = Paragraph::new();
        let mut group: Vec<_> = deps.iter().filter(|d| d.0 == k).collect();
        group.sort_by_key(|d| d.3.is_empty() || d.3 == "champ");
        for (dk, code, _, usage) in group {
            let code = if k == "table" && usage == "champ" { code.split('.').next().unwrap_or(code).to_string() } else { code.clone() };
            if seen.iter().any(|x| x.eq_ignore_ascii_case(&code)) { continue; }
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
        Table::new(rows).width(9600, WidthType::Dxa).set_grid(vec![2600, 7000])
            .set_border(grey(TableBorderPosition::Top)).set_border(grey(TableBorderPosition::Bottom))
            .set_border(grey(TableBorderPosition::Left)).set_border(grey(TableBorderPosition::Right))
            .set_border(grey(TableBorderPosition::InsideH))
            .set_border(TableBorder::new(TableBorderPosition::InsideV).border_type(BorderType::None)),
    );
    doc.add_paragraph(Paragraph::new())
}

fn docx_styles(doc: Docx, k: &Kit) -> Docx {
    let st = |id: &str, name: &str, size: usize, color: &str| {
        Style::new(id, StyleType::Paragraph).name(name).size(size).color(color).fonts(RunFonts::new().ascii(FONT).hi_ansi(FONT))
    };
    doc.default_fonts(RunFonts::new().ascii(FONT).hi_ansi(FONT).cs(FONT))
        .default_size(21)
        .add_style(st("Heading1", "heading 1", 36, &k.rouge).outline_lvl(0).line_spacing(LineSpacing::new().before(280).after(160)))
        .add_style(st("Heading2", "heading 2", 26, &k.rouge).outline_lvl(1).line_spacing(LineSpacing::new().before(240).after(80)))
        .add_style(st("Heading3", "heading 3", 22, &k.navy).bold().outline_lvl(2).line_spacing(LineSpacing::new().before(160).after(60)))
        .add_style(st("ToC1", "toc 1", 23, &k.navy).bold().line_spacing(LineSpacing::new().before(160).after(40)))
        .add_style(st("ToC2", "toc 2", 20, "334155").indent(Some(480), None, None, None).line_spacing(LineSpacing::new().before(20).after(20)))
}

/// Ordre d'export : (niveau, page). Dossier = titre de chapitre ; sous-dossier / page = section.
fn walk_tree(c: &Connection, space: i64, parent: Option<i64>, depth: usize, out: &mut Vec<(usize, Value)>) -> R<()> {
    let ids: Vec<i64> = {
        let mut st = c.prepare("SELECT id FROM pages WHERE space_id=?1 AND parent_id IS ?2 AND is_template=0 ORDER BY position, title")?;
        st.query_map(rusqlite::params![space, parent], |r| r.get(0))?.collect::<Result<_, _>>()?
    };
    for id in ids {
        if let Some(p) = page_row(c, id)? {
            out.push((depth, p));
            walk_tree(c, space, Some(id), depth + 1, out)?;
        }
        if out.len() > 5000 { break; }
    }
    Ok(())
}

/// Document Word complet : couverture, historique, sommaire, puis le contenu numéroté.
/// `scope` : une page (ou un dossier et son contenu) ou tout un espace.
fn build_docx(c: &Connection, page: Option<i64>, space: Option<i64>) -> R<Vec<u8>> {
    let t = crate::doc::load_template(c);
    let d = match (page, space) {
        (Some(p), _) => crate::doc::resolve_doc(c, p)?,
        (None, Some(s)) => crate::doc::resolve_space_doc(c, s)?,
        _ => return Err(bad("Rien à exporter")),
    };
    let k = Kit::new(&t, &d);
    let (top, bottom, left, right) = (k.l("body", "top", 52.0), k.l("body", "bottom", 26.0), k.l("body", "left", 20.0), k.l("body", "right", 16.0));
    let mut doc = docx_styles(Docx::new(), &k)
        .page_size(11906, 16838)
        .page_margin(PageMargin::new().top(tw(top)).bottom(tw(bottom)).left(tw(left)).right(tw(right)).header(tw(k.l("header", "y", 8.0))).footer(tw(6.0)));
    doc = doc
        .header(Header::new().add_paragraph(lisere_para(c, &k)).add_table(header_table(c, &k, &d)))
        .footer(footer_cdc(c, &k, &d))
        .first_header(Header::new().add_paragraph(Paragraph::new()))
        .first_footer(Footer::new().add_paragraph(Paragraph::new()));
    let now: String = c.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ','now')", [], |r| r.get(0))?;
    doc = doc.created_at(&now).updated_at(&now);
    for (name, value) in crate::fichiers::doc_props(&d) { doc = doc.custom_property(name, value); }
    doc = doc.custom_property("SD_Created", if d["created"].as_str().unwrap_or("").is_empty() { "—".to_string() } else { d["created"].as_str().unwrap_or("").to_string() });
    if let Some(id) = page { doc = doc.custom_property("SD_PageId", id.to_string()); }
    doc = cover(c, doc, &k, &d);
    // Premier passage, à blanc : titres du contenu (numéros, signets, pages estimées) pour le sommaire
    let mut pre = Num::new();
    pre.n1 = 2;
    pre.page = 0;
    pre.y = 1.0;
    pre.dry = true;
    content_docx(c, Docx::new(), page, space, &mut pre, &k)?;
    let hist = d["history"].as_array().cloned().unwrap_or_default();
    // 1. Historique (page 2)
    let mut num = Num::new();
    doc = doc.add_paragraph(num.heading(1, &k.text("historique"), &k, false));
    {
        use TableCellBorderPosition as P;
        let cols = [(24.0, "Date"), (20.0, "Version"), (34.0, "Auteur"), (72.0, "Description"), (24.0, "Pages modifiées")];
        let headr = TableRow::new(cols.iter().map(|(w, l)| no_borders(TableCell::new().width(twu(*w), WidthType::Dxa)).set_border(TableCellBorder::new(P::Bottom).color(&k.rouge).size(12))
            .vertical_align(VAlignType::Bottom).add_paragraph(Paragraph::new().add_run(run(l, 19, &k.rouge).bold().italic()))).collect());
        let mut rows = vec![headr];
        for (i, h) in hist.iter().enumerate() {
            let g = |key: &str| h[key].as_str().unwrap_or("").to_string();
            // Comme le PDF : 1re, 3e… lignes sur fond gris clair
            let fill = if i % 2 == 0 { "F1F5F9" } else { "FFFFFF" };
            let cell = |w: f64, p: Paragraph| no_borders(TableCell::new().width(twu(w), WidthType::Dxa)).shading(Shading::new().fill(fill)).set_border(TableCellBorder::new(P::Bottom).color("E2E8F0").size(4)).add_paragraph(p);
            let pill = |r: Run| r.size(15).color("FFFFFF").bold().shading(Shading::new().fill(&k.navy));
            rows.push(TableRow::new(vec![
                cell(24.0, Paragraph::new().add_run(run(&g("date"), 19, "1E293B").bold().italic())),
                cell(20.0, Paragraph::new().add_run(pill(Run::new().add_text(format!("\u{a0}\u{a0}{}\u{a0}\u{a0}", g("version")))))),
                cell(34.0, Paragraph::new().add_run(run(&g("auteur"), 19, "1E293B").italic())),
                cell(72.0, Paragraph::new().add_run(run(&g("description"), 19, "1E293B").italic())),
                cell(24.0, Paragraph::new().add_run(run(&{ let x = g("pages"); if x.is_empty() { "–".to_string() } else { x } }, 19, "1E293B").italic())),
            ]));
        }
        let pad = twu(2.0);
        doc = doc.add_table(table_no_borders(Table::new(rows).width(twu(174.0), WidthType::Dxa).set_grid(cols.iter().map(|(w, _)| twu(*w)).collect()).margins(TableCellMargins::new().margin(pad, pad, pad, pad))));
    }
    num.adv(12.0 + 12.0 * hist.len() as f64);
    // 2. Table des matières (page 3) : cartes statiques, numéros de page en champs PAGEREF
    let toc_head = num.heading(1, &k.text("sommaire"), &k, true);
    let toc_h: f64 = 10.0 + num.log.iter().chain(pre.log.iter()).map(|e| if e.level == 1 { 15.0 } else { 6.5 }).sum::<f64>() + 16.0;
    num.adv(toc_h);
    let offset = num.page; // le contenu commence sur la page qui suit le sommaire
    let mut entries = num.log.clone();
    entries.extend(pre.log.iter().map(|e| TocEntry { page: e.page + offset, ..e.clone() }));
    let pages = pre.page + offset;
    doc = doc.add_paragraph(toc_head);
    doc = toc_cards(doc, &entries, pages, &k);
    // Contenu
    doc = content_docx(c, doc, page, space, &mut num, &k)?;
    let mut buf = std::io::Cursor::new(Vec::new());
    doc.build().pack(&mut buf).map_err(|e| AppError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    // docx-rs échappe deux fois le texte du sommaire pré-calculé (« d&amp;apos;acceptation »)
    let data = buf.into_inner();
    // Word recalcule les numéros de page du sommaire (champs PAGEREF/NUMPAGES) à l'ouverture
    Ok(crate::fichiers::rewrite_docx(&data, |name, xml| match name {
        "word/document.xml" if xml.contains("&amp;apos;") || xml.contains("&amp;quot;") => Some(xml.replace("&amp;apos;", "&apos;").replace("&amp;quot;", "&quot;")),
        "word/settings.xml" if !xml.contains("w:updateFields") => Some(xml.replacen("<w:compat>", "<w:updateFields w:val=\"true\" /><w:compat>", 1)),
        _ => None,
    }).unwrap_or(data))
}

/// Contenu numéroté d'une page, d'un dossier (et sa descendance) ou d'un espace.
fn content_docx(c: &Connection, mut doc: Docx, page: Option<i64>, space: Option<i64>, num: &mut Num, k: &Kit) -> R<Docx> {
    let mut first_break = true;
    match page {
        Some(pid) => {
            let p = page_row(c, pid)?.ok_or_else(not_found)?;
            if p["kind"] == "dossier" {
                let mut list = vec![];
                walk_tree(c, p["space_id"].as_i64().unwrap_or(0), Some(pid), 1, &mut list)?;
                for (depth, x) in &list { doc = docx_page(c, doc, x, *depth, num, k, &mut first_break); }
            } else {
                doc = docx_page(c, doc, &p, 0, num, k, &mut first_break);
            }
        }
        None => {
            let mut list = vec![];
            walk_tree(c, space.unwrap_or(0), None, 1, &mut list)?;
            for (depth, x) in &list { doc = docx_page(c, doc, x, *depth, num, k, &mut first_break); }
        }
    }
    Ok(doc)
}

/// Document Word à la charte d'une page (création d'un document de projet).
pub fn build_docx_page(c: &Connection, id: i64) -> R<Vec<u8>> { build_docx(c, Some(id), None) }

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
            "docx" => (title.clone(), Some(build_docx(&c, Some(id), None)?)),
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
            "docx" => (name.clone(), Some(build_docx(&c, None, Some(id))?)),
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

/// Fichier exporté : nom (sans extension) et contenu.
async fn export_bytes(s: &AppState, scope: &str, id: i64, fmt: &str) -> R<(String, Vec<u8>)> {
    let (name, data) = {
        let c = s.db.lock().unwrap();
        let (name, page, space) = match scope {
            "page" => (page_row(&c, id)?.ok_or_else(not_found)?["title"].as_str().unwrap_or("page").to_string(), Some(id), None),
            "space" => (c.query_row("SELECT name FROM spaces WHERE id=?1", [id], |r| r.get::<_, String>(0)).map_err(|_| not_found())?, None, Some(id)),
            _ => return Err(bad("Portée inconnue")),
        };
        let data = match fmt {
            "docx" => Some(build_docx(&c, page, space)?),
            "xlsx" => {
                let pages = match page {
                    Some(pid) => { let p = page_row(&c, pid)?.ok_or_else(not_found)?; if p["kind"] == "dossier" { folder_pages(&c, p)? } else { vec![ExportPage { page: p, depth: 0 }] } }
                    None => space_pages(&c, id)?,
                };
                Some(build_xlsx(&c, &pages)?)
            }
            "pdf" => None,
            _ => return Err(bad("Format inconnu")),
        };
        (name, data)
    };
    let data = match data { Some(d) => d, None => render_pdf(s.port, &format!("/{scope}/{id}")).await? };
    Ok((name, data))
}

/// Dossier OneDrive proposé pour l'export (celui du dossier de la page, ou la racine du projet).
async fn export_target(State(s): State<AppState>, Path((scope, id)): Path<(String, i64)>) -> R<Json<serde_json::Value>> {
    let c = s.db.lock().unwrap();
    let dir = if scope == "page" { crate::fichiers::export_dir(&c, Some(id), None) } else { crate::fichiers::export_dir(&c, None, Some(id)) };
    let space = if scope == "page" { c.query_row("SELECT COALESCE(space_id,0) FROM pages WHERE id=?1", [id], |r| r.get::<_, i64>(0)).unwrap_or(0) } else { id };
    let root = crate::fichiers::space_root(&c, space);
    Ok(Json(serde_json::json!({
        "dir": dir.as_ref().map(|d| d.to_string_lossy()),
        "rel": match (&root, &dir) { (Some(r), Some(d)) => d.strip_prefix(r).ok().map(|x| x.to_string_lossy().replace('\\', "/")), _ => None },
        "root_ok": root.as_ref().is_some_and(|r| r.is_dir()),
    })))
}

#[derive(serde::Deserialize)]
struct SaveIn {
    /// Dossier choisi ; vide = dossier OneDrive de la page / du projet
    #[serde(default)]
    dir: String,
}

/// Enregistre l'export directement dans un dossier (OneDrive du projet ou dossier local).
async fn export_save(State(s): State<AppState>, Path((scope, id, fmt)): Path<(String, i64, String)>, Json(b): Json<SaveIn>) -> R<Json<serde_json::Value>> {
    let dir = if b.dir.trim().is_empty() {
        let c = s.db.lock().unwrap();
        if scope == "page" { crate::fichiers::export_dir(&c, Some(id), None) } else { crate::fichiers::export_dir(&c, None, Some(id)) }
            .ok_or_else(|| bad("Pas de dossier OneDrive défini pour cet élément"))?
    } else { std::path::PathBuf::from(b.dir.trim()) };
    std::fs::create_dir_all(&dir).map_err(|e| bad(format!("Dossier {} inaccessible : {e}", dir.display())))?;
    let (name, data) = export_bytes(&s, &scope, id, &fmt).await?;
    let base = crate::fichiers::safe_name(&name);
    // Un document de projet suivi par SilverDoc n'est jamais écrasé par un export
    let tracked = |p: &std::path::Path| -> bool {
        let c = s.db.lock().unwrap();
        let ids: Vec<i64> = c.prepare("SELECT id FROM pages WHERE kind='fichier'").and_then(|mut st| st.query_map([], |r| r.get(0))?.collect()).unwrap_or_default();
        ids.into_iter().any(|i| crate::fichiers::file_path(&c, i).as_deref() == Some(p))
    };
    let mut path = dir.join(format!("{base}.{fmt}"));
    let mut n = 2;
    while path.exists() && (tracked(&path) || crate::fichiers::locked_by(&path).is_some()) {
        path = dir.join(format!("{base} - export {n}.{fmt}"));
        n += 1;
    }
    std::fs::write(&path, data).map_err(|e| bad(format!("Écriture de {} impossible : {e}", path.display())))?;
    crate::fichiers::ignore_written(&s.db.lock().unwrap(), &path);
    Ok(Json(serde_json::json!({"path": path.to_string_lossy()})))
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
        let d = build_docx(&c, Some(id), None).unwrap();
        assert!(d.starts_with(b"PK"));
        let x = build_xlsx(&c, &pages).unwrap();
        assert!(x.starts_with(b"PK"));
        let space: i64 = c.query_row("SELECT id FROM spaces WHERE name='SilverCS'", [], |r| r.get(0)).unwrap();
        let all = space_pages(&c, space).unwrap();
        assert!(all.len() >= 3);
        assert!(build_docx(&c, None, Some(space)).unwrap().starts_with(b"PK"));
        let dbid: i64 = c.query_row("SELECT id FROM dbs", [], |r| r.get(0)).unwrap();
        assert!(build_db_xlsx(&c, dbid).unwrap().starts_with(b"PK"));
        std::fs::write(std::env::temp_dir().join("silverdoc-test.docx"), d).unwrap();
        std::fs::write(std::env::temp_dir().join("silverdoc-test.xlsx"), x).unwrap();
    }
}
