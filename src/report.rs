use serde::Serialize;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Table {
    pub title: String,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub notes: Vec<String>,
}

impl Table {
    pub fn new(title: impl Into<String>, headers: &[&str]) -> Table {
        Table {
            title: title.into(),
            headers: headers.iter().map(|h| h.to_string()).collect(),
            ..Table::default()
        }
    }

    pub fn row(&mut self, cells: Vec<String>) {
        self.rows.push(cells);
    }

    pub fn note(&mut self, s: impl Into<String>) {
        self.notes.push(s.into());
    }

    pub fn markdown(&self) -> String {
        let line = |cells: &[String]| format!("| {} |\n", cells.join(" | "));
        let rule: Vec<String> = self.headers.iter().map(|_| "---".to_string()).collect();
        let mut out = format!(
            "### {}\n\n{}{}",
            self.title,
            line(&self.headers),
            line(&rule)
        );
        self.rows.iter().for_each(|r| out += &line(r));
        self.notes.iter().for_each(|n| out += &format!("\n{n}\n"));
        out
    }
}

/// A number to `digits` decimals, or "–" when there is no value.
pub fn f(x: impl Into<Option<f64>>, digits: usize) -> String {
    match x.into() {
        Some(x) if x.is_finite() => format!("{x:.digits$}"),
        _ => "–".into(),
    }
}

pub fn pct(x: impl Into<Option<f64>>) -> String {
    match x.into() {
        Some(x) if x.is_finite() => format!("{}%", f(100.0 * x, 1)),
        _ => "–".into(),
    }
}

pub fn mean(xs: &[f64]) -> Option<f64> {
    (!xs.is_empty()).then(|| xs.iter().sum::<f64>() / xs.len() as f64)
}

/// Linear-interpolated quantile, so the median of an even count averages the middle two.
pub fn quantile(xs: &[f64], q: f64) -> Option<f64> {
    let mut v = xs.to_vec();
    v.sort_by(f64::total_cmp);
    let pos = (v.len().checked_sub(1)? as f64) * q;
    let (lo, hi) = (v[pos.floor() as usize], v[pos.ceil() as usize]);
    Some(lo + (hi - lo) * pos.fract())
}

fn ranks(xs: &[f64]) -> Vec<f64> {
    let mut idx: Vec<usize> = (0..xs.len()).collect();
    idx.sort_by(|&a, &b| xs[a].total_cmp(&xs[b]));
    let mut r = vec![0.0; xs.len()];
    let mut i = 0;
    while i < idx.len() {
        let j = (i..idx.len())
            .take_while(|&j| xs[idx[j]] == xs[idx[i]])
            .last()
            .unwrap_or(i);
        let avg = (i + j) as f64 / 2.0;
        idx[i..=j].iter().for_each(|&k| r[k] = avg);
        i = j + 1;
    }
    r
}

/// `None` when either side has no variance.
pub fn pearson(x: &[f64], y: &[f64]) -> Option<f64> {
    let (mx, my) = (mean(x)?, mean(y)?);
    let (sxy, sxx, syy) = x
        .iter()
        .zip(y)
        .fold((0.0, 0.0, 0.0), |(sxy, sxx, syy), (a, b)| {
            (
                sxy + (a - mx) * (b - my),
                sxx + (a - mx).powi(2),
                syy + (b - my).powi(2),
            )
        });
    (sxx > 0.0 && syy > 0.0).then(|| sxy / (sxx * syy).sqrt())
}

pub fn spearman(x: &[f64], y: &[f64]) -> Option<f64> {
    pearson(&ranks(x), &ranks(y))
}

/// Coefficients of a linear model; `beta[0]` is the intercept.
#[derive(Clone, Debug)]
pub struct Linear {
    beta: Vec<f64>,
}

impl Linear {
    /// Ordinary least squares with an intercept via the normal equations (Gauss–Jordan, partial pivoting).
    /// `None` when there are no rows or the design is singular (collinear or constant features).
    pub fn fit(rows: &[Vec<f64>], y: &[f64]) -> Option<Linear> {
        let k = rows.first()?.len() + 1;
        let mut a = vec![vec![0.0; k + 1]; k];
        for (r, &t) in rows.iter().zip(y) {
            let x: Vec<f64> = std::iter::once(1.0).chain(r.iter().copied()).collect();
            for i in 0..k {
                for j in 0..k {
                    a[i][j] += x[i] * x[j];
                }
                a[i][k] += x[i] * t;
            }
        }
        let scale = (0..k).map(|i| a[i][i]).fold(0.0, f64::max);
        for c in 0..k {
            let p = (c..k).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
            a.swap(c, p);
            if a[c][c].abs() <= 1e-12 * scale {
                return None;
            }
            for r in (0..k).filter(|&r| r != c) {
                let m = a[r][c] / a[c][c];
                (c..=k).for_each(|j| a[r][j] -= m * a[c][j]);
            }
        }
        Some(Linear {
            beta: (0..k).map(|i| a[i][k] / a[i][i]).collect(),
        })
    }

    pub fn predict(&self, row: &[f64]) -> f64 {
        self.beta[0]
            + row
                .iter()
                .zip(&self.beta[1..])
                .map(|(x, b)| x * b)
                .sum::<f64>()
    }
}

pub fn r2(pred: &[f64], y: &[f64]) -> Option<f64> {
    let my = mean(y)?;
    let ss_res: f64 = pred.iter().zip(y).map(|(p, t)| (t - p).powi(2)).sum();
    let ss_tot: f64 = y.iter().map(|t| (t - my).powi(2)).sum();
    (ss_tot > 0.0).then(|| 1.0 - ss_res / ss_tot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_helpers() {
        assert_eq!(ranks(&[3.0, 1.0, 3.0, 2.0]), vec![2.5, 0.0, 2.5, 1.0]);
        assert!((spearman(&[1.0, 2.0, 3.0], &[10.0, 20.0, 15.0]).unwrap() - 0.5).abs() < 1e-9);
        assert_eq!(spearman(&[1.0, 1.0], &[1.0, 2.0]), None);
        assert_eq!(quantile(&[1.0, 4.0, 2.0, 3.0], 0.5), Some(2.5));
        assert_eq!(quantile(&[], 0.5), None);
        assert_eq!(mean(&[]), None);
        let rows: Vec<Vec<f64>> = (0..20)
            .map(|i| vec![i as f64, (i * i % 7) as f64])
            .collect();
        let y: Vec<f64> = rows.iter().map(|r| 1.5 + 2.0 * r[0] - 0.5 * r[1]).collect();
        let model = Linear::fit(&rows, &y).unwrap();
        assert!(model
            .beta
            .iter()
            .zip([1.5, 2.0, -0.5])
            .all(|(b, t)| (b - t).abs() < 1e-6));
        let collinear: Vec<Vec<f64>> = (0..20).map(|i| vec![i as f64, 2.0 * i as f64]).collect();
        assert!(Linear::fit(&collinear, &y).is_none());
        assert!(Linear::fit(&[], &[]).is_none());
    }
}
