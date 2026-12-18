//! The last bytes of a session's output, kept to restore its content.

/// A circular buffer of bytes; the oldest are dropped when it is full. The
/// memory grows with the output, up to the capacity: a quiet terminal does
/// not hold its whole buffer.
#[derive(Debug, Default)]
pub struct Ring {
    buf: Vec<u8>,
    capacity: usize,
    start: usize,
    size: usize,
}

impl Ring {
    /// A buffer of at most `capacity` bytes.
    #[must_use]
    pub const fn new(capacity: usize) -> Self {
        Self {
            buf: Vec::new(),
            capacity,
            start: 0,
            size: 0,
        }
    }

    /// Appends `p`, dropping the oldest bytes when full.
    pub fn write(&mut self, p: &[u8]) {
        let c = self.capacity;
        if c == 0 {
            return;
        }
        if p.len() >= c {
            self.buf.clear();
            self.buf.extend_from_slice(&p[p.len() - c..]);
            self.start = 0;
            self.size = c;
            return;
        }
        // Still growing: the content starts at 0 and fills the vector.
        let mut p = p;
        if self.buf.len() < c {
            let n = (c - self.buf.len()).min(p.len());
            self.buf.extend_from_slice(&p[..n]);
            self.size = self.buf.len();
            p = &p[n..];
            if p.is_empty() {
                return;
            }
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

    #[test]
    fn the_buffer_grows_with_the_output_only() {
        let mut r = Ring::new(1 << 20);
        r.write(b"prompt> ");
        assert_eq!(r.buf.len(), 8);
        let mut small = Ring::new(4);
        small.write(b"abc");
        small.write(b"def");
        assert_eq!(small.bytes(), b"cdef");
        assert_eq!(small.buf.len(), 4);
    }
}
