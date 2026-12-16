package github

import (
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"io"
	"log/slog"
	"net/http"
	"net/url"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
	"github.com/AbdelRMB/NEXORA/internal/secrets"
)

// EventAccountChanged is published when an account connects, disconnects
// or expires. Payload: AccountChanged.
const EventAccountChanged core.EventName = "github.accountChanged"

// AccountChanged is the payload of EventAccountChanged.
type AccountChanged struct {
	Connected bool   `json:"connected"`
	Status    string `json:"status"` // connected, expired, or "" when disconnected
}

// DefaultOAuthURL is where the device flow runs.
const DefaultOAuthURL = "https://github.com"

// BaseScopes are asked for at the first connection: private repositories,
// organisations, e-mail addresses (commit attribution). Others are asked
// for when a feature needs them (ExtraScopes).
var BaseScopes = []string{"repo", "read:org", "user:email"}

// ExtraScopes may be added when a feature needs them.
var ExtraScopes = []string{"workflow", "delete_repo", "gist", "notifications", "admin:public_key", "admin:repo_hook", "project", "write:discussion", "admin:org"}

// Account is the connected GitHub account. Its token stays in the vault.
type Account struct {
	ID        string
	Login     string
	Name      string
	AvatarURL string
	Scopes    []string
	Method    string // device or pat
	Status    string // connected or expired
	CheckedAt time.Time
}

// User is a GitHub user as the API describes it.
type User struct {
	ID        int64  `json:"id"`
	Login     string `json:"login"`
	Name      string `json:"name"`
	AvatarURL string `json:"avatar_url"`
	Email     string `json:"email"`
}

// Auth connects and disconnects the GitHub account and gives its token to
// the client. It implements Tokens.
type Auth struct {
	db       *db.DB
	store    secrets.Store
	bus      *core.Bus
	clock    core.Clock
	logger   *slog.Logger
	http     *http.Client
	oauthURL string
	clientID string
	api      *Client

	mu      sync.Mutex
	token   *cachedToken
	devices map[string]*deviceSession
}

type cachedToken struct {
	accountID string
	secret    secrets.Secret
}

// AuthConfig configures Auth.
type AuthConfig struct {
	DB       *db.DB
	Store    secrets.Store
	Bus      *core.Bus
	Clock    core.Clock
	Logger   *slog.Logger
	HTTP     *http.Client
	OAuthURL string // DefaultOAuthURL when empty
	ClientID string // OAuth App client ID; empty disables the device flow
}

// NewAuth returns an Auth; Attach gives it the API client.
func NewAuth(cfg AuthConfig) *Auth {
	h := cfg.HTTP
	if h == nil {
		h = &http.Client{Timeout: requestTimeout}
	}
	oauth := cfg.OAuthURL
	if oauth == "" {
		oauth = DefaultOAuthURL
	}
	return &Auth{
		db: cfg.DB, store: cfg.Store, bus: cfg.Bus, clock: cfg.Clock, logger: core.ModuleLogger(cfg.Logger, "github"),
		http: h, oauthURL: strings.TrimRight(oauth, "/"), clientID: cfg.ClientID, devices: map[string]*deviceSession{},
	}
}

// Attach sets the API client used to validate tokens.
func (a *Auth) Attach(c *Client) { a.api = c }

// DeviceFlowAvailable reports whether this build can use the device flow.
func (a *Auth) DeviceFlowAvailable() bool { return a.clientID != "" }

// Account returns the connected account, or nil.
func (a *Auth) Account(ctx context.Context) (*Account, error) {
	row, err := a.db.Read().GetGitHubAccount(ctx)
	if errors.Is(err, sql.ErrNoRows) {
		return nil, nil
	}
	if err != nil {
		return nil, db.Err(err)
	}
	return &Account{
		ID: row.ID, Login: row.Login, Name: row.Name, AvatarURL: row.AvatarUrl, Scopes: splitScopes(row.Scopes),
		Method: row.Method, Status: row.Status, CheckedAt: time.UnixMilli(row.CheckedAt),
	}, nil
}

func splitScopes(s string) []string {
	var out []string
	for p := range strings.SplitSeq(s, ",") {
		if p = strings.TrimSpace(p); p != "" {
			out = append(out, p)
		}
	}
	return out
}

