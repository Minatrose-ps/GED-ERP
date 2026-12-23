//! Dessine les zones numérotées sur une capture d'écran (pour les exports Word / PDF / Excel).
use image::{Rgba, RgbaImage};
use serde_json::Value;

const ACCENT: Rgba<u8> = Rgba([225, 29, 72, 255]);
const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);

// Police bitmap 3x5 pour les chiffres
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b010, 0b010, 0b010],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

fn put(img: &mut RgbaImage, x: i64, y: i64, c: Rgba<u8>) {
    if x >= 0 && y >= 0 && (x as u32) < img.width() && (y as u32) < img.height() {
        img.put_pixel(x as u32, y as u32, c);
    }
}

fn rect(img: &mut RgbaImage, x0: i64, y0: i64, x1: i64, y1: i64, t: i64) {
    for k in 0..t {
        for x in x0..=x1 {
            put(img, x, y0 + k, ACCENT);
            put(img, x, y1 - k, ACCENT);
        }
        for y in y0..=y1 {
            put(img, x0 + k, y, ACCENT);
            put(img, x1 - k, y, ACCENT);
        }
    }
}

fn badge(img: &mut RgbaImage, cx: i64, cy: i64, r: i64, n: u32) {
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r * r {
                put(img, cx + dx, cy + dy, ACCENT);
            }
        }
    }
    let digits: Vec<usize> = n.to_string().chars().map(|c| c.to_digit(10).unwrap_or(0) as usize).collect();
    let scale = (r / 4).max(1);
    let w = digits.len() as i64 * 4 * scale - scale;
    let (mut x, y) = (cx - w / 2, cy - 5 * scale / 2);
    for d in digits {
        for (row, bits) in DIGITS[d].iter().enumerate() {
            for col in 0..3 {
                if bits & (0b100 >> col) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            put(img, x + col * scale + sx, y + row as i64 * scale + sy, WHITE);
                        }
                    }
                }
            }
        }
        x += 4 * scale;
    }
}

/// Renvoie un PNG avec les zones dessinées, et ses dimensions. `zones` : [{n, x, y, w, h}] en coordonnées relatives (0..1).
pub fn annotate(data: &[u8], zones: &Value) -> anyhow::Result<(Vec<u8>, u32, u32)> {
    let mut img = image::load_from_memory(data)?.to_rgba8();
    let (w, h) = (img.width() as f64, img.height() as f64);
    let t = ((w.max(h) / 500.0).round() as i64).clamp(2, 6);
    let r = ((w.max(h) / 90.0).round() as i64).clamp(9, 22);
    for (i, z) in zones.as_array().into_iter().flatten().enumerate() {
        let g = |k: &str| z.get(k).and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, 1.0);
        let (x0, y0) = ((g("x") * w) as i64, (g("y") * h) as i64);
        let (x1, y1) = (((g("x") + g("w")).min(1.0) * w) as i64, ((g("y") + g("h")).min(1.0) * h) as i64);
        rect(&mut img, x0, y0, x1, y1, t);
        let n = z.get("n").and_then(Value::as_u64).unwrap_or(i as u64 + 1) as u32;
        badge(&mut img, (x0 - r / 2).max(r), (y0 - r / 2).max(r), r, n);
    }
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)?;
    Ok((out.into_inner(), img.width(), img.height()))
}
