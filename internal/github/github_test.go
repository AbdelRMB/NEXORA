package github

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/secrets"
	"github.com/AbdelRMB/NEXORA/internal/testutil/testdb"
)

const testToken = "test-token-value-123"

type fixture struct {
	db     *db.DB
	auth   *Auth
	client *Client
	store  *secrets.VaultStore
	bus    *core.Bus
	server *httptest.Server
	mux    *http.ServeMux
	calls  atomic.Int64
}

func newFixture(t *testing.T, clientID string) *fixture {
	t.Helper()
	f := &fixture{db: testdb.Open(t), store: secrets.NewMemoryStore(), mux: http.NewServeMux()}
	f.bus = core.NewBus(core.SystemClock{})
	t.Cleanup(f.bus.Close)
	f.server = httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		f.calls.Add(1)
		f.mux.ServeHTTP(w, r)
	}))
	t.Cleanup(f.server.Close)
	f.mux.HandleFunc("GET /user", func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("Authorization") != "Bearer "+testToken {
			w.WriteHeader(http.StatusUnauthorized)
			return
		}
		w.Header().Set("X-OAuth-Scopes", "repo, read:org")
		_, _ = w.Write([]byte(`{"id":42,"login":"ada","name":"Ada","avatar_url":"https://x/a.png"}`))
	})
	f.auth = NewAuth(AuthConfig{DB: f.db, Store: f.store, Bus: f.bus, Clock: core.SystemClock{}, OAuthURL: f.server.URL, ClientID: clientID})
	f.client = NewClient(Config{BaseURL: f.server.URL, DB: f.db, Bus: f.bus, Clock: core.SystemClock{}, Tokens: f.auth})
	f.auth.Attach(f.client)
	return f
}

func (f *fixture) login(t *testing.T) {
	t.Helper()
	if _, err := f.auth.LoginWithToken(context.Background(), testToken); err != nil {
		t.Fatal(err)
	}
}

func TestTokenLoginNeverStoresTheToken(t *testing.T) {
	f := newFixture(t, "")
	ctx := context.Background()
	if _, _, err := f.client.Repository(ctx, PriorityUser, "a", "b", false); core.CodeOf(err) != core.CodeGitHubNotConnected {
		t.Fatalf("not connected = %v", err)
	}
	if _, err := f.auth.LoginWithToken(ctx, "wrong"); core.CodeOf(err) != core.CodeGitHubTokenInvalid {
		t.Fatalf("wrong token = %v", err)
	}
	acc, err := f.auth.LoginWithToken(ctx, testToken)
	if err != nil || acc.Login != "ada" || acc.ID != "42" || len(acc.Scopes) != 2 || acc.Method != "pat" {
		t.Fatalf("account = %+v, %v", acc, err)
	}
	stored, err := f.store.Get(ctx, "github:42")
	if err != nil || stored.Reveal() != testToken {
		t.Fatalf("vault = %v", err)
	}
	// The token is nowhere in the database.
	var hits int
	for _, table := range []string{"github_accounts", "github_api_cache", "github_repositories", "settings"} {
		rows, err := f.db.Writer().QueryContext(ctx, "SELECT * FROM "+table)
		if err != nil {
			t.Fatal(err)
		}
		cols, _ := rows.Columns()
		for rows.Next() {
			values := make([]any, len(cols))
			ptrs := make([]any, len(cols))
			for i := range values {
				ptrs[i] = &values[i]
			}
			_ = rows.Scan(ptrs...)
			if strings.Contains(fmt.Sprint(values...), testToken) {
				hits++
			}
		}
		_ = rows.Close()
	}
	if hits != 0 {
		t.Fatalf("the token was found %d times in the database", hits)
	}
	if b, _ := json.Marshal(acc); strings.Contains(string(b), testToken) {
		t.Fatal("token in the account")
	}

	if err := f.auth.Logout(ctx); err != nil {
		t.Fatal(err)
	}
	if _, err := f.store.Get(ctx, "github:42"); core.CodeOf(err) != core.CodeSecretNotFound {
		t.Fatalf("secret left: %v", err)
	}
	if a, _ := f.auth.Account(ctx); a != nil {
		t.Fatalf("account left: %+v", a)
	}
}

