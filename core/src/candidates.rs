//! 会話とプロジェクトの一覧の候補。画面は並べ方（新しい順、金額順、トークン順）と件数（最大20件）を選べるので、
//! どの並べ方でも正しい上位を出せるよう、並べ方ごとの上位をまとめて送る

use std::cmp::Ordering;

/// 並べ方ごとに送る件数。画面で選べる件数の上限と同じ
pub const CANDIDATES_PER_KEY: usize = 20;

/// 並べ方ごとの上位 per_key 件の和集合。同じ行は1度だけ入り、返す順は rows のまま
pub fn top_union<T>(rows: Vec<T>, per_key: usize, orders: &[&dyn Fn(&T, &T) -> Ordering]) -> Vec<T> {
    let mut keep = vec![false; rows.len()];
    for order in orders {
        let mut idx: Vec<usize> = (0..rows.len()).collect();
        idx.sort_by(|&a, &b| order(&rows[a], &rows[b]));
        for i in idx.into_iter().take(per_key) {
            keep[i] = true;
        }
    }
    rows.into_iter().zip(keep).filter_map(|(r, k)| k.then_some(r)).collect()
}

/// 金額の多い順の比較（数でない値は同じとみなす）
pub fn desc_f64(a: f64, b: f64) -> Ordering {
    b.partial_cmp(&a).unwrap_or(Ordering::Equal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn union_keeps_each_top_once_in_original_order() {
        // (値1, 値2)。値1の上位2件は 0 と 1、値2の上位2件は 1 と 3
        let rows = vec![(9, 0), (8, 9), (1, 1), (2, 8), (0, 0)];
        let by_a = |x: &(i32, i32), y: &(i32, i32)| y.0.cmp(&x.0);
        let by_b = |x: &(i32, i32), y: &(i32, i32)| y.1.cmp(&x.1);
        let got = top_union(rows, 2, &[&by_a, &by_b]);
        assert_eq!(got, [(9, 0), (8, 9), (2, 8)]);
    }

    #[test]
    fn fewer_rows_than_per_key_keeps_all() {
        let by = |x: &i32, y: &i32| x.cmp(y);
        assert_eq!(top_union(vec![3, 1, 2], 20, &[&by]), [3, 1, 2]);
        assert!(top_union(Vec::<i32>::new(), 20, &[&by]).is_empty());
    }
}
