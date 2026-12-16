package terminal

// ring keeps the last bytes of a session's output, to redraw it in a new
// view (page reloaded, view opened again). It is not safe for concurrent
// use: the session locks around it.
type ring struct {
	buf   []byte
	start int // index of the oldest byte
	size  int
}

func newRing(capacity int) *ring { return &ring{buf: make([]byte, capacity)} }

// write appends p, dropping the oldest bytes when full.
func (r *ring) write(p []byte) {
	c := len(r.buf)
	if c == 0 {
		return
	}
	if len(p) >= c {
		copy(r.buf, p[len(p)-c:])
		r.start, r.size = 0, c
		return
	}
	end := (r.start + r.size) % c
	n := copy(r.buf[end:], p)
	copy(r.buf, p[n:])
	r.size += len(p)
	if r.size > c {
		r.start = (r.start + r.size - c) % c
		r.size = c
	}
}

// bytes returns the content, oldest first.
func (r *ring) bytes() []byte {
	out := make([]byte, 0, r.size)
	c := len(r.buf)
	if r.start+r.size <= c {
		return append(out, r.buf[r.start:r.start+r.size]...)
	}
	out = append(out, r.buf[r.start:]...)
	return append(out, r.buf[:(r.start+r.size)%c]...)
}
