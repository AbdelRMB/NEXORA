package core

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"slices"
)

// ErrorCode is a stable, machine-readable error identifier. The frontend
// translates it with the "common:errors.<CODE>" key: the backend never sends
// user-facing text. Codes are listed in Documentation.md and never renamed.
type ErrorCode string

// General codes.
const (
	CodeInternal            ErrorCode = "INTERNAL"
	CodeInvalidArgument     ErrorCode = "INVALID_ARGUMENT"
	CodeNotFound            ErrorCode = "NOT_FOUND"
	CodeConflict            ErrorCode = "CONFLICT"
	CodeCancelled           ErrorCode = "CANCELLED"
	CodeTimeout             ErrorCode = "TIMEOUT"
	CodePermissionDenied    ErrorCode = "PERMISSION_DENIED"
	CodeUnsupportedPlatform ErrorCode = "UNSUPPORTED_PLATFORM"
)

// Path codes.
const (
	CodePathInvalid      ErrorCode = "PATH_INVALID"
	CodePathOutsideRoot  ErrorCode = "PATH_OUTSIDE_ROOT"
	CodePathNotFound     ErrorCode = "PATH_NOT_FOUND"
	CodePathAccessDenied ErrorCode = "PATH_ACCESS_DENIED"
	CodePathTooLong      ErrorCode = "PATH_TOO_LONG"
)

// Database codes.
const (
	CodeDBUnavailable     ErrorCode = "DB_UNAVAILABLE"
	CodeDBMigrationFailed ErrorCode = "DB_MIGRATION_FAILED"
	CodeDBNewerThanApp    ErrorCode = "DB_NEWER_THAN_APP"
	CodeDBCorrupted       ErrorCode = "DB_CORRUPTED"
	CodeDBBusy            ErrorCode = "DB_BUSY"
	CodeDBBackupFailed    ErrorCode = "DB_BACKUP_FAILED"
)

// Process codes.
const (
	CodeProcessNotFound       ErrorCode = "PROCESS_NOT_FOUND"
	CodeProcessFailed         ErrorCode = "PROCESS_FAILED"
	CodeProcessTimeout        ErrorCode = "PROCESS_TIMEOUT"
	CodeProcessOutputTooLarge ErrorCode = "PROCESS_OUTPUT_TOO_LARGE"
)

// Secret store codes.
const (
	CodeSecretStoreUnavailable ErrorCode = "SECRET_STORE_UNAVAILABLE"
	CodeSecretNotFound         ErrorCode = "SECRET_NOT_FOUND"
	CodeSecretTooLarge         ErrorCode = "SECRET_TOO_LARGE"
)

// Background job codes.
const (
	CodeJobAlreadyRunning ErrorCode = "JOB_ALREADY_RUNNING"
)

// Project discovery codes.
const (
	CodeDiscoveryAlreadyRunning ErrorCode = "DISCOVERY_ALREADY_RUNNING"
	// CodeDiscoveryNoRoots: nothing to scan (no volume or folder selected).
	CodeDiscoveryNoRoots ErrorCode = "DISCOVERY_NO_ROOTS"
	// CodeProjectDeleteRefused: the folder cannot be deleted from the disk
	// (parameter "reason": volumeRoot, protectedFolder, notRepository, link).
	CodeProjectDeleteRefused ErrorCode = "PROJECT_DELETE_REFUSED"
	CodeTagNameTaken         ErrorCode = "TAG_NAME_TAKEN"
	CodeEditorNotFound       ErrorCode = "EDITOR_NOT_FOUND"
	// CodeTrashFailed: the system could not move the folder to the recycle bin.
	CodeTrashFailed ErrorCode = "TRASH_FAILED"
)

