//! Small neural networks for the world's minds: the heroes' guilds, the great houses and the peoples.
//!
//! The world is a replay of its record, so a mind must think exactly the same way every time it is replayed:
//! plain `f64` sums in a fixed order, ReLU between layers and nothing from the platform's maths library (no `exp`,
//! `tanh` or `ln`), so one record grows one world on every machine that grew it before. Weights are never saved;
//! they are regrown by the replay, from the minds' own generator (`State::mind_rng`), which is kept apart from the
//! world's so the size of a network never reshuffles the rest of a world's history.

use crate::rng::Pcg64;

/// A multilayer perceptron: ReLU between layers, a linear output.
#[derive(Clone, Debug, PartialEq)]
pub struct Mlp {
    /// Units per layer, input first.
    pub sizes: Vec<usize>,
    /// Each layer's rows in turn: for every output unit, its input weights and then its bias.
    pub w: Vec<f64>,
}

impl Mlp {
    /// A network of the given shape with every weight zero.
    pub fn zeros(sizes: &[usize]) -> Mlp {
        assert!(sizes.len() >= 2 && sizes.iter().all(|&n| n > 0), "a network needs an input and an output layer");
        let n = sizes.windows(2).map(|p| (p[0] + 1) * p[1]).sum();
        Mlp { sizes: sizes.to_vec(), w: vec![0.0; n] }
    }

    /// A fresh network: hidden layers drawn uniformly at the He scale for ReLU, biases zero. With `quiet_output` the
    /// last layer starts at zero, so every output is exactly zero until the network learns or mutates: a new mind
    /// starts out changing nothing.
    pub fn new(sizes: &[usize], rng: &mut Pcg64, quiet_output: bool) -> Mlp {
        let mut m = Mlp::zeros(sizes);
        let layers = sizes.len() - 1;
        let mut o = 0;
        for l in 0..layers {
            let (n_in, n_out) = (sizes[l], sizes[l + 1]);
            let a = (6.0 / n_in as f64).sqrt();
            for _ in 0..n_out {
                for i in 0..n_in {
                    if !(quiet_output && l == layers - 1) { m.w[o + i] = rng.uniform(-a, a); }
                }
                o += n_in + 1;
            }
        }
        m
    }

    pub fn inputs(&self) -> usize { self.sizes[0] }
    pub fn outputs(&self) -> usize { *self.sizes.last().unwrap_or(&0) }
    pub fn params(&self) -> usize { self.w.len() }

    /// Every layer's activations, the input first and the output last.
    pub fn forward_all(&self, x: &[f64]) -> Vec<Vec<f64>> {
        assert_eq!(x.len(), self.sizes[0], "a network was given the wrong number of inputs");
        let layers = self.sizes.len() - 1;
        let mut acts = Vec::with_capacity(layers + 1);
        acts.push(x.to_vec());
        let mut o = 0;
        for l in 0..layers {
            let (n_in, n_out) = (self.sizes[l], self.sizes[l + 1]);
            let prev = &acts[l];
            let mut next = vec![0.0; n_out];
            for (j, v) in next.iter_mut().enumerate() {
                let row = &self.w[o + j * (n_in + 1)..o + (j + 1) * (n_in + 1)];
                let mut s = row[n_in];
                for i in 0..n_in { s += row[i] * prev[i]; }
                *v = if l + 1 < layers { s.max(0.0) } else { s };
            }
            o += n_out * (n_in + 1);
            acts.push(next);
        }
        acts
    }

    pub fn predict(&self, x: &[f64]) -> Vec<f64> { self.forward_all(x).pop().unwrap_or_default() }

    /// One step of gradient descent: `dout` is the gradient of the loss with respect to each output.
    pub fn backprop(&mut self, x: &[f64], dout: &[f64], lr: f64) {
        assert_eq!(dout.len(), self.outputs());
        let acts = self.forward_all(x);
        let layers = self.sizes.len() - 1;
        let mut offs = vec![0; layers];
        for l in 1..layers { offs[l] = offs[l - 1] + self.sizes[l] * (self.sizes[l - 1] + 1); }
        let mut delta = dout.to_vec();
        for l in (0..layers).rev() {
            let (n_in, n_out) = (self.sizes[l], self.sizes[l + 1]);
            let o = offs[l];
            let mut back = vec![0.0; n_in];
            for (j, &d) in delta.iter().enumerate().take(n_out) {
                if d == 0.0 { continue; }
                let base = o + j * (n_in + 1);
                for i in 0..n_in {
                    back[i] += self.w[base + i] * d;
                    self.w[base + i] -= lr * d * acts[l][i];
                }
                self.w[base + n_in] -= lr * d;
            }
            if l > 0 { for (i, b) in back.iter_mut().enumerate() { if acts[l][i] <= 0.0 { *b = 0.0; } } }
            delta = back;
        }
    }

    /// Move one output towards a target (squared error), with the error clipped so one surprising year cannot
    /// undo a century of learning. Returns the error before the step.
    pub fn fit_one(&mut self, x: &[f64], out: usize, target: f64, lr: f64, clip: f64) -> f64 {
        let err = self.predict(x)[out] - target;
        let mut d = vec![0.0; self.outputs()];
        d[out] = err.clamp(-clip, clip);
        self.backprop(x, &d, lr);
        err
    }