// Token implements Tokens.
func (a *Auth) Token(ctx context.Context) (string, secrets.Secret, error) {
	a.mu.Lock()
	cached := a.token
	a.mu.Unlock()
	if cached != nil {
		return cached.accountID, cached.secret, nil
	}
	acc, err := a.Account(ctx)
	if err != nil {
		return "", secrets.Secret{}, err
	}
	if acc == nil {
		return "", secrets.Secret{}, core.E(core.CodeGitHubNotConnected, nil)
	}
	if acc.Status == "expired" {
		return "", secrets.Secret{}, core.E(core.CodeGitHubAuthExpired, nil)
	}
	s, err := a.store.Get(ctx, secretRef(acc.ID))
	if err != nil {
		if core.CodeOf(err) == core.CodeSecretNotFound {
			return "", secrets.Secret{}, core.E(core.CodeGitHubAuthExpired, nil)
		}
		return "", secrets.Secret{}, err
	}
	a.mu.Lock()
	a.token = &cachedToken{accountID: acc.ID, secret: s}
	a.mu.Unlock()
	return acc.ID, s, nil
}

// Expired implements Tokens: the account is marked expired.
func (a *Auth) Expired(ctx context.Context) {
	acc, err := a.Account(ctx)
	if err != nil || acc == nil || acc.Status == "expired" {
		return
	}
	a.mu.Lock()
	a.token = nil
	a.mu.Unlock()
	if err := a.db.Tx(ctx, func(q *sqlc.Queries) error {
		return q.SetGitHubAccountStatus(ctx, sqlc.SetGitHubAccountStatusParams{Status: "expired", CheckedAt: a.clock.Now().UnixMilli(), ID: acc.ID})
	}); err != nil {
		a.logger.Warn("account not marked expired", slog.Any("error", err))
	}
	a.bus.Publish(context.WithoutCancel(ctx), EventAccountChanged, AccountChanged{Connected: true, Status: "expired"})
}

func secretRef(accountID string) string { return "github:" + accountID }

// maxToken bounds a token entered by the user.
const maxToken = 512

// LoginWithToken connects with a personal access token, after GitHub
// accepted it (GET /user).
func (a *Auth) LoginWithToken(ctx context.Context, token string) (Account, error) {
	token = strings.TrimSpace(token)
	if token == "" || len(token) > maxToken || strings.ContainsAny(token, " \t\r\n") {
		return Account{}, core.E(core.CodeGitHubTokenInvalid, nil)
	}
	return a.complete(ctx, secrets.New(token), "pat")
}

// complete validates a token, stores it in the vault and records the
// account, replacing any previous one.
func (a *Auth) complete(ctx context.Context, token secrets.Secret, method string) (Account, error) {
	user, scopes, err := a.api.user(ctx, token)
	if err != nil {
		if code := core.CodeOf(err); code == core.CodeGitHubAuthExpired || code == core.CodeGitHubForbidden {
			return Account{}, core.E(core.CodeGitHubTokenInvalid, nil)
		}
		return Account{}, err
	}
	id := strconv.FormatInt(user.ID, 10)
	previous, err := a.Account(ctx)
	if err != nil {
		return Account{}, err
	}
	if err := a.store.Set(ctx, secretRef(id), token); err != nil {
		return Account{}, err
	}
	if previous != nil && previous.ID != id {
		if err := a.forget(ctx, previous.ID); err != nil {
			return Account{}, err
		}
	}
	now := a.clock.Now().UnixMilli()
	err = a.db.Tx(ctx, func(q *sqlc.Queries) error {
		return q.UpsertGitHubAccount(ctx, sqlc.UpsertGitHubAccountParams{
			ID: id, Login: user.Login, Name: user.Name, AvatarUrl: user.AvatarURL, Scopes: strings.Join(scopes, ","),
			Method: method, SecretRef: secretRef(id), CreatedAt: now, CheckedAt: now,
		})
	})
	if err != nil {
		return Account{}, db.Err(err)
	}
	a.mu.Lock()
	a.token = &cachedToken{accountID: id, secret: token}
	a.mu.Unlock()
	a.bus.Publish(ctx, EventAccountChanged, AccountChanged{Connected: true, Status: "connected"})
	acc, err := a.Account(ctx)
	if err != nil || acc == nil {
		return Account{}, err
	}
	return *acc, nil
}