// Git codes. Git errors are recognised from the exit code and the standard
// error output of git (run with LC_ALL=C).
const (
	// CodeGitNotInstalled: git was not found (parameter "minimum").
	CodeGitNotInstalled ErrorCode = "GIT_NOT_INSTALLED"
	// CodeGitVersionUnsupported: git is older than the minimum version
	// (parameters "version" and "minimum").
	CodeGitVersionUnsupported ErrorCode = "GIT_VERSION_UNSUPPORTED"
	CodeGitNotARepo           ErrorCode = "GIT_NOT_A_REPO"
	// CodeGitDubiousOwnership: the folder belongs to another user and git
	// refuses it until it is listed in safe.directory.
	CodeGitDubiousOwnership ErrorCode = "GIT_DUBIOUS_OWNERSHIP"
	// CodeGitLocked: another program holds a lock of the repository
	// (index.lock).
	CodeGitLocked         ErrorCode = "GIT_LOCKED"
	CodeGitConflict       ErrorCode = "GIT_CONFLICT"
	CodeGitAuthRequired   ErrorCode = "GIT_AUTH_REQUIRED"
	CodeGitNonFastForward ErrorCode = "GIT_NON_FAST_FORWARD"
	CodeGitNetwork        ErrorCode = "GIT_NETWORK"
	// CodeGitRefInvalid: a branch or reference name is refused before git
	// runs (parameter "ref").
	CodeGitRefInvalid ErrorCode = "GIT_REF_INVALID"
	// CodeGitFailed: git failed for another reason (parameter "output":
	// what git and the hooks printed, credentials of URLs removed).
	CodeGitFailed ErrorCode = "GIT_FAILED"
	// CodeGitDirty: local changes prevent the operation (checkout, pull).
	CodeGitDirty ErrorCode = "GIT_DIRTY"
	// CodeGitNothingToCommit: no staged change.
	CodeGitNothingToCommit ErrorCode = "GIT_NOTHING_TO_COMMIT"
	// CodeGitIdentityMissing: user.name or user.email is not configured.
	CodeGitIdentityMissing ErrorCode = "GIT_IDENTITY_MISSING"
	// CodeGitNoUpstream: the branch has no upstream branch.
	CodeGitNoUpstream ErrorCode = "GIT_NO_UPSTREAM"
	// CodeGitDiverged: the branch and its upstream both have new commits and
	// a fast-forward pull is not possible.
	CodeGitDiverged ErrorCode = "GIT_DIVERGED"
	// CodeGitBranchNotMerged: the branch has commits found nowhere else
	// (parameters "branch" and "commits").
	CodeGitBranchNotMerged ErrorCode = "GIT_BRANCH_NOT_MERGED"
	// CodeGitCommitPushed: the commit is already on a remote branch.
	CodeGitCommitPushed ErrorCode = "GIT_COMMIT_PUSHED"
	// CodeGitBranchExists: a branch of that name exists (parameter "branch").
	CodeGitBranchExists ErrorCode = "GIT_BRANCH_EXISTS"

	// GitHub.

	// CodeGitHubNotConnected: no GitHub account is connected.
	CodeGitHubNotConnected ErrorCode = "GITHUB_NOT_CONNECTED"
	// CodeGitHubOffline: GitHub cannot be reached (network, timeout).
	CodeGitHubOffline ErrorCode = "GITHUB_OFFLINE"
	// CodeGitHubAuthExpired: the token was revoked or expired.
	CodeGitHubAuthExpired ErrorCode = "GITHUB_AUTH_EXPIRED"
	// CodeGitHubForbidden: the token lacks a permission (parameter
	// "scopes": the scopes GitHub asks for, comma-separated).
	CodeGitHubForbidden ErrorCode = "GITHUB_FORBIDDEN"
	// CodeGitHubOrgRestricted: an organisation restricts the access of
	// OAuth applications (parameter "org").
	CodeGitHubOrgRestricted ErrorCode = "GITHUB_ORG_RESTRICTED"
	// CodeGitHubNotFound: deleted, or private without access.
	CodeGitHubNotFound ErrorCode = "GITHUB_NOT_FOUND"
	// CodeGitHubValidation: GitHub refused the request (parameter
	// "message": GitHub's explanation, shown as received).
	CodeGitHubValidation ErrorCode = "GITHUB_VALIDATION"
	// CodeGitHubRateLimited: the API quota is used up (parameter "reset":
	// milliseconds since the epoch).
	CodeGitHubRateLimited ErrorCode = "GITHUB_RATE_LIMITED"
	// CodeGitHubUnavailable: GitHub answered with a server error.
	CodeGitHubUnavailable ErrorCode = "GITHUB_UNAVAILABLE"
	// CodeGitHubTokenInvalid: the token entered is refused by GitHub.
	CodeGitHubTokenInvalid ErrorCode = "GITHUB_TOKEN_INVALID" //nolint:gosec // an error code, not a credential
	// CodeGitHubDeviceFlowUnavailable: this build has no OAuth client ID.
	CodeGitHubDeviceFlowUnavailable ErrorCode = "GITHUB_DEVICE_FLOW_UNAVAILABLE"
	// CodeGitHubDeviceExpired: the device code expired before approval.
	CodeGitHubDeviceExpired ErrorCode = "GITHUB_DEVICE_EXPIRED"
	// CodeGitHubDeviceDenied: the user refused the authorisation.
	CodeGitHubDeviceDenied ErrorCode = "GITHUB_DEVICE_DENIED"

	// Terminal.

	// CodeTerminalLimitReached: too many terminals are open (parameter
	// "limit").
	CodeTerminalLimitReached ErrorCode = "TERMINAL_LIMIT_REACHED"
	// CodeTerminalConsentRequired: a command runs only once the user saw it
	// and approved it.
	CodeTerminalConsentRequired ErrorCode = "TERMINAL_CONSENT_REQUIRED"
)