    /// A copy changed a little: each weight, with chance `rate`, moves by a uniform draw of standard deviation
    /// `sigma`. Returns how many weights moved.
    pub fn mutate(&mut self, rng: &mut Pcg64, sigma: f64, rate: f64) -> usize {
        let a = sigma * 3f64.sqrt();
        let mut n = 0;
        for w in self.w.iter_mut() {
            if rng.random() < rate { *w += rng.uniform(-a, a); n += 1; }
        }
        n
    }

    /// Root mean square difference between two networks of one shape.
    pub fn distance(&self, other: &Mlp) -> f64 {
        if self.sizes != other.sizes || self.w.is_empty() { return f64::NAN; }
        (self.w.iter().zip(&other.w).map(|(a, b)| (a - b) * (a - b)).sum::<f64>() / self.w.len() as f64).sqrt()
    }
}

/// The index of the largest value, the first on a tie; `None` for an empty slice.
pub fn argmax(v: &[f64]) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (i, x) in v.iter().enumerate() {
        if best.is_none_or(|b| x.total_cmp(&v[b]).is_gt()) { best = Some(i); }
    }
    best
}

/// A value squeezed into [-1, 1] without any curve from the maths library.
pub fn squash(x: f64) -> f64 { if x.is_nan() { 0.0 } else { x.clamp(-1.0, 1.0) } }

#[cfg(test)]
mod tests {
    use super::*;

    fn rng(seed: u128) -> Pcg64 { Pcg64::from_state(seed * 0x9E37_79B9_7F4A_7C15 + 1, 0xDA3E_39CB_94B9_5BDB) }

    #[test]
    fn a_seed_grows_the_same_network() {
        let (a, b) = (Mlp::new(&[5, 8, 3], &mut rng(7), false), Mlp::new(&[5, 8, 3], &mut rng(7), false));
        assert_eq!(a, b);
        assert_ne!(a, Mlp::new(&[5, 8, 3], &mut rng(8), false));
        assert_eq!(a.params(), 6 * 8 + 9 * 3);
    }

    #[test]
    fn a_quiet_network_says_nothing() {
        let m = Mlp::new(&[4, 6, 2], &mut rng(1), true);
        assert_eq!(m.predict(&[1.0, -2.0, 0.5, 3.0]), vec![0.0, 0.0]);
    }

    #[test]
    fn it_learns_a_simple_rule() {
        // the output should be 2a - b + 0.5 on inputs in [0, 1]
        let mut m = Mlp::new(&[2, 8, 1], &mut rng(3), false);
        let mut r = rng(4);
        let loss = |m: &Mlp| (0..50).map(|i| { let (a, b) = (i as f64 / 50.0, (i * 7 % 50) as f64 / 50.0); (m.predict(&[a, b])[0] - (2.0 * a - b + 0.5)).powi(2) }).sum::<f64>();
        let before = loss(&m);
        for _ in 0..4000 { let (a, b) = (r.random(), r.random()); m.fit_one(&[a, b], 0, 2.0 * a - b + 0.5, 0.05, 5.0); }
        assert!(loss(&m) < before * 0.05, "loss {} from {}", loss(&m), before);
    }

    #[test]
    fn backprop_matches_a_numerical_gradient() {
        let m = Mlp::new(&[3, 5, 2], &mut rng(9), false);
        let x = [0.3, -0.7, 1.1];
        // loss = out0 * 1.5 - out1 * 0.5, so dloss/dout = [1.5, -0.5]
        let loss = |m: &Mlp| { let p = m.predict(&x); 1.5 * p[0] - 0.5 * p[1] };
        let mut stepped = m.clone();
        stepped.backprop(&x, &[1.5, -0.5], 1.0);
        for k in [0, 4, 7, 19, 25, 31] {
            let g = m.w[k] - stepped.w[k];
            let (mut up, mut down) = (m.clone(), m.clone());
            up.w[k] += 1e-6;
            down.w[k] -= 1e-6;
            let num = (loss(&up) - loss(&down)) / 2e-6;
            assert!((g - num).abs() < 1e-5, "weight {k}: backprop {g}, numerical {num}");
        }
    }

    #[test]
    fn mutation_moves_some_weights_and_distance_sees_it() {
        let a = Mlp::new(&[4, 6, 3], &mut rng(2), false);
        let mut b = a.clone();
        let n = b.mutate(&mut rng(5), 0.1, 0.3);
        assert!(n > 0 && n < b.params());
        assert!(a.distance(&b) > 0.0);
        assert_eq!(a.distance(&a), 0.0);
    }

    #[test]
    fn argmax_takes_the_first_of_equals() {
        assert_eq!(argmax(&[1.0, 3.0, 3.0, 2.0]), Some(1));
        assert_eq!(argmax(&[]), None);
        assert_eq!(squash(4.0), 1.0);
        assert_eq!(squash(f64::NAN), 0.0);
    }
}