// RefreshAccount reads the profile again (GET /user).
func (a *Auth) RefreshAccount(ctx context.Context) (*Account, error) {
	acc, err := a.Account(ctx)
	if err != nil || acc == nil {
		return acc, err
	}
	var user User
	meta, err := a.api.Get(ctx, PriorityBackground, "/user", 0, true, &user)
	if err != nil {
		return acc, err
	}
	scopes := acc.Scopes
	if meta.Scopes != nil {
		scopes = meta.Scopes
	}
	if err := a.db.Tx(ctx, func(q *sqlc.Queries) error {
		return q.UpdateGitHubAccountProfile(ctx, sqlc.UpdateGitHubAccountProfileParams{
			Login: user.Login, Name: user.Name, AvatarUrl: user.AvatarURL, Scopes: strings.Join(scopes, ","),
			CheckedAt: a.clock.Now().UnixMilli(), ID: acc.ID,
		})
	}); err != nil {
		return acc, db.Err(err)
	}
	return a.Account(ctx)
}

// Logout removes the token from the vault, the account and every cached
// response. GitHub keeps the authorisation: the user revokes it on the
// site (an application cannot revoke its own OAuth token without a client
// secret).
func (a *Auth) Logout(ctx context.Context) error {
	acc, err := a.Account(ctx)
	if err != nil {
		return err
	}
	if acc != nil {
		if err := a.forget(ctx, acc.ID); err != nil {
			return err
		}
	}
	err = a.db.Tx(ctx, func(q *sqlc.Queries) error {
		if err := q.DeleteGitHubAccounts(ctx); err != nil {
			return err
		}
		if err := q.ClearGitHubCache(ctx); err != nil {
			return err
		}
		return q.ClearGitHubRepositories(ctx)
	})
	if err != nil {
		return db.Err(err)
	}
	a.mu.Lock()
	a.token = nil
	a.mu.Unlock()
	a.bus.Publish(ctx, EventAccountChanged, AccountChanged{Connected: false})
	return nil
}

func (a *Auth) forget(ctx context.Context, accountID string) error {
	err := a.store.Delete(ctx, secretRef(accountID))
	if err != nil && core.CodeOf(err) != core.CodeSecretNotFound {
		return err
	}
	return nil
}

// Device flow ----------------------------------------------------------------

// Device is what the user needs to approve the connection.
type Device struct {
	ID              string // the session, never the device code
	UserCode        string
	VerificationURI string
	ExpiresAt       time.Time
	Interval        time.Duration
}

type deviceSession struct {
	code     string
	interval time.Duration
	expires  time.Time
	cancel   chan struct{}
}

// ValidScopes keeps the scopes NEXORA may ask for, base scopes first.
func ValidScopes(extra []string) ([]string, error) {
	out := append([]string{}, BaseScopes...)
	for _, s := range extra {
		if !slices.Contains(ExtraScopes, s) {
			return nil, core.E(core.CodeInvalidArgument, nil, "field", "scopes")
		}
		if !slices.Contains(out, s) {
			out = append(out, s)
		}
	}
	return out, nil
}

// DeviceStart asks GitHub for a user code (POST /login/device/code).
func (a *Auth) DeviceStart(ctx context.Context, extra []string) (Device, error) {
	if a.clientID == "" {
		return Device{}, core.E(core.CodeGitHubDeviceFlowUnavailable, nil)
	}
	scopes, err := ValidScopes(extra)
	if err != nil {
		return Device{}, err
	}
	var res struct {
		DeviceCode      string `json:"device_code"`
		UserCode        string `json:"user_code"`
		VerificationURI string `json:"verification_uri"`
		ExpiresIn       int    `json:"expires_in"`
		Interval        int    `json:"interval"`
	}
	if err := a.form(ctx, "/login/device/code", url.Values{"client_id": {a.clientID}, "scope": {strings.Join(scopes, " ")}}, &res); err != nil {
		return Device{}, err
	}
	if res.DeviceCode == "" || res.UserCode == "" || !strings.HasPrefix(res.VerificationURI, "https://github.com/") {
		return Device{}, core.E(core.CodeGitHubUnavailable, errors.New("unexpected device code answer"))
	}
	d := Device{
		ID: core.NewID().String(), UserCode: res.UserCode, VerificationURI: res.VerificationURI,
		ExpiresAt: a.clock.Now().Add(time.Duration(res.ExpiresIn) * time.Second), Interval: time.Duration(max(res.Interval, 5)) * time.Second,
	}
	a.mu.Lock()
	a.devices[d.ID] = &deviceSession{code: res.DeviceCode, interval: d.Interval, expires: d.ExpiresAt, cancel: make(chan struct{})}
	a.mu.Unlock()
	return d, nil
}

