package testdb

import (
	"context"
	"testing"
)

func TestInsertProject(t *testing.T) {
	d := Open(t)
	p := InsertProject(t, d, Project{
		ID: "a", Favorite: true, Technologies: []string{"go"}, Tags: []string{"work"},
		Repo: &Repository{
			Checked: true, Upstream: "origin/main", Ahead: Int(2), Behind: Int(0), Unstaged: 1,
			Remote: &Remote{Owner: "o", Name: "r"},
		},
	})
	if p.Name != "project-a" || p.Source != "discovered" || p.Status != "active" || p.Path == "" {
		t.Errorf("defaults = %+v", p)
	}
	InsertProject(t, d, Project{ID: "b"})

	var name, url string
	var ahead, unstaged, favorite int
	err := d.Writer().QueryRowContext(context.Background(), `
		SELECT p.name, p.is_favorite, g.ahead, g.unstaged_count, m.fetch_url
		FROM projects p JOIN git_repositories g ON g.project_id = p.id JOIN git_remotes m ON m.repository_id = g.id
		WHERE p.id = 'a'`).Scan(&name, &favorite, &ahead, &unstaged, &url)
	if err != nil {
		t.Fatal(err)
	}
	if favorite != 1 || ahead != 2 || unstaged != 1 || url != "https://github.com/o/r" {
		t.Errorf("row = %s %d %d %d %s", name, favorite, ahead, unstaged, url)
	}
	var count int
	if err := d.Writer().QueryRowContext(context.Background(), `SELECT count(*) FROM git_repositories`).Scan(&count); err != nil || count != 1 {
		t.Errorf("repositories = %d, %v", count, err)
	}
}
