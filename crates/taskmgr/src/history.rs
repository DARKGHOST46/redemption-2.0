//! Fixed-capacity ring buffers backing 60/120Hz CPU, RAM, Disk, Network, and GPU sparklines.

#[derive(Clone, Debug)]
pub struct RingSeries<const N: usize> {
    buf: [f32; N],
    head: usize,
    len: usize,
}

impl<const N: usize> Default for RingSeries<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> RingSeries<N> {
    pub const fn new() -> Self {
        Self {
            buf: [0.0; N],
            head: 0,
            len: 0,
        }
    }

    pub fn push(&mut self, value: f32) {
        if N == 0 {
            return;
        }
        let clean = if value.is_finite() { value } else { 0.0 };
        self.buf[self.head] = clean;
        self.head = (self.head + 1) % N;
        if self.len < N {
            self.len += 1;
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn latest(&self) -> Option<f32> {
        if self.len == 0 || N == 0 {
            return None;
        }
        let idx = (self.head + N - 1) % N;
        Some(self.buf[idx])
    }

    /// Returns stored samples oldest-to-newest.
    pub fn samples(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.len);
        if self.len == 0 || N == 0 {
            return out;
        }
        let start = if self.len == N { self.head } else { 0 };
        for i in 0..self.len {
            out.push(self.buf[(start + i) % N]);
        }
        out
    }

    pub fn average(&self) -> f32 {
        if self.len == 0 {
            return 0.0;
        }
        self.samples().into_iter().sum::<f32>() / self.len as f32
    }

    pub fn peak(&self) -> f32 {
        self.samples().into_iter().fold(0.0_f32, f32::max)
    }

    /// Normalizes all samples into `[0.0, 1.0]` given a positive scale ceiling.
    pub fn normalized(&self, ceiling: f32) -> Vec<f32> {
        let max_val = if ceiling > 0.0 && ceiling.is_finite() {
            ceiling
        } else {
            self.peak().max(1.0)
        };
        self.samples()
            .into_iter()
            .map(|v| (v / max_val).clamp(0.0, 1.0))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_series_wraps_oldest_to_newest() {
        let mut ring = RingSeries::<4>::new();
        assert!(ring.is_empty());
        for v in [10.0, 20.0, 30.0, 40.0, 50.0, 60.0] {
            ring.push(v);
        }
        assert_eq!(ring.len(), 4);
        assert_eq!(ring.latest(), Some(60.0));
        assert_eq!(ring.samples(), vec![30.0, 40.0, 50.0, 60.0]);
        assert!((ring.average() - 45.0).abs() < 1e-4);
        assert!((ring.peak() - 60.0).abs() < 1e-4);
        assert_eq!(ring.normalized(100.0), vec![0.3, 0.4, 0.5, 0.6]);
    }
}
