package github

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log/slog"
	"math/rand/v2"
	"net"
	"net/http"
	"net/url"
	"regexp"
	"strconv"
	"strings"
	"sync"
	"time"

	"golang.org/x/sync/singleflight"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
	"github.com/AbdelRMB/NEXORA/internal/secrets"
)

// API constants.
const (
	DefaultAPIURL = "https://api.github.com"
	apiVersion    = "2022-11-28"
	// maxBody bounds a response body.
	maxBody = 16 << 20
	// requestTimeout bounds one request.
	requestTimeout = 30 * time.Second
	// maxRetries of a failed read (network error, server error).
	maxRetries = 3
	// offlineAfter consecutive network failures switch to offline mode.
	offlineAfter = 3
)

// Priority orders the requests waiting for a slot.
type Priority int

// Priorities, most urgent first.
const (
	PriorityUser       Priority = iota // an action of the user
	PriorityView                       // the view shown
	PriorityPage                       // the global page
	PriorityBackground                 // periodic refreshes
)

// Events.
const (
	// EventRateLimited: the quota is low or used up. Payload: RateLimit.
	EventRateLimited core.EventName = "github.rateLimited"
	// EventConnectionChanged: GitHub became reachable or unreachable.
	// Payload: ConnectionChanged.
	EventConnectionChanged core.EventName = "github.connectionChanged"
)

// RateLimit is the state of the core API quota.
type RateLimit struct {
	Limit     int   `json:"limit"`
	Remaining int   `json:"remaining"`
	Reset     int64 `json:"reset"` // milliseconds since the epoch
	// PausedUntil is set after a secondary limit (milliseconds, 0: none).
	PausedUntil int64 `json:"pausedUntil"`
}

// ConnectionChanged is the payload of EventConnectionChanged.
type ConnectionChanged struct {
	Online bool `json:"online"`
}

// Meta describes where a response came from.
type Meta struct {
	// FromCache: served from the cache, without a request or with a 304.
	FromCache bool
	// Stale: GitHub could not be reached; the cached copy is shown.
	Stale     bool
	FetchedAt time.Time
	// Scopes granted to the token (X-OAuth-Scopes), when sent.
	Scopes []string
	// Link is the pagination header.
	Link string
}

// Tokens gives the token of the connected account.
type Tokens interface {
	// Token returns the account ID and its token, or GITHUB_NOT_CONNECTED.
	Token(ctx context.Context) (string, secrets.Secret, error)
	// Expired is called when GitHub refuses the token.
	Expired(ctx context.Context)
}

// Client calls the REST API. GET responses are cached in the database with
// their ETag: a conditional request answered by 304 reuses the copy and
// costs no quota. Requests wait for one of 4 slots, the most urgent first;
// identical reads in flight are shared. It is safe for concurrent use.
type Client struct {
	base   string
	http   *http.Client
	db     *db.DB
	bus    *core.Bus
	clock  core.Clock
	tokens Tokens
	logger *slog.Logger

	slots  *prioritySlots
	writes chan struct{} // writes run one at a time
	group  singleflight.Group

	mu       sync.Mutex
	rate     RateLimit
	failures int
	offline  bool
}

// Config configures a Client.
type Config struct {
	BaseURL string // DefaultAPIURL when empty
	HTTP    *http.Client
	DB      *db.DB
	Bus     *core.Bus
	Clock   core.Clock
	Tokens  Tokens
	Logger  *slog.Logger
}

// NewClient returns a client.
func NewClient(cfg Config) *Client {
	base := cfg.BaseURL
	if base == "" {
		base = DefaultAPIURL
	}
	h := cfg.HTTP
	if h == nil {
		h = &http.Client{Timeout: requestTimeout}
	}
	return &Client{
		base: strings.TrimRight(base, "/"), http: h, db: cfg.DB, bus: cfg.Bus, clock: cfg.Clock, tokens: cfg.Tokens,
		logger: core.ModuleLogger(cfg.Logger, "github"), slots: newPrioritySlots(4), writes: make(chan struct{}, 1),
	}
}

// Rate returns the last known quota.
func (c *Client) Rate() RateLimit {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.rate
}

// Online reports whether GitHub was reachable at the last request.
func (c *Client) Online() bool {
	c.mu.Lock()
	defer c.mu.Unlock()
	return !c.offline
}