// DeviceWait polls GitHub until the user approves, refuses, or the code
// expires, then connects the account.
func (a *Auth) DeviceWait(ctx context.Context, id string) (Account, error) {
	a.mu.Lock()
	s := a.devices[id]
	a.mu.Unlock()
	if s == nil {
		return Account{}, core.E(core.CodeNotFound, nil)
	}
	defer func() {
		a.mu.Lock()
		delete(a.devices, id)
		a.mu.Unlock()
	}()
	interval := s.interval
	for {
		select {
		case <-time.After(interval):
		case <-s.cancel:
			return Account{}, core.E(core.CodeCancelled, nil)
		case <-ctx.Done():
			return Account{}, core.AsAppError(context.Cause(ctx))
		}
		if a.clock.Now().After(s.expires) {
			return Account{}, core.E(core.CodeGitHubDeviceExpired, nil)
		}
		var res struct {
			AccessToken string `json:"access_token"`
			Error       string `json:"error"`
			Interval    int    `json:"interval"`
		}
		err := a.form(ctx, "/login/oauth/access_token", url.Values{
			"client_id": {a.clientID}, "device_code": {s.code}, "grant_type": {"urn:ietf:params:oauth:grant-type:device_code"},
		}, &res)
		if err != nil {
			if core.CodeOf(err) == core.CodeGitHubOffline {
				continue // try again at the next interval
			}
			return Account{}, err
		}
		switch res.Error {
		case "":
			if res.AccessToken == "" {
				return Account{}, core.E(core.CodeGitHubUnavailable, errors.New("no token"))
			}
			return a.complete(ctx, secrets.New(res.AccessToken), "device")
		case "authorization_pending":
		case "slow_down":
			interval = time.Duration(max(res.Interval, int(interval/time.Second)+5)) * time.Second
		case "expired_token":
			return Account{}, core.E(core.CodeGitHubDeviceExpired, nil)
		case "access_denied":
			return Account{}, core.E(core.CodeGitHubDeviceDenied, nil)
		default:
			return Account{}, core.E(core.CodeGitHubUnavailable, errors.New("device flow error"))
		}
	}
}

// DeviceCancel stops waiting for an approval.
func (a *Auth) DeviceCancel(id string) {
	a.mu.Lock()
	defer a.mu.Unlock()
	if s := a.devices[id]; s != nil {
		select {
		case <-s.cancel:
		default:
			close(s.cancel)
		}
	}
}

// form posts a form to the OAuth endpoints and decodes the JSON answer.
func (a *Auth) form(ctx context.Context, path string, values url.Values, out any) error {
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, a.oauthURL+path, strings.NewReader(values.Encode()))
	if err != nil {
		return core.E(core.CodeInternal, err)
	}
	req.Header.Set("Accept", "application/json")
	req.Header.Set("Content-Type", "application/x-www-form-urlencoded")
	req.Header.Set("User-Agent", "Nexora/"+core.Version)
	res, err := a.http.Do(req)
	if err != nil {
		if ctx.Err() != nil {
			return core.AsAppError(context.Cause(ctx))
		}
		return core.E(core.CodeGitHubOffline, redactErr(err))
	}
	defer func() { _ = res.Body.Close() }()
	data, err := io.ReadAll(io.LimitReader(res.Body, 1<<20))
	if err != nil {
		return core.E(core.CodeGitHubOffline, redactErr(err))
	}
	if res.StatusCode >= 500 {
		return core.E(core.CodeGitHubUnavailable, nil)
	}
	if err := json.Unmarshal(data, out); err != nil {
		return core.E(core.CodeGitHubUnavailable, errors.New("invalid answer"))
	}
	return nil
}

// user reads the account of a token that is not stored yet.
func (c *Client) user(ctx context.Context, token secrets.Secret) (User, []string, error) {
	ctx = context.WithValue(ctx, validatingKey{}, true)
	res, data, err := c.send(ctx, PriorityUser, http.MethodGet, "/user", nil, http.Header{}, token, true) //nolint:bodyclose // once reads and closes the body
	if err != nil {
		return User{}, nil, err
	}
	var u User
	if err := json.Unmarshal(data, &u); err != nil || u.ID == 0 {
		return User{}, nil, core.E(core.CodeGitHubUnavailable, errors.New("invalid user"))
	}
	return u, scopes(res.Header), nil
}
