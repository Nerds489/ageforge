//! Small neural networks for the world's minds: the heroes' guilds, the great houses and the peoples.
//!
//! The world is a replay of its record, so a mind must think exactly the same way every time it is replayed:
//! plain `f64` sums in a fixed order, ReLU between layers and nothing from the platform's maths library (no `exp`,
//! `tanh` or `ln`), so one record grows one world on every machine that grew it before. Weights are never saved;
//! they are regrown by the replay, from the minds' own generator (`State::mind_rng`), which is kept apart from the
//! world's so the size of a network never reshuffles the rest of a world's history.
//!
//! **Where to look.** This file is only the network (`Mlp`): how it is grown, how it answers, how it learns and how
//! a copy is changed. What the networks are used for is in `minds` (the houses and the peoples) and `heroes` (the
//! guilds). What a mind leans towards and why, in words, is in `explain`: ask there, not here.
//!
//! **How a network is laid out.** `sizes` is the number of units in each layer, the input first. `w` holds every
//! layer in turn; a layer holds one row for each of its output units; a row is that unit's weight for each input and
//! then its bias. `weight_at` and `bias_at` find a place in `w` by name, so no caller counts offsets by hand.

use crate::rng::Pcg64;

/// A fresh weight is drawn uniformly on plus or minus the square root of this over the layer's inputs (the He bound
/// for ReLU): a layer then passes on a signal about as large as the one it was given.
const HE_UNIFORM_BOUND: f64 = 6.0;

/// The half-width of a uniform draw whose standard deviation is `sigma` (a uniform draw on [-a, a] has a standard
/// deviation of a over the square root of three). Every change to a mind is drawn this way.
pub fn uniform_half_width(sigma: f64) -> f64 { sigma * 3f64.sqrt() }

