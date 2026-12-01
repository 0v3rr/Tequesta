//! The DSP's convolution, computed on the CPU.
//!
//! The title hands over each impulse response already in the coprocessor's
//! layout. Read from the responses the retail title passes to `XDspActivate`
//! (every block below checked against its neighbours): blocks of 2048 floats, each
//! the unscaled 2048-point FFT of a 2048-sample window of the response that
//! starts one block (1024 samples) before that block's own 1024 samples
//! (window k covers samples (k-1)*1024 .. (k+1)*1024, zeros before 0). The
//! bins are interleaved re/im, 0 to 1023 in natural order; bin 0's imaginary
//! slot is 0 (the Nyquist bin is not kept). A last block that starts with
//! the word 0xFFFFACE1 holds the hardware's schedule and is not response data.
//!
//! With windows like that, an input block zero-padded to 2048 samples and
//! multiplied with window k gives, in the second half of the inverse FFT,
//! that block's part of the output k blocks later: each output block is the
//! second half of IFFT(sum over k of X[t-k] * H[k]) / 2048. How the hardware
//! scales its result is not known; `dsp::GAIN` makes up for it.

const N: usize = 2048;
const B: usize = 1024;
const TRAILER: u32 = 0xFFFF_ACE1;

/// A complex radix-2 FFT of 2048 points.
struct Fft {
    n: usize,
    /// Stage-contiguous twiddles: `exp(-2 pi i k / len)` for each stage's
    /// `k < half`, at offset `half - 1`.
    cos: Vec<f32>,
    sin: Vec<f32>,
    neg_sin: Vec<f32>,
    /// Bit-reversal swap pairs `(i, rev(i))` with `i < rev(i)`.
    swaps: Vec<(u32, u32)>,
}

fn fft() -> &'static Fft {
    static FFT: std::sync::OnceLock<Fft> = std::sync::OnceLock::new();
    FFT.get_or_init(|| {
        let bits = N.trailing_zeros();
        let swaps: Vec<(u32, u32)> = (0..N as u32)
            .filter_map(|i| {
                let j = i.reverse_bits() >> (u32::BITS - bits);
                (i < j).then_some((i, j))
            })
            .collect();
        let mut cos = Vec::with_capacity(N - 1);
        let mut sin = Vec::with_capacity(N - 1);
        let mut neg_sin = Vec::with_capacity(N - 1);
        let mut half = 1usize;
        while half < N {
            for k in 0..half {
                let a = -std::f64::consts::PI * k as f64 / half as f64;
                let s = a.sin() as f32;
                cos.push(a.cos() as f32);
                sin.push(s);
                neg_sin.push(-s);
            }
            half *= 2;
        }
        Fft {
            n: N,
            cos,
            sin,
            neg_sin,
            swaps,
        }
    })
}

impl Fft {
    /// In place; `inverse` conjugates the twiddles and does not scale.
    fn run(&self, re: &mut [f32], im: &mut [f32], inverse: bool) {
        let n = self.n;
        debug_assert!(re.len() == n && im.len() == n);
        for &(i, j) in &self.swaps {
            re.swap(i as usize, j as usize);
            im.swap(i as usize, j as usize);
        }
        let sin = if inverse { &self.neg_sin } else { &self.sin };
        // Strictly a runtime decision: CPUs without AVX2 or FMA take the
        // scalar stages, which compute the same butterflies.
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("fma") {
            // SAFETY: the runtime check confirmed AVX2 and FMA; the slices
            // have length `n` and the tables hold every stage's twiddles.
            unsafe { fft_stages_avx2(n, re, im, &self.cos, sin, inverse) };
            return;
        }
        fft_stages_scalar(n, re, im, &self.cos, sin, inverse);
    }
}