// Codes lists every defined code. The frontend must translate each of them
// (checked by a test).
var Codes = []ErrorCode{
	CodeInternal, CodeInvalidArgument, CodeNotFound, CodeConflict, CodeCancelled,
	CodeTimeout, CodePermissionDenied, CodeUnsupportedPlatform,
	CodePathInvalid, CodePathOutsideRoot, CodePathNotFound, CodePathAccessDenied, CodePathTooLong,
	CodeDBUnavailable, CodeDBMigrationFailed, CodeDBNewerThanApp, CodeDBCorrupted, CodeDBBusy,
	CodeDBBackupFailed,
	CodeProcessNotFound, CodeProcessFailed, CodeProcessTimeout, CodeProcessOutputTooLarge,
	CodeSecretStoreUnavailable, CodeSecretNotFound, CodeSecretTooLarge,
	CodeJobAlreadyRunning,
	CodeDiscoveryAlreadyRunning, CodeDiscoveryNoRoots, CodeProjectDeleteRefused, CodeTrashFailed, CodeTagNameTaken, CodeEditorNotFound,
	CodeGitNotInstalled, CodeGitVersionUnsupported, CodeGitNotARepo, CodeGitDubiousOwnership, CodeGitLocked,
	CodeGitConflict, CodeGitAuthRequired, CodeGitNonFastForward, CodeGitNetwork, CodeGitRefInvalid,
	CodeGitFailed, CodeGitDirty, CodeGitNothingToCommit, CodeGitIdentityMissing, CodeGitNoUpstream,
	CodeGitDiverged, CodeGitBranchNotMerged, CodeGitBranchExists, CodeGitCommitPushed,
	CodeGitHubNotConnected, CodeGitHubOffline, CodeGitHubAuthExpired, CodeGitHubForbidden, CodeGitHubOrgRestricted,
	CodeGitHubNotFound, CodeGitHubValidation, CodeGitHubRateLimited, CodeGitHubUnavailable, CodeGitHubTokenInvalid,
	CodeGitHubDeviceFlowUnavailable, CodeGitHubDeviceExpired, CodeGitHubDeviceDenied,
	CodeTerminalLimitReached, CodeTerminalConsentRequired,
}

var retryableCodes = []ErrorCode{CodeTimeout, CodeDBBusy, CodeProcessTimeout, CodeGitHubOffline, CodeGitHubUnavailable}

// AppError is the error type every package returns across its boundary.
//
// Params carries the values the translated message may interpolate. They are
// sent to the frontend: never put a secret or file content in them. The
// wrapped cause is only logged.
type AppError struct {
	Code      ErrorCode
	Params    map[string]string
	Retryable bool
	cause     error
}

// E builds an AppError. params is a flat list of key/value pairs.
func E(code ErrorCode, cause error, params ...string) *AppError {
	e := &AppError{
		Code:      code,
		Retryable: slices.Contains(retryableCodes, code),
		cause:     cause,
	}
	if len(params) > 0 {
		e.Params = make(map[string]string, len(params)/2)
		for i := 0; i+1 < len(params); i += 2 {
			e.Params[params[i]] = params[i+1]
		}
	}
	return e
}

// Error describes the error for logs. It may include the cause, which can
// contain technical details: it is never sent to the frontend.
func (e *AppError) Error() string {
	if e.cause != nil {
		return fmt.Sprintf("%s: %v", e.Code, e.cause)
	}
	return string(e.Code)
}

// Unwrap returns the underlying cause.
func (e *AppError) Unwrap() error { return e.cause }

// MarshalJSON sends only the code, the params and the retry hint.
func (e *AppError) MarshalJSON() ([]byte, error) {
	params := e.Params
	if params == nil {
		params = map[string]string{}
	}
	return json.Marshal(struct {
		Code      ErrorCode         `json:"code"`
		Params    map[string]string `json:"params"`
		Retryable bool              `json:"retryable"`
	}{e.Code, params, e.Retryable})
}

// LogValue groups the error fields in structured logs.
func (e *AppError) LogValue() slog.Value {
	attrs := []slog.Attr{slog.String("code", string(e.Code))}
	if e.cause != nil {
		attrs = append(attrs, slog.String("cause", e.cause.Error()))
	}
	return slog.GroupValue(attrs...)
}

// CodeOf returns the code of err: the AppError code if there is one,
// CANCELLED or TIMEOUT for context errors, INTERNAL otherwise.
func CodeOf(err error) ErrorCode {
	if err == nil {
		return ""
	}
	return AsAppError(err).Code
}

// AsAppError returns err as an AppError. Untyped errors become INTERNAL so
// that their raw message never reaches the frontend.
func AsAppError(err error) *AppError {
	if appErr, ok := errors.AsType[*AppError](err); ok {
		return appErr
	}
	switch {
	case errors.Is(err, context.Canceled):
		return E(CodeCancelled, err)
	case errors.Is(err, context.DeadlineExceeded):
		return E(CodeTimeout, err)
	default:
		return E(CodeInternal, err)
	}
}