// TTLs of the cached resources.
const (
	TTLRepository = time.Hour
	TTLBranch     = 2 * time.Minute
	TTLList       = 5 * time.Minute
	TTLUser       = 6 * time.Hour
)

// Get reads a resource into out, from the cache while it is fresh, then
// with a conditional request. When GitHub cannot be reached, a cached copy
// is returned with Meta.Stale.
func (c *Client) Get(ctx context.Context, p Priority, path string, ttl time.Duration, force bool, out any) (Meta, error) {
	accountID, token, err := c.tokens.Token(ctx)
	if err != nil {
		return Meta{}, err
	}
	key := accountID + " GET " + path
	v, err, _ := c.group.Do(key, func() (any, error) {
		return c.get(ctx, p, key, path, ttl, force, token)
	})
	if err != nil {
		return Meta{}, err
	}
	r := v.(cachedResponse) //nolint:forcetypeassert // only cachedResponse is stored
	if out != nil {
		if err := json.Unmarshal(r.body, out); err != nil {
			return Meta{}, core.E(core.CodeGitHubUnavailable, fmt.Errorf("decode %s: %w", path, err))
		}
	}
	return r.meta, nil
}

type cachedResponse struct {
	body []byte
	meta Meta
}

func (c *Client) get(ctx context.Context, p Priority, key, path string, ttl time.Duration, force bool, token secrets.Secret) (cachedResponse, error) {
	now := c.clock.Now()
	cached, cacheErr := c.db.Read().GetGitHubCache(ctx, key)
	hasCache := cacheErr == nil
	if hasCache && !force && now.UnixMilli() < cached.ExpiresAt {
		return cachedResponse{body: cached.Body, meta: Meta{FromCache: true, FetchedAt: time.UnixMilli(cached.FetchedAt), Link: cached.Link}}, nil
	}
	headers := http.Header{}
	if hasCache && cached.Etag != "" {
		headers.Set("If-None-Match", cached.Etag)
	}
	res, body, err := c.send(ctx, p, http.MethodGet, path, nil, headers, token, true) //nolint:bodyclose // once reads and closes the body
	if err != nil {
		if hasCache && core.CodeOf(err) == core.CodeGitHubOffline {
			return cachedResponse{body: cached.Body, meta: Meta{FromCache: true, Stale: true, FetchedAt: time.UnixMilli(cached.FetchedAt), Link: cached.Link}}, nil
		}
		return cachedResponse{}, err
	}
	meta := Meta{FetchedAt: now, Scopes: scopes(res.Header)}
	expires := now.Add(ttl).UnixMilli()
	if res.StatusCode == http.StatusNotModified && hasCache {
		if err := c.db.Tx(ctx, func(q *sqlc.Queries) error {
			return q.TouchGitHubCache(ctx, sqlc.TouchGitHubCacheParams{FetchedAt: now.UnixMilli(), ExpiresAt: expires, Key: key})
		}); err != nil {
			c.logger.Debug("cache not refreshed", slog.Any("error", err))
		}
		meta.FromCache, meta.Link = true, cached.Link
		return cachedResponse{body: cached.Body, meta: meta}, nil
	}
	meta.Link = res.Header.Get("Link")
	if err := c.db.Tx(ctx, func(q *sqlc.Queries) error {
		return q.PutGitHubCache(ctx, sqlc.PutGitHubCacheParams{
			Key: key, Etag: res.Header.Get("ETag"), LastModified: res.Header.Get("Last-Modified"), Body: body,
			Link: meta.Link, FetchedAt: now.UnixMilli(), ExpiresAt: expires,
		})
	}); err != nil {
		c.logger.Debug("response not cached", slog.Any("error", err))
	}
	return cachedResponse{body: body, meta: meta}, nil
}

// MaxPages bounds a paged read.
const MaxPages = 10

var nextLink = regexp.MustCompile(`<([^>]+)>;\s*rel="next"`)