/// A multilayer perceptron: the small network every mind in the world is built from. ReLU between layers, a linear
/// output, so an answer can be any size and either sign until its owner reads it (`squash`, `argmax`).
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
        let n = sizes.windows(2).map(|p| Self::row_len(p[0]) * p[1]).sum();
        Mlp { sizes: sizes.to_vec(), w: vec![0.0; n] }
    }

    /// A fresh network: hidden layers drawn uniformly at the He scale for ReLU, biases zero. With `quiet_output` the
    /// last layer starts at zero, so every output is exactly zero until the network learns or mutates: a new mind
    /// starts out changing nothing.
    pub fn new(sizes: &[usize], rng: &mut Pcg64, quiet_output: bool) -> Mlp {
        let mut m = Mlp::zeros(sizes);
        let layers = sizes.len() - 1;
        let mut row = 0;
        for l in 0..layers {
            let (n_in, n_out) = (sizes[l], sizes[l + 1]);
            let bound = (HE_UNIFORM_BOUND / n_in as f64).sqrt();
            for _ in 0..n_out {
                for i in 0..n_in {
                    if !(quiet_output && l == layers - 1) { m.w[row + i] = rng.uniform(-bound, bound); }
                }
                row += Self::row_len(n_in);
            }
        }
        m
    }

    /// How many numbers one output unit holds: a weight for each of its inputs, then its bias.
    fn row_len(n_in: usize) -> usize { n_in + 1 }

    /// How many layers of weights the network has (one fewer than `sizes`).
    pub fn layers(&self) -> usize { self.sizes.len() - 1 }

    /// Where a layer's rows begin in `w`. Layer 0 reads the input.
    pub fn layer_start(&self, layer: usize) -> usize {
        (0..layer).map(|l| self.sizes[l + 1] * Self::row_len(self.sizes[l])).sum()
    }

    /// The place in `w` of the weight that carries `input` to output unit `unit` of `layer`.
    pub fn weight_at(&self, layer: usize, unit: usize, input: usize) -> usize {
        self.layer_start(layer) + unit * Self::row_len(self.sizes[layer]) + input
    }

    /// The place in `w` of the bias of output unit `unit` of `layer`: what the unit says when every input is zero.
    pub fn bias_at(&self, layer: usize, unit: usize) -> usize { self.weight_at(layer, unit, self.sizes[layer]) }

    /// How many numbers the network is shown.
    pub fn inputs(&self) -> usize { self.sizes[0] }
    /// How many numbers it answers with.
    pub fn outputs(&self) -> usize { *self.sizes.last().unwrap_or(&0) }
    /// How many weights and biases it holds in all.
    pub fn params(&self) -> usize { self.w.len() }

    /// Every layer's activations, the input first and the output last.
    pub fn forward_all(&self, x: &[f64]) -> Vec<Vec<f64>> {
        assert_eq!(x.len(), self.sizes[0], "a network was given the wrong number of inputs");
        let layers = self.layers();
        let mut acts = Vec::with_capacity(layers + 1);
        acts.push(x.to_vec());
        let mut start = 0;
        for l in 0..layers {
            let (n_in, n_out) = (self.sizes[l], self.sizes[l + 1]);
            let prev = &acts[l];
            let mut next = vec![0.0; n_out];
            for (j, v) in next.iter_mut().enumerate() {
                let row = &self.w[start + j * Self::row_len(n_in)..start + (j + 1) * Self::row_len(n_in)];
                // the bias first, then each input in turn: the order is part of the world's record
                let mut s = row[n_in];
                for i in 0..n_in { s += row[i] * prev[i]; }
                // ReLU on every layer but the last, whose answer is left as it is
                *v = if l + 1 < layers { s.max(0.0) } else { s };
            }
            start += n_out * Self::row_len(n_in);
            acts.push(next);
        }
        acts
    }

    /// The network's answer to `x`: one number for each output.
    pub fn predict(&self, x: &[f64]) -> Vec<f64> { self.forward_all(x).pop().unwrap_or_default() }

    /// One step of gradient descent on the situation `x`. `output_gradient` is how much the loss rises as each
    /// output rises; every weight moves against its share of that, by `learning_rate`.
    pub fn backprop(&mut self, x: &[f64], output_gradient: &[f64], learning_rate: f64) {
        assert_eq!(output_gradient.len(), self.outputs());
        let acts = self.forward_all(x);
        let layers = self.layers();
        let mut starts = vec![0; layers];
        for l in 1..layers { starts[l] = starts[l - 1] + self.sizes[l] * Self::row_len(self.sizes[l - 1]); }
        // the gradient at the outputs of the layer in hand, carried back one layer at a time
        let mut delta = output_gradient.to_vec();
        for l in (0..layers).rev() {
            let (n_in, n_out) = (self.sizes[l], self.sizes[l + 1]);
            let start = starts[l];
            let mut back = vec![0.0; n_in];
            for (j, &d) in delta.iter().enumerate().take(n_out) {
                if d == 0.0 { continue; }
                let base = start + j * Self::row_len(n_in);
                for i in 0..n_in {
                    back[i] += self.w[base + i] * d;
                    self.w[base + i] -= learning_rate * d * acts[l][i];
                }
                self.w[base + n_in] -= learning_rate * d;
            }
            // a unit that ReLU held at zero passed nothing forward, so nothing is passed back through it
            if l > 0 { for (i, b) in back.iter_mut().enumerate() { if acts[l][i] <= 0.0 { *b = 0.0; } } }
            delta = back;
        }
    }

    /// Move one output towards a target (squared error), with the error clipped so one surprising year cannot
    /// undo a century of learning. Returns the error before the step.
    pub fn fit_one(&mut self, x: &[f64], out: usize, target: f64, learning_rate: f64, clip: f64) -> f64 {
        let err = self.predict(x)[out] - target;
        let mut gradient = vec![0.0; self.outputs()];
        gradient[out] = err.clamp(-clip, clip);
        self.backprop(x, &gradient, learning_rate);
        err
    }

    /// Change the network a little, in place: each weight, with chance `rate`, moves by a uniform draw of standard
    /// deviation `sigma`. Returns how many weights moved. One draw is taken for every weight whether it moves or
    /// not, and a second for each that does.
    pub fn mutate(&mut self, rng: &mut Pcg64, sigma: f64, rate: f64) -> usize {
        let a = uniform_half_width(sigma);
        let mut n = 0;
        for w in self.w.iter_mut() {
            if rng.random() < rate { *w += rng.uniform(-a, a); n += 1; }
        }
        n
    }

    /// Root mean square difference between two networks of one shape: how far apart two minds are. Not a number
    /// (`NAN`) for networks of different shapes.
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

/// A value squeezed into [-1, 1] without any curve from the maths library. A value that is not a number reads as
/// zero, so a mind that has gone wrong changes nothing rather than everything.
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

    #[test]
    fn named_places_are_the_rows_the_network_reads() {
        let mut m = Mlp::zeros(&[3, 4, 2]);
        assert_eq!((m.layers(), m.layer_start(0), m.layer_start(1), m.params()), (2, 0, 16, 16 + 10));
        // a weight from input 2 to hidden unit 1, that unit's bias, and the output's weight for it
        let (a, b, c) = (m.weight_at(0, 1, 2), m.bias_at(0, 1), m.weight_at(1, 0, 1));
        assert_eq!((a, b, c, m.bias_at(1, 1)), (6, 7, 17, 25));
        m.w[a] = 2.0; m.w[b] = 0.5; m.w[c] = 3.0;
        assert_eq!(m.predict(&[0.0, 0.0, 1.0]), vec![7.5, 0.0]);
        assert_eq!(uniform_half_width(1.0), 3f64.sqrt());
    }
}
