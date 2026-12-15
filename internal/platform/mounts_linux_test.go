package platform

import "testing"

func TestParseMounts(t *testing.T) {
	data := []byte("proc /proc proc rw 0 0\n/dev/sda1 / ext4 rw 0 0\nserver:/x /mnt/my\\040share nfs4 rw 0 0\ntmpfs /tmp tmpfs rw 0 0\n/dev/sda1 / ext4 rw 0 0\n")
	got := parseMounts(data)
	if len(got) != 3 {
		t.Fatalf("got %+v", got)
	}
	if got[1].Root != "/mnt/my share" || got[1].Kind != VolumeNetwork || got[2].Kind != VolumeRAM || got[0].Kind != VolumeFixed {
		t.Fatalf("got %+v", got)
	}
}