// GetPages reads up to maxPages pages of a list (per_page=100) and appends
// the items to out.
func GetPages[T any](ctx context.Context, c *Client, p Priority, path string, ttl time.Duration, force bool, maxPages int, out *[]T) (Meta, error) {
	if maxPages <= 0 || maxPages > MaxPages {
		maxPages = MaxPages
	}
	sep := "?"
	if strings.Contains(path, "?") {
		sep = "&"
	}
	next := path + sep + "per_page=100"
	var first Meta
	for page := 0; page < maxPages && next != ""; page++ {
		var items []T
		meta, err := c.Get(ctx, p, next, ttl, force, &items)
		if err != nil {
			return first, err
		}
		if page == 0 {
			first = meta
		}
		*out = append(*out, items...)
		next = ""
		if m := nextLink.FindStringSubmatch(meta.Link); m != nil {
			if u, err := url.Parse(m[1]); err == nil && strings.HasPrefix(m[1], c.base) {
				next = u.RequestURI()
			}
		}
	}
	return first, nil
}

// Do sends a write (POST, PATCH, PUT, DELETE) and decodes the answer into
// out. Writes are never retried and run one at a time.
func (c *Client) Do(ctx context.Context, method, path string, in, out any) error {
	_, token, err := c.tokens.Token(ctx)
	if err != nil {
		return err
	}
	select {
	case c.writes <- struct{}{}:
		defer func() { <-c.writes }()
	case <-ctx.Done():
		return core.AsAppError(context.Cause(ctx))
	}
	var body io.Reader
	if in != nil {
		data, err := json.Marshal(in)
		if err != nil {
			return core.E(core.CodeInternal, err)
		}
		body = bytes.NewReader(data)
	}
	_, data, err := c.send(ctx, PriorityUser, method, path, body, http.Header{}, token, false) //nolint:bodyclose // once reads and closes the body
	if err != nil {
		return err
	}
	if out != nil && len(data) > 0 {
		if err := json.Unmarshal(data, out); err != nil {
			return core.E(core.CodeGitHubUnavailable, err)
		}
	}
	return nil
}

// send performs one request with retries (reads only), under the slots
// and the rate limits.
func (c *Client) send(ctx context.Context, p Priority, method, path string, body io.Reader, headers http.Header, token secrets.Secret, read bool) (*http.Response, []byte, error) {
	if err := c.admit(ctx, p); err != nil {
		return nil, nil, err
	}
	release, err := c.slots.acquire(ctx, p)
	if err != nil {
		return nil, nil, err
	}
	defer release()
	var payload []byte
	if body != nil {
		payload, _ = io.ReadAll(body)
	}
	attempts := 1
	if read {
		attempts = maxRetries
	}
	var lastErr error
	for attempt := range attempts {
		if attempt > 0 {
			delay := time.Duration(200*(1<<attempt))*time.Millisecond + time.Duration(rand.IntN(200))*time.Millisecond //nolint:gosec // jitter
			select {
			case <-time.After(delay):
			case <-ctx.Done():
				return nil, nil, core.AsAppError(context.Cause(ctx))
			}
		}
		res, data, err := c.once(ctx, method, path, payload, headers, token)
		if err == nil {
			return res, data, nil
		}
		lastErr = err
		code := core.CodeOf(err)
		if code != core.CodeGitHubOffline && code != core.CodeGitHubUnavailable {
			break
		}
	}
	return nil, nil, lastErr
}

func (c *Client) once(ctx context.Context, method, path string, payload []byte, headers http.Header, token secrets.Secret) (*http.Response, []byte, error) {
	var body io.Reader
	if payload != nil {
		body = bytes.NewReader(payload)
	}
	req, err := http.NewRequestWithContext(ctx, method, c.base+path, body)
	if err != nil {
		return nil, nil, core.E(core.CodeInvalidArgument, err)
	}
	for k, v := range headers {
		req.Header[k] = v
	}
	req.Header.Set("Accept", "application/vnd.github+json")
	req.Header.Set("X-GitHub-Api-Version", apiVersion)
	req.Header.Set("User-Agent", "Nexora/"+core.Version)
	if payload != nil {
		req.Header.Set("Content-Type", "application/json")
	}
	if !token.IsZero() {
		req.Header.Set("Authorization", "Bearer "+token.Reveal())
	}
	res, err := c.http.Do(req)
	if err != nil {
		if ctx.Err() != nil {
			return nil, nil, core.AsAppError(context.Cause(ctx))
		}
		c.networkFailure(ctx)
		return nil, nil, core.E(core.CodeGitHubOffline, redactErr(err))
	}
	defer func() { _ = res.Body.Close() }()
	data, err := io.ReadAll(io.LimitReader(res.Body, maxBody))
	if err != nil {
		c.networkFailure(ctx)
		return nil, nil, core.E(core.CodeGitHubOffline, redactErr(err))
	}
	c.networkSuccess(ctx)
	c.readRate(ctx, res)
	if res.StatusCode == http.StatusNotModified || (res.StatusCode >= 200 && res.StatusCode < 300) {
		return res, data, nil
	}
	return nil, nil, c.statusError(ctx, res, data)
}