func TestCacheAndConditionalRequests(t *testing.T) {
	f := newFixture(t, "")
	ctx := context.Background()
	f.login(t)
	var conditional atomic.Int64
	f.mux.HandleFunc("GET /repos/me/app", func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("X-RateLimit-Limit", "5000")
		w.Header().Set("X-RateLimit-Remaining", "4999")
		w.Header().Set("X-RateLimit-Reset", fmt.Sprint(time.Now().Add(time.Hour).Unix()))
		if r.Header.Get("If-None-Match") == `"v1"` {
			conditional.Add(1)
			w.WriteHeader(http.StatusNotModified)
			return
		}
		w.Header().Set("ETag", `"v1"`)
		_, _ = w.Write([]byte(`{"full_name":"Me/App","description":"d","private":true,"default_branch":"main","permissions":{"push":true}}`))
	})
	repo, access, err := f.client.Repository(ctx, PriorityUser, "me", "app", false)
	if err != nil || access != AccessAccessible || repo.DefaultBranch != "main" {
		t.Fatalf("repo = %+v %s %v", repo, access, err)
	}
	before := f.calls.Load()
	if _, _, err := f.client.Repository(ctx, PriorityUser, "me", "app", false); err != nil || f.calls.Load() != before {
		t.Fatalf("fresh cache not used: %v", err)
	}
	if _, _, err := f.client.Repository(ctx, PriorityUser, "me", "app", true); err != nil || conditional.Load() != 1 {
		t.Fatalf("conditional = %d, %v", conditional.Load(), err)
	}
	if rate := f.client.Rate(); rate.Limit != 5000 || rate.Remaining != 4999 {
		t.Fatalf("rate = %+v", rate)
	}
	row, err := f.db.Read().GetGitHubRepository(ctx, Key("me", "app"))
	if err != nil || row.Visibility != "private" || row.CanPush != 1 || row.FullName != "Me/App" {
		t.Fatalf("saved = %+v, %v", row, err)
	}

	// GitHub unreachable: the cached copy is served as stale.
	f.server.Close()
	meta, err := f.client.Get(ctx, PriorityUser, "/repos/me/app", 0, true, nil)
	if err != nil || !meta.Stale {
		t.Fatalf("stale = %+v, %v", meta, err)
	}
}

func TestErrorsAndAccess(t *testing.T) {
	f := newFixture(t, "")
	ctx := context.Background()
	f.login(t)
	f.mux.HandleFunc("GET /repos/me/gone", func(w http.ResponseWriter, _ *http.Request) { w.WriteHeader(http.StatusNotFound) })
	f.mux.HandleFunc("GET /repos/org/locked", func(w http.ResponseWriter, _ *http.Request) {
		w.WriteHeader(http.StatusForbidden)
		_, _ = w.Write([]byte("{\"message\":\"Although you appear to have the correct authorization credentials, the `acme` organization has enabled OAuth App access restrictions\"}"))
	})
	f.mux.HandleFunc("GET /repos/me/limited", func(w http.ResponseWriter, _ *http.Request) {
		w.Header().Set("Retry-After", "30")
		w.WriteHeader(http.StatusForbidden)
		_, _ = w.Write([]byte(`{"message":"You have exceeded a secondary rate limit"}`))
	})
	f.mux.HandleFunc("POST /user/repos", func(w http.ResponseWriter, _ *http.Request) {
		w.WriteHeader(http.StatusUnprocessableEntity)
		_, _ = w.Write([]byte(`{"message":"Repository creation failed.","errors":[{"message":"name already exists on this account"}]}`))
	})
	if _, access, err := f.client.Repository(ctx, PriorityUser, "me", "gone", false); access != AccessNotFound || core.CodeOf(err) != core.CodeGitHubNotFound {
		t.Fatalf("gone = %s %v", access, err)
	}
	_, access, err := f.client.Repository(ctx, PriorityUser, "org", "locked", false)
	if access != AccessOrgRestricted || core.AsAppError(err).Params["org"] != "acme" {
		t.Fatalf("locked = %s %v", access, err)
	}
	_, err = f.client.CreateRepository(ctx, NewRepository{Name: "app"})
	if e := core.AsAppError(err); e.Code != core.CodeGitHubValidation || !strings.Contains(e.Params["message"], "already exists") {
		t.Fatalf("validation = %v", err)
	}
	if _, _, err := f.client.Repository(ctx, PriorityUser, "me", "limited", false); core.CodeOf(err) != core.CodeGitHubRateLimited {
		t.Fatalf("limited = %v", err)
	}
	// During the pause nothing is sent.
	before := f.calls.Load()
	if _, _, err := f.client.Repository(ctx, PriorityUser, "me", "other", false); core.CodeOf(err) != core.CodeGitHubRateLimited || f.calls.Load() != before {
		t.Fatalf("paused = %v", err)
	}
	if _, _, err := f.client.Repository(ctx, PriorityUser, "../x", "y", false); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Fatalf("bad name = %v", err)
	}
}

