pub const BADGE_SIZE: u32 = 32;

/// 3×5 のビットマップ数字。各行の下位3ビットを左から使う。
const GLYPHS: [(char, [u8; 5]); 11] = [
    ('0', [0b111, 0b101, 0b101, 0b101, 0b111]),
    ('1', [0b010, 0b110, 0b010, 0b010, 0b111]),
    ('2', [0b111, 0b001, 0b111, 0b100, 0b111]),
    ('3', [0b111, 0b001, 0b111, 0b001, 0b111]),
    ('4', [0b101, 0b101, 0b111, 0b001, 0b001]),
    ('5', [0b111, 0b100, 0b111, 0b001, 0b111]),
    ('6', [0b111, 0b100, 0b111, 0b101, 0b111]),
    ('7', [0b111, 0b001, 0b010, 0b010, 0b010]),
    ('8', [0b111, 0b101, 0b111, 0b101, 0b111]),
    ('9', [0b111, 0b101, 0b111, 0b001, 0b111]),
    ('-', [0b000, 0b000, 0b111, 0b000, 0b000]),
];

pub fn badge_text(percent: Option<f64>) -> String {
    match percent {
        None => "--".to_string(),
        Some(p) => format!("{}", p.clamp(0.0, 100.0).round() as u32),
    }
}

/// 数字を中央に描いた正方形の RGBA 画像。2桁は拡大率4、3桁は拡大率3で描く。
pub fn render_badge(text: &str, fg: [u8; 4], bg: [u8; 4]) -> Vec<u8> {
    let size = BADGE_SIZE as usize;
    let mut img: Vec<u8> = std::iter::repeat_n(bg, size * size).flatten().collect();
    let glyphs: Vec<[u8; 5]> = text
        .chars()
        .filter_map(|c| GLYPHS.iter().find(|(g, _)| *g == c).map(|(_, rows)| *rows))
        .collect();
    if glyphs.is_empty() {
        return img;
    }
    let scale = if glyphs.len() >= 3 { 3 } else { 4 };
    let gap = if glyphs.len() >= 3 { 1 } else { 2 };
    let glyph_w = 3 * scale;
    let total_w = glyphs.len() * glyph_w + (glyphs.len() - 1) * gap;
    let x0 = (size - total_w) / 2;
    let y0 = (size - 5 * scale) / 2;
    for (i, rows) in glyphs.iter().enumerate() {
        let gx = x0 + i * (glyph_w + gap);
        for (ry, bits) in rows.iter().enumerate() {
            for rx in 0..3 {
                if bits & (0b100 >> rx) == 0 {
                    continue;
                }
                for dy in 0..scale {
                    for dx in 0..scale {
                        let x = gx + rx * scale + dx;
                        let y = y0 + ry * scale + dy;
                        img[(y * size + x) * 4..][..4].copy_from_slice(&fg);
                    }
                }
            }
        }
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    const FG: [u8; 4] = [255, 255, 255, 255];
    const BG: [u8; 4] = [0, 0, 0, 255];

    fn fg_count(img: &[u8]) -> usize {
        img.as_chunks::<4>().0.iter().filter(|p| **p == FG).count()
    }

    #[test]
    fn badge_text_rounds_and_clamps() {
        assert_eq!(badge_text(None), "--");
        assert_eq!(badge_text(Some(61.6)), "62");
        assert_eq!(badge_text(Some(100.0)), "100");
        assert_eq!(badge_text(Some(-3.0)), "0");
    }

    #[test]
    fn renders_full_rgba_square() {
        assert_eq!(render_badge("62", FG, BG).len(), (BADGE_SIZE * BADGE_SIZE * 4) as usize);
    }

    #[test]
    fn different_digits_draw_different_images() {
        let a = render_badge("11", FG, BG);
        let b = render_badge("88", FG, BG);
        assert_ne!(a, b);
        assert!(fg_count(&b) > fg_count(&a));
    }

    #[test]
    fn three_digits_fit_inside_the_square() {
        let img = render_badge("100", FG, BG);
        assert!(fg_count(&img) > 0);
        // 左右の端の列は背景のまま（はみ出していない）
        for y in 0..BADGE_SIZE as usize {
            let left = &img[(y * BADGE_SIZE as usize) * 4..][..4];
            let right = &img[(y * BADGE_SIZE as usize + BADGE_SIZE as usize - 1) * 4..][..4];
            assert_eq!(left, BG);
            assert_eq!(right, BG);
        }
    }
}