// redactErr keeps only the kind of a network error: URLs may carry data.
func redactErr(err error) error {
	var nerr net.Error
	if errors.As(err, &nerr) && nerr.Timeout() {
		return errors.New("timeout")
	}
	return errors.New("network error")
}

// validatingKey marks a request made with a token not stored yet: a 401
// says nothing about the connected account.
type validatingKey struct{}

type apiError struct {
	Message string `json:"message"`
	Errors  []struct {
		Message string `json:"message"`
		Field   string `json:"field"`
		Code    string `json:"code"`
	} `json:"errors"`
}

// orgRestricted matches the message of an organisation that restricts the
// OAuth applications.
var orgRestricted = regexp.MustCompile(`(?i)organization has enabled OAuth App access restrictions|` +
	`the ` + "`" + `([^` + "`" + `]+)` + "`" + ` organization has enabled`)

func (c *Client) statusError(ctx context.Context, res *http.Response, data []byte) error {
	var e apiError
	_ = json.Unmarshal(data, &e)
	msg := e.Message
	for _, sub := range e.Errors {
		if sub.Message != "" {
			msg += " — " + sub.Message
		}
	}
	if len(msg) > 500 {
		msg = msg[:500]
	}
	switch {
	case res.StatusCode == http.StatusUnauthorized:
		if ctx.Value(validatingKey{}) == nil {
			c.tokens.Expired(ctx)
		}
		return core.E(core.CodeGitHubAuthExpired, nil)
	case res.StatusCode == http.StatusTooManyRequests ||
		(res.StatusCode == http.StatusForbidden && (res.Header.Get("Retry-After") != "" ||
			res.Header.Get("X-RateLimit-Remaining") == "0" || strings.Contains(strings.ToLower(msg), "rate limit"))):
		reset := c.secondaryPause(ctx, res)
		return core.E(core.CodeGitHubRateLimited, nil, "reset", strconv.FormatInt(reset, 10))
	case res.StatusCode == http.StatusForbidden:
		if m := orgRestricted.FindStringSubmatch(msg); m != nil {
			return core.E(core.CodeGitHubOrgRestricted, nil, "org", m[1])
		}
		return core.E(core.CodeGitHubForbidden, nil, "scopes", res.Header.Get("X-Accepted-OAuth-Scopes"))
	case res.StatusCode == http.StatusNotFound:
		return core.E(core.CodeGitHubNotFound, nil)
	case res.StatusCode == http.StatusConflict || res.StatusCode == http.StatusUnprocessableEntity ||
		res.StatusCode == http.StatusBadRequest:
		return core.E(core.CodeGitHubValidation, nil, "message", msg)
	default:
		return core.E(core.CodeGitHubUnavailable, fmt.Errorf("status %d", res.StatusCode))
	}
}

// lowQuota is the share of the quota under which background requests wait.
const lowQuota = 0.1

// admit applies the rate limits: background work waits for the reset when
// the quota is low; nothing is sent during a secondary pause, except that
// user actions report it at once.
func (c *Client) admit(ctx context.Context, p Priority) error {
	c.mu.Lock()
	rate, offline := c.rate, c.offline
	c.mu.Unlock()
	now := c.clock.Now().UnixMilli()
	if offline && p == PriorityBackground {
		return core.E(core.CodeGitHubOffline, nil)
	}
	if rate.PausedUntil > now {
		return core.E(core.CodeGitHubRateLimited, nil, "reset", strconv.FormatInt(rate.PausedUntil, 10))
	}
	if rate.Limit > 0 && rate.Reset > now && float64(rate.Remaining) < lowQuota*float64(rate.Limit) {
		if p >= PriorityPage || rate.Remaining == 0 {
			return core.E(core.CodeGitHubRateLimited, nil, "reset", strconv.FormatInt(rate.Reset, 10))
		}
	}
	return ctx.Err()
}