/// The first two stages of the transform, where the twiddles are `1`, `-i`
/// and `i`: no table lookups.
#[inline]
fn fft_stages_small(n: usize, re: &mut [f32], im: &mut [f32], inverse: bool) {
    // Stage 1: len = 2, half = 1, twiddle = (1, 0).
    for start in (0..n).step_by(2) {
        let (ra, rb) = (re[start], re[start + 1]);
        let (ia, ib) = (im[start], im[start + 1]);
        re[start] = ra + rb;
        re[start + 1] = ra - rb;
        im[start] = ia + ib;
        im[start + 1] = ia - ib;
    }
    // Stage 2: len = 4, half = 2, twiddles = (1, 0) and (0, +/-1).
    if n >= 4 {
        if inverse {
            for start in (0..n).step_by(4) {
                let (ra0, rb0) = (re[start], re[start + 2]);
                let (ia0, ib0) = (im[start], im[start + 2]);
                re[start] = ra0 + rb0;
                re[start + 2] = ra0 - rb0;
                im[start] = ia0 + ib0;
                im[start + 2] = ia0 - ib0;

                let (ra1, rb1) = (re[start + 1], re[start + 3]);
                let (ia1, ib1) = (im[start + 1], im[start + 3]);
                re[start + 1] = ra1 - ib1;
                re[start + 3] = ra1 + ib1;
                im[start + 1] = ia1 + rb1;
                im[start + 3] = ia1 - rb1;
            }
        } else {
            for start in (0..n).step_by(4) {
                let (ra0, rb0) = (re[start], re[start + 2]);
                let (ia0, ib0) = (im[start], im[start + 2]);
                re[start] = ra0 + rb0;
                re[start + 2] = ra0 - rb0;
                im[start] = ia0 + ib0;
                im[start + 2] = ia0 - ib0;

                let (ra1, rb1) = (re[start + 1], re[start + 3]);
                let (ia1, ib1) = (im[start + 1], im[start + 3]);
                re[start + 1] = ra1 + ib1;
                re[start + 3] = ra1 - ib1;
                im[start + 1] = ia1 - rb1;
                im[start + 3] = ia1 + rb1;
            }
        }
    }
}

