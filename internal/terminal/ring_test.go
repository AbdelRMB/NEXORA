package terminal

import "testing"

func TestRing(t *testing.T) {
	r := newRing(8)
	r.write([]byte("abc"))
	if got := string(r.bytes()); got != "abc" {
		t.Fatal(got)
	}
	r.write([]byte("defgh"))
	if got := string(r.bytes()); got != "abcdefgh" {
		t.Fatal(got)
	}
	r.write([]byte("ij"))
	if got := string(r.bytes()); got != "cdefghij" {
		t.Fatal(got)
	}
	r.write([]byte("0123456789"))
	if got := string(r.bytes()); got != "23456789" {
		t.Fatal(got)
	}
	r.write([]byte("x"))
	if got := string(r.bytes()); got != "3456789x" {
		t.Fatal(got)
	}
	if got := newRing(0); len(got.bytes()) != 0 {
		t.Fatal("empty ring")
	}
}