func (c *Client) readRate(ctx context.Context, res *http.Response) {
	if res.Header.Get("X-RateLimit-Resource") != "" && res.Header.Get("X-RateLimit-Resource") != "core" {
		return
	}
	limit, err1 := strconv.Atoi(res.Header.Get("X-RateLimit-Limit"))
	remaining, err2 := strconv.Atoi(res.Header.Get("X-RateLimit-Remaining"))
	reset, err3 := strconv.ParseInt(res.Header.Get("X-RateLimit-Reset"), 10, 64)
	if err1 != nil || err2 != nil || err3 != nil {
		return
	}
	c.mu.Lock()
	wasLow := c.rate.Limit > 0 && float64(c.rate.Remaining) < lowQuota*float64(c.rate.Limit)
	c.rate.Limit, c.rate.Remaining, c.rate.Reset = limit, remaining, reset*1000
	low := float64(remaining) < lowQuota*float64(limit)
	rate := c.rate
	c.mu.Unlock()
	if low && !wasLow && c.bus != nil {
		c.bus.Publish(ctx, EventRateLimited, rate)
	}
}

// secondaryPause records a secondary limit and returns its end.
func (c *Client) secondaryPause(ctx context.Context, res *http.Response) int64 {
	wait := time.Minute
	if s, err := strconv.Atoi(res.Header.Get("Retry-After")); err == nil && s > 0 {
		wait = time.Duration(s) * time.Second
	} else if reset, err := strconv.ParseInt(res.Header.Get("X-RateLimit-Reset"), 10, 64); err == nil {
		if d := time.Unix(reset, 0).Sub(c.clock.Now()); d > 0 {
			wait = d
		}
	}
	until := c.clock.Now().Add(wait).UnixMilli()
	c.mu.Lock()
	c.rate.PausedUntil = until
	rate := c.rate
	c.mu.Unlock()
	if c.bus != nil {
		c.bus.Publish(ctx, EventRateLimited, rate)
	}
	return until
}

func (c *Client) networkFailure(ctx context.Context) {
	c.mu.Lock()
	c.failures++
	changed := c.failures >= offlineAfter && !c.offline
	if changed {
		c.offline = true
	}
	c.mu.Unlock()
	if changed && c.bus != nil {
		c.bus.Publish(context.WithoutCancel(ctx), EventConnectionChanged, ConnectionChanged{Online: false})
	}
}

func (c *Client) networkSuccess(ctx context.Context) {
	c.mu.Lock()
	changed := c.offline
	c.failures, c.offline = 0, false
	c.mu.Unlock()
	if changed && c.bus != nil {
		c.bus.Publish(context.WithoutCancel(ctx), EventConnectionChanged, ConnectionChanged{Online: true})
	}
}

// Probe checks whether GitHub is reachable again and refreshes the quota
// (GET /rate_limit costs nothing).
func (c *Client) Probe(ctx context.Context) error {
	_, token, err := c.tokens.Token(ctx)
	if err != nil {
		return err
	}
	_, _, err = c.once(ctx, http.MethodGet, "/rate_limit", nil, http.Header{}, token) //nolint:bodyclose // once reads and closes the body
	return err
}

// PurgeCache removes the cached responses expired for more than 30 days.
func (c *Client) PurgeCache(ctx context.Context) (int64, error) {
	var n int64
	err := c.db.Tx(ctx, func(q *sqlc.Queries) error {
		var err error
		n, err = q.PurgeGitHubCache(ctx, c.clock.Now().Add(-30*24*time.Hour).UnixMilli())
		return err
	})
	return n, db.Err(err)
}

func scopes(h http.Header) []string {
	raw := h.Get("X-OAuth-Scopes")
	if raw == "" {
		return nil
	}
	var out []string
	for s := range strings.SplitSeq(raw, ",") {
		if s = strings.TrimSpace(s); s != "" {
			out = append(out, s)
		}
	}
	return out
}