fn fft_stages_scalar(n: usize, re: &mut [f32], im: &mut [f32], cos: &[f32], sin: &[f32], inverse: bool) {
    fft_stages_small(n, re, im, inverse);
    let mut half = 4;
    while half < n {
        let len = half * 2;
        let wrs = &cos[half - 1..half - 1 + half];
        let wis = &sin[half - 1..half - 1 + half];
        for start in (0..n).step_by(len) {
            for k in 0..half {
                let (wr, wi) = (wrs[k], wis[k]);
                let (a, b) = (start + k, start + k + half);
                let (br, bi) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                re[b] = re[a] - br;
                im[b] = im[a] - bi;
                re[a] += br;
                im[a] += bi;
            }
        }
        half = len;
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn fft_stages_avx2(n: usize, re: &mut [f32], im: &mut [f32], cos: &[f32], sin: &[f32], inverse: bool) {
    use std::arch::x86_64::*;

    fft_stages_small(n, re, im, inverse);

    // Stage 3: len = 8, half = 4 (4-wide butterfly).
    if n >= 8 {
        // SAFETY: the twiddles of half = 4 sit at offset 3; 4 of them.
        let wr = unsafe { _mm_loadu_ps(cos.as_ptr().add(3)) };
        let wi = unsafe { _mm_loadu_ps(sin.as_ptr().add(3)) };
        let rp = re.as_mut_ptr();
        let ip = im.as_mut_ptr();
        for start in (0..n).step_by(8) {
            // SAFETY: 8 points from `start`, inside the slices.
            unsafe {
                let ra = _mm_loadu_ps(rp.add(start));
                let ia = _mm_loadu_ps(ip.add(start));
                let rb = _mm_loadu_ps(rp.add(start + 4));
                let ib = _mm_loadu_ps(ip.add(start + 4));
                let tr = _mm_fmsub_ps(rb, wr, _mm_mul_ps(ib, wi));
                let ti = _mm_fmadd_ps(rb, wi, _mm_mul_ps(ib, wr));
                _mm_storeu_ps(rp.add(start), _mm_add_ps(ra, tr));
                _mm_storeu_ps(ip.add(start), _mm_add_ps(ia, ti));
                _mm_storeu_ps(rp.add(start + 4), _mm_sub_ps(ra, tr));
                _mm_storeu_ps(ip.add(start + 4), _mm_sub_ps(ia, ti));
            }
        }
    }

    // Stages with half >= 8: 8-wide butterflies.
    let mut half = 8usize;
    let rp = re.as_mut_ptr();
    let ip = im.as_mut_ptr();
    while half < n {
        let len = half * 2;
        // SAFETY: the stage's twiddles begin at `half - 1`.
        let wrp = unsafe { cos.as_ptr().add(half - 1) };
        let wip = unsafe { sin.as_ptr().add(half - 1) };
        for start in (0..n).step_by(len) {
            let mut k = 0usize;
            while k < half {
                // SAFETY: `k` and `k + half` are inside this len-block, and
                // the twiddles `k..k + 8` are inside the stage's run.
                unsafe {
                    let wr = _mm256_loadu_ps(wrp.add(k));
                    let wi = _mm256_loadu_ps(wip.add(k));
                    let ra = _mm256_loadu_ps(rp.add(start + k));
                    let ia = _mm256_loadu_ps(ip.add(start + k));
                    let rb = _mm256_loadu_ps(rp.add(start + k + half));
                    let ib = _mm256_loadu_ps(ip.add(start + k + half));
                    let tr = _mm256_fmsub_ps(rb, wr, _mm256_mul_ps(ib, wi));
                    let ti = _mm256_fmadd_ps(rb, wi, _mm256_mul_ps(ib, wr));
                    _mm256_storeu_ps(rp.add(start + k), _mm256_add_ps(ra, tr));
                    _mm256_storeu_ps(ip.add(start + k), _mm256_add_ps(ia, ti));
                    _mm256_storeu_ps(rp.add(start + k + half), _mm256_sub_ps(ra, tr));
                    _mm256_storeu_ps(ip.add(start + k + half), _mm256_sub_ps(ia, ti));
                }
                k += 8;
            }
        }
        half = len;
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn mac_bins_avx2(re: &mut [f32], im: &mut [f32], xr: &[f32], xi: &[f32], hr: &[f32], hi: &[f32]) {
    use std::arch::x86_64::*;

    let bins = re.len();
    let chunks = bins & !7;
    let rp = re.as_mut_ptr();
    let ip = im.as_mut_ptr();
    let xrp = xr.as_ptr();
    let xip = xi.as_ptr();
    let hrp = hr.as_ptr();
    let hip = hi.as_ptr();
    let mut b = 0usize;
    while b < chunks {
        // SAFETY: 8 bins at `b`, all slices length `bins`.
        unsafe {
            let ar = _mm256_loadu_ps(xrp.add(b));
            let ai = _mm256_loadu_ps(xip.add(b));
            let br = _mm256_loadu_ps(hrp.add(b));
            let bi = _mm256_loadu_ps(hip.add(b));
            let yr = _mm256_loadu_ps(rp.add(b));
            let yi = _mm256_loadu_ps(ip.add(b));
            let yr = _mm256_fnmadd_ps(ai, bi, _mm256_fmadd_ps(ar, br, yr));
            let yi = _mm256_fmadd_ps(ai, br, _mm256_fmadd_ps(ar, bi, yi));
            _mm256_storeu_ps(rp.add(b), yr);
            _mm256_storeu_ps(ip.add(b), yi);
        }
        b += 8;
    }
    while b < bins {
        let (ar, ai) = (xr[b], xi[b]);
        let (br, bi) = (hr[b], hi[b]);
        re[b] += ar * br - ai * bi;
        im[b] += ar * bi + ai * br;
        b += 1;
    }
}

/// One mono convolution stream's state.
pub(super) struct Convolver {
    /// The response's windows: `parts` blocks of 1024 bins, split re/im.
    h_re: Vec<f32>,
    h_im: Vec<f32>,
    parts: usize,
    /// The last `parts` input spectra, a ring; `head` is the newest.
    x_re: Vec<f32>,
    x_im: Vec<f32>,
    head: usize,
    /// Input blocks in a row that were silent: once the ring holds only
    /// silence, the output is silence without any arithmetic.
    quiet: usize,
    /// One block's FFT and spectrum sum, reused every block instead of
    /// stacking four 8 KiB arrays per call.
    re: Vec<f32>,
    im: Vec<f32>,
    yr: Vec<f32>,
    yi: Vec<f32>,
}

impl Convolver {
    /// `None` when the response is not in the layout described above.
    pub(super) fn new(ir: &[f32]) -> Option<Self> {
        if ir.is_empty() || !ir.len().is_multiple_of(N) {
            return None;
        }
        let mut blocks = ir.len() / N;
        if ir[(blocks - 1) * N].to_bits() == TRAILER {
            blocks -= 1;
        }
        // trailing windows of zeros add nothing
        while blocks > 0 && ir[(blocks - 1) * N..blocks * N].iter().all(|&v| v == 0.0) {
            blocks -= 1;
        }
        let parts = blocks.max(1);
        let mut h_re = vec![0f32; parts * B];
        let mut h_im = vec![0f32; parts * B];
        for k in 0..blocks {
            let block = &ir[k * N..(k + 1) * N];
            for bin in 0..B {
                let (r, i) = (block[2 * bin], block[2 * bin + 1]);
                // a non-finite value is not response data; leave it out
                h_re[k * B + bin] = if r.is_finite() { r } else { 0.0 };
                h_im[k * B + bin] = if i.is_finite() { i } else { 0.0 };
            }
        }
        Some(Self {
            h_re,
            h_im,
            parts,
            x_re: vec![0f32; parts * B],
            x_im: vec![0f32; parts * B],
            head: 0,
            quiet: usize::MAX,
            re: vec![0.0; N],
            im: vec![0.0; N],
            yr: vec![0.0; N],
            yi: vec![0.0; N],
        })
    }

    /// One block: 1024 input samples in, 1024 output samples out, times `gain`.
    pub(super) fn process(&mut self, input: &[f32], output: &mut [f32], gain: f32) {
        let silent = input.iter().all(|&v| v == 0.0 || !v.is_finite());
        self.quiet = if silent { self.quiet.saturating_add(1) } else { 0 };
        self.head = (self.head + 1) % self.parts;
        let slot = self.head * B;
        if silent {
            self.x_re[slot..slot + B].fill(0.0);
            self.x_im[slot..slot + B].fill(0.0);
            if self.quiet >= self.parts {
                output.fill(0.0);
                return;
            }
        } else {
            self.re.fill(0.0);
            self.im.fill(0.0);
            for (r, &v) in self.re.iter_mut().zip(input) {
                *r = if v.is_finite() { v } else { 0.0 };
            }
            fft().run(&mut self.re, &mut self.im, false);
            self.x_re[slot..slot + B].copy_from_slice(&self.re[..B]);
            self.x_im[slot..slot + B].copy_from_slice(&self.im[..B]);
        }
        // sum over k of X[t-k] * H[k]
        // Bins 0..=B are zeroed (bin B, the Nyquist one, stays zero); the
        // mirror below fills B+1..N.
        self.yr[..=B].fill(0.0);
        self.yi[..=B].fill(0.0);
        // Strictly a runtime decision: a CPU without AVX2 or FMA takes the
        // scalar sum below, which computes the same products.
        #[cfg(target_arch = "x86_64")]
        let use_avx2 = std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("fma");
        for k in 0..self.parts {
            let x = ((self.head + self.parts - k) % self.parts) * B;
            let h = k * B;
            #[cfg(target_arch = "x86_64")]
            if use_avx2 {
                // SAFETY: the runtime check confirmed AVX2 and FMA; each
                // slice is `B` bins and the two halves are disjoint.
                unsafe {
                    mac_bins_avx2(
                        &mut self.yr[..B],
                        &mut self.yi[..B],
                        &self.x_re[x..x + B],
                        &self.x_im[x..x + B],
                        &self.h_re[h..h + B],
                        &self.h_im[h..h + B],
                    );
                }
                continue;
            }
            let (xr, xi) = (&self.x_re[x..x + B], &self.x_im[x..x + B]);
            let (hr, hi) = (&self.h_re[h..h + B], &self.h_im[h..h + B]);
            for bin in 0..B {
                self.yr[bin] += xr[bin] * hr[bin] - xi[bin] * hi[bin];
                self.yi[bin] += xr[bin] * hi[bin] + xi[bin] * hr[bin];
            }
        }
        // the spectrum of a real signal: the upper half mirrors the lower (Nyquist bin stays 0)
        for bin in 1..B {
            self.yr[N - bin] = self.yr[bin];
            self.yi[N - bin] = -self.yi[bin];
        }
        self.yi[0] = 0.0;
        fft().run(&mut self.yr, &mut self.yi, true);
        let scale = gain / N as f32;
        for (o, &v) in output.iter_mut().zip(&self.yr[B..]) {
            *o = v * scale;
        }
    }
}

/// Builds a response in the hardware layout from time-domain samples, as
/// the title's responses were found to be laid out.
#[cfg(test)]
pub(super) fn layout(ir: &[f32]) -> Vec<f32> {
    // one window more than the response has blocks: its first half holds the last block
    let blocks = ir.len().div_ceil(B) + 1;
    let mut out = vec![0f32; (blocks + 1) * N];
    for k in 0..blocks {
        let mut re = [0f32; N];
        let mut im = [0f32; N];
        for (i, r) in re.iter_mut().enumerate() {
            let t = (k * B + i) as isize - B as isize;
            if t >= 0 && (t as usize) < ir.len() {
                *r = ir[t as usize];
            }
        }
        fft().run(&mut re, &mut im, false);
        for bin in 0..B {
            out[k * N + 2 * bin] = re[bin];
            out[k * N + 2 * bin + 1] = if bin == 0 { 0.0 } else { im[bin] };
        }
    }
    out[blocks * N] = f32::from_bits(TRAILER);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_matches_naive_dft() {
        let orig: Vec<f32> = (0..N).map(|i| ((i * 7 % 11) as f32) - 5.0).collect();
        let mut re = orig.clone();
        let mut im = vec![0.0f32; N];
        fft().run(&mut re, &mut im, false);
        for k in [0usize, 1, 2, 3, 7, 500, 1023] {
            let (mut sr, mut si) = (0.0f64, 0.0f64);
            for n in 0..N {
                let a = -2.0 * std::f64::consts::PI * (k * n) as f64 / N as f64;
                sr += orig[n] as f64 * a.cos();
                si += orig[n] as f64 * a.sin();
            }
            assert!((re[k] as f64 - sr).abs() < 1.0, "bin {k} re {} vs {sr}", re[k]);
            assert!((im[k] as f64 - si).abs() < 1.0, "bin {k} im {} vs {si}", im[k]);
        }
    }

    #[test]
    fn scalar_stages_compute_the_same_dft() {
        let f = fft();
        let orig: Vec<f32> = (0..N).map(|i| ((i * 5 % 17) as f32) - 8.0).collect();
        let (mut re, mut im) = (orig.clone(), vec![0.0f32; N]);
        for &(i, j) in &f.swaps {
            re.swap(i as usize, j as usize);
            im.swap(i as usize, j as usize);
        }
        fft_stages_scalar(f.n, &mut re, &mut im, &f.cos, &f.sin, false);
        let (mut avx_re, mut avx_im) = (orig.clone(), vec![0.0f32; N]);
        f.run(&mut avx_re, &mut avx_im, false);
        for i in 0..N {
            assert!((re[i] - avx_re[i]).abs() < 1e-2, "bin {i}: {} vs {}", re[i], avx_re[i]);
            assert!((im[i] - avx_im[i]).abs() < 1e-2, "bin {i}: {} vs {}", im[i], avx_im[i]);
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn avx2_bins_match_the_scalar_sum() {
        if !(std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("fma")) {
            return;
        }
        let xr: Vec<f32> = (0..B).map(|i| ((i * 3 % 23) as f32 - 11.0) / 7.0).collect();
        let xi: Vec<f32> = (0..B).map(|i| ((i * 5 % 19) as f32 - 9.0) / 9.0).collect();
        let hr: Vec<f32> = (0..B).map(|i| ((i * 7 % 13) as f32 - 6.0) / 5.0).collect();
        let hi: Vec<f32> = (0..B).map(|i| ((i * 11 % 17) as f32 - 8.0) / 11.0).collect();
        let (mut re, mut im) = (vec![0.0f32; B], vec![0.0f32; B]);
        // SAFETY: the test checked AVX2 and FMA; slices are `B` long.
        unsafe { mac_bins_avx2(&mut re, &mut im, &xr, &xi, &hr, &hi) };
        for b in 0..B {
            let want_re = xr[b] * hr[b] - xi[b] * hi[b];
            let want_im = xr[b] * hi[b] + xi[b] * hr[b];
            assert!((re[b] - want_re).abs() < 1e-4, "bin {b}: {} vs {want_re}", re[b]);
            assert!((im[b] - want_im).abs() < 1e-4, "bin {b}: {} vs {want_im}", im[b]);
        }
    }

    #[test]
    fn matches_a_direct_convolution_across_blocks() {
        let ir: Vec<f32> = (0..2500).map(|i| ((i * 37 % 101) as f32 - 50.0) / 400.0 * (-(i as f32) / 900.0).exp()).collect();
        let mut c = Convolver::new(&layout(&ir)).unwrap();
        let input: Vec<f32> = (0..B * 5).map(|i| ((i * 13 % 29) as f32 - 14.0) / 20.0).collect();
        let mut got = vec![0f32; B * 5];
        for (i, o) in input.chunks(B).zip(got.chunks_mut(B)) {
            c.process(i, o, 1.0);
        }
        for n in 0..B * 5 {
            let want: f32 = (0..=n).filter(|&m| n - m < ir.len()).map(|m| input[m] * ir[n - m]).sum();
            assert!((got[n] - want).abs() < 2e-3, "sample {n}: {} vs {want}", got[n]);
        }
    }

    #[test]
    fn a_silent_ring_gives_silence() {
        let mut c = Convolver::new(&layout(&[1.0, 0.5])).unwrap();
        let mut out = vec![1f32; B];
        for _ in 0..4 {
            c.process(&[0.0; B], &mut out, 1.0);
        }
        assert!(out.iter().all(|&v| v == 0.0));
    }
}