func TestExpiredTokenAndPagination(t *testing.T) {
	f := newFixture(t, "")
	ctx := context.Background()
	f.login(t)
	f.mux.HandleFunc("GET /user/repos", func(w http.ResponseWriter, r *http.Request) {
		page := r.URL.Query().Get("page")
		if page == "" {
			w.Header().Set("Link", fmt.Sprintf(`<%s/user/repos?per_page=100&page=2>; rel="next"`, f.server.URL))
			_, _ = w.Write([]byte(`[{"full_name":"a/one"}]`))
			return
		}
		_, _ = w.Write([]byte(`[{"full_name":"a/two"}]`))
	})
	list, err := f.client.UserRepositories(ctx, false)
	if err != nil || len(list) != 2 || list[1].FullName != "a/two" {
		t.Fatalf("pages = %+v, %v", list, err)
	}
	f.mux.HandleFunc("GET /repos/me/x", func(w http.ResponseWriter, _ *http.Request) { w.WriteHeader(http.StatusUnauthorized) })
	if _, _, err := f.client.Repository(ctx, PriorityUser, "me", "x", false); core.CodeOf(err) != core.CodeGitHubAuthExpired {
		t.Fatalf("expired = %v", err)
	}
	if acc, _ := f.auth.Account(ctx); acc == nil || acc.Status != "expired" {
		t.Fatalf("account = %+v", acc)
	}
	// A wrong token entered does not expire the connected account.
	if _, err := f.auth.LoginWithToken(ctx, "another"); core.CodeOf(err) != core.CodeGitHubTokenInvalid {
		t.Fatal(err)
	}
}

func TestDeviceFlow(t *testing.T) {
	f := newFixture(t, "client-id")
	ctx := context.Background()
	var polls atomic.Int64
	f.mux.HandleFunc("POST /login/device/code", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		if r.Form.Get("scope") != "repo read:org user:email workflow" {
			t.Errorf("scope = %q", r.Form.Get("scope"))
		}
		_, _ = w.Write([]byte(`{"device_code":"dc","user_code":"ABCD-1234","verification_uri":"https://github.com/login/device","expires_in":900,"interval":0}`))
	})
	f.mux.HandleFunc("POST /login/oauth/access_token", func(w http.ResponseWriter, _ *http.Request) {
		if polls.Add(1) == 1 {
			_, _ = w.Write([]byte(`{"error":"authorization_pending"}`))
			return
		}
		_, _ = w.Write([]byte(`{"access_token":"` + testToken + `"}`))
	})
	if _, err := f.auth.DeviceStart(ctx, []string{"admin:everything"}); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Fatal(err)
	}
	d, err := f.auth.DeviceStart(ctx, []string{"workflow"})
	if err != nil || d.UserCode != "ABCD-1234" {
		t.Fatalf("device = %+v, %v", d, err)
	}
	f.auth.devices[d.ID].interval = 10 * time.Millisecond
	acc, err := f.auth.DeviceWait(ctx, d.ID)
	if err != nil || acc.Method != "device" || polls.Load() != 2 {
		t.Fatalf("account = %+v, %v (%d polls)", acc, err, polls.Load())
	}
	none := newFixture(t, "")
	if _, err := none.auth.DeviceStart(ctx, nil); core.CodeOf(err) != core.CodeGitHubDeviceFlowUnavailable {
		t.Fatal(err)
	}
}

func TestPrioritySlots(t *testing.T) {
	s := newPrioritySlots(1)
	ctx := context.Background()
	release, _ := s.acquire(ctx, PriorityUser)
	order := make(chan Priority, 2)
	for _, p := range []Priority{PriorityBackground, PriorityView} {
		go func() {
			r, _ := s.acquire(ctx, p)
			order <- p
			r()
		}()
	}
	time.Sleep(50 * time.Millisecond)
	release()
	if first := <-order; first != PriorityView {
		t.Fatalf("first = %v", first)
	}
	<-order
}

func TestParseHostname(t *testing.T) {
	if h := parseHostname("user git\nhostname github.com\nport 22\n"); h != "github.com" {
		t.Fatal(h)
	}
	if validAlias("-oProxyCommand=x") || !validAlias("github-work") {
		t.Fatal("alias validation")
	}
}
