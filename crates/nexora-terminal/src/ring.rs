//! The last bytes of a session's output, kept to restore its content.

/// A circular buffer of bytes; the oldest are dropped when it is full.
#[derive(Debug, Default)]
pub struct Ring {
    buf: Vec<u8>,
    start: usize,
    size: usize,
}

impl Ring {
    /// A buffer of `capacity` bytes.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            buf: vec![0; capacity],
            start: 0,
            size: 0,
        }
    }

    /// Appends `p`, dropping the oldest bytes when full.
    pub fn write(&mut self, p: &[u8]) {
        let c = self.buf.len();
        if c == 0 {
            return;
        }
        if p.len() >= c {
            self.buf.copy_from_slice(&p[p.len() - c..]);
            self.start = 0;
            self.size = c;
            return;
        }
        let end = (self.start + self.size) % c;
        let first = (c - end).min(p.len());
        self.buf[end..end + first].copy_from_slice(&p[..first]);
        self.buf[..p.len() - first].copy_from_slice(&p[first..]);
        self.size += p.len();
        if self.size > c {
            self.start = (self.start + self.size - c) % c;
            self.size = c;
        }
    }

    /// The content, oldest first.
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let c = self.buf.len();
        let mut out = Vec::with_capacity(self.size);
        if self.start + self.size <= c {
            out.extend_from_slice(&self.buf[self.start..self.start + self.size]);
        } else {
            out.extend_from_slice(&self.buf[self.start..]);
            out.extend_from_slice(&self.buf[..(self.start + self.size) % c]);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::Ring;

    #[test]
    fn the_last_bytes_are_kept_in_order() {
        let mut r = Ring::new(5);
        r.write(b"ab");
        assert_eq!(r.bytes(), b"ab");
        r.write(b"cde");
        assert_eq!(r.bytes(), b"abcde");
        r.write(b"fg");
        assert_eq!(r.bytes(), b"cdefg");
        r.write(b"0123456789");
        assert_eq!(r.bytes(), b"56789");
        r.write(b"x");
        assert_eq!(r.bytes(), b"6789x");
        Ring::new(0).write(b"nothing");
    }
}
