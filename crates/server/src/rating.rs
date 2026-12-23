//! Ratings: the Bradley-Terry model on the Elo scale, fitted to all results at once, so the order of
//! play does not matter.

/// Where an unknown warrior stands.
pub const START: f64 = 1500.0;
/// Rating points for each unit of the model's own (natural logarithm) scale.
const SCALE: f64 = 400.0 / std::f64::consts::LN_10;

/// What two warriors scored against each other, a tie being half a point each.
pub struct Score {
    pub a: usize,
    pub b: usize,
    pub for_a: f64,
    pub for_b: f64,
}

/// The most likely ratings, given `scores` and two ties of every warrior against one rated 1500.
/// Those ties keep the rating of a warrior that always wins finite.
pub fn fit(count: usize, scores: &[Score]) -> Vec<f64> {
    let mut strength = vec![0.0; count];
    // Newton's method. It takes about ten rounds; the limit only guards against rounding.
    for _ in 0..200 {
        let (slope, weights, diagonal) = slope(&strength, scores);
        if slope.iter().all(|value| value.abs() < 1e-9) {
            break;
        }
        let step = solve(scores, &weights, &diagonal, &slope);
        // Far from the answer a whole step can overshoot.
        let longest = step
            .iter()
            .fold(1.0_f64, |most, value| most.max(value.abs()));
        for (value, step) in strength.iter_mut().zip(&step) {
            *value += step / longest;
        }
    }
    // Rounding keeps equal results equal.
    strength
        .iter()
        .map(|value| ((START + value * SCALE) * 1000.0).round() / 1000.0)
        .collect()
}

/// The slope of the log-likelihood, and its curvature: a weight for each score and the diagonal.
fn slope(strength: &[f64], scores: &[Score]) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let mut slope = Vec::with_capacity(strength.len());
    let mut diagonal = Vec::with_capacity(strength.len());
    for &value in strength {
        let p = chance(value);
        slope.push(1.0 - 2.0 * p);
        diagonal.push(2.0 * p * (1.0 - p));
    }
    let mut weights = Vec::with_capacity(scores.len());
    for score in scores {
        let played = score.for_a + score.for_b;
        let p = chance(strength[score.a] - strength[score.b]);
        let surplus = score.for_a - played * p;
        slope[score.a] += surplus;
        slope[score.b] -= surplus;
        let weight = played * p * (1.0 - p);
        diagonal[score.a] += weight;
        diagonal[score.b] += weight;
        weights.push(weight);
    }
    (slope, weights, diagonal)
}

/// The chance of beating somebody `lead` weaker.
fn chance(lead: f64) -> f64 {
    1.0 / (1.0 + (-lead).exp())
}

/// Solves `curvature * x = target` by conjugate gradients, which needs no matrix.
fn solve(scores: &[Score], weights: &[f64], diagonal: &[f64], target: &[f64]) -> Vec<f64> {
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let scaled = |rest: &[f64]| -> Vec<f64> {
        rest.iter()
            .zip(diagonal)
            .map(|(value, weight)| value / weight)
            .collect()
    };
    let mut x = vec![0.0; target.len()];
    let mut rest = target.to_vec();
    let mut z = scaled(&rest);
    let mut direction = z.clone();
    let mut size = dot(&rest, &z);
    let enough = size * 1e-8;
    for _ in 0..2 * target.len() + 10 {
        if size <= enough {
            break;
        }
        let mut image: Vec<f64> = direction.iter().zip(diagonal).map(|(d, w)| d * w).collect();
        for (score, weight) in scores.iter().zip(weights) {
            image[score.a] -= weight * direction[score.b];
            image[score.b] -= weight * direction[score.a];
        }
        let length = size / dot(&direction, &image);
        for i in 0..x.len() {
            x[i] += length * direction[i];
            rest[i] -= length * image[i];
        }
        z = scaled(&rest);
        let before = std::mem::replace(&mut size, dot(&rest, &z));
        for (d, z) in direction.iter_mut().zip(&z) {
            *d = z + *d * size / before;
        }
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(a: usize, b: usize, for_a: f64, for_b: f64) -> Score {
        Score { a, b, for_a, for_b }
    }

    #[test]
    fn known_answers() {
        assert_eq!(fit(1, &[]), [1500.0]);
        assert_eq!(fit(2, &[score(0, 1, 5.0, 5.0)]), [1500.0, 1500.0]);
        // Ten wins to nothing. By symmetry the two are x above and below 1500, where x solves
        // 10 (1 - p(2x)) = 2 p(x) - 1.
        let both = fit(2, &[score(0, 1, 10.0, 0.0)]);
        assert_eq!(both[0] - 1500.0, 1500.0 - both[1]);
        let x = (both[0] - 1500.0) / SCALE;
        assert!((10.0 * (1.0 - chance(2.0 * x)) - (2.0 * chance(x) - 1.0)).abs() < 1e-5);
        assert!(x > 0.0);
    }

    #[test]
    fn many_warriors_and_lopsided_results_still_settle() {
        for (count, lopsided) in [(3, true), (40, false), (200, true), (200, false)] {
            let mut scores = Vec::new();
            for a in 0..count {
                for b in a + 1..count {
                    if (a * 7 + b * 13) % 3 > 0 {
                        let won = if lopsided { 10 } else { (a * 31 + b * 17) % 11 };
                        scores.push(score(a, b, won as f64, (10 - won) as f64));
                    }
                }
            }
            let ratings = fit(count, &scores);
            let strength: Vec<f64> = ratings
                .iter()
                .map(|rating| (rating - START) / SCALE)
                .collect();
            let (slope, ..) = slope(&strength, &scores);
            // The ratings are rounded to a thousandth, so the slope is not quite zero.
            let worst = slope
                .iter()
                .fold(0.0_f64, |most, value| most.max(value.abs()));
            assert!(worst < 0.02, "{count} {lopsided}: {worst}");
        }
    }
}
