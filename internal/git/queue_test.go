package git

import "testing"

func TestQueueOrder(t *testing.T) {
	q := NewQueue(nil, 1)
	q.Request(PriorityRest, "rest1", "rest2")
	q.Request(PriorityFavorite, "fav")
	q.Request(PriorityVisible, "rest2") // raised
	q.Request(PriorityRest, "fav")      // never lowered
	q.Request(PriorityActive, "active")
	var order []string
	for {
		id, _, ok := q.next()
		if !ok {
			break
		}
		order = append(order, id)
	}
	want := []string{"active", "rest2", "fav", "rest1"}
	if len(order) != len(want) {
		t.Fatalf("order = %v", order)
	}
	for i := range want {
		if order[i] != want[i] {
			t.Fatalf("order = %v, want %v", order, want)
		}
	}
	// A repository requested while it is read is read again afterwards.
	q.Request(PriorityVisible, "active")
	if q.Pending() != 0 || q.again["active"] != PriorityVisible {
		t.Fatalf("again = %v, pending = %d", q.again, q.Pending())
	}
}
