//! Application errors with stable codes.
//!
//! The interface translates a code with the `errors.<CODE>` key: domains
//! never produce user-facing text. Codes are listed in `Documentation.md`
//! and are never renamed.

use std::collections::BTreeMap;
use std::fmt;

use serde::Serialize;
use serde::ser::SerializeStruct;

macro_rules! error_codes {
    ($( $(#[$doc:meta])* $variant:ident = $text:literal ),+ $(,)?) => {
        /// A stable, machine-readable error identifier.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum ErrorCode {
            $( $(#[$doc])* $variant, )+
        }

        impl ErrorCode {
            /// Every defined code. The interface must translate each of them.
            pub const ALL: &'static [ErrorCode] = &[ $( ErrorCode::$variant, )+ ];

            /// The stable text of the code, such as `NOT_FOUND`.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $( ErrorCode::$variant => $text, )+
                }
            }

            /// The code whose stable text is `text`.
            #[must_use]
            pub fn parse(text: &str) -> Option<ErrorCode> {
                match text {
                    $( $text => Some(ErrorCode::$variant), )+
                    _ => None,
                }
            }
        }
    };
}

error_codes! {
    // General.
    Internal = "INTERNAL",
    InvalidArgument = "INVALID_ARGUMENT",
    NotFound = "NOT_FOUND",
    Conflict = "CONFLICT",
    Cancelled = "CANCELLED",
    Timeout = "TIMEOUT",
    PermissionDenied = "PERMISSION_DENIED",
    UnsupportedPlatform = "UNSUPPORTED_PLATFORM",
    // Paths (parameter `path`).
    PathInvalid = "PATH_INVALID",
    PathOutsideRoot = "PATH_OUTSIDE_ROOT",
    PathNotFound = "PATH_NOT_FOUND",
    PathAccessDenied = "PATH_ACCESS_DENIED",
    PathTooLong = "PATH_TOO_LONG",
    /// Something of this name is already there.
    PathExists = "PATH_EXISTS",
    /// No room left to write.
    DiskFull = "DISK_FULL",
    // Database.
    DbUnavailable = "DB_UNAVAILABLE",
    DbMigrationFailed = "DB_MIGRATION_FAILED",
    /// Parameters `version` and `supported`.
    DbNewerThanApp = "DB_NEWER_THAN_APP",
    DbCorrupted = "DB_CORRUPTED",
    DbBusy = "DB_BUSY",
    DbBackupFailed = "DB_BACKUP_FAILED",
    // Processes (parameter `program`).
    ProcessNotFound = "PROCESS_NOT_FOUND",
    /// Parameter `exitCode`.
    ProcessFailed = "PROCESS_FAILED",
    ProcessTimeout = "PROCESS_TIMEOUT",
    ProcessOutputTooLarge = "PROCESS_OUTPUT_TOO_LARGE",
    // Secret store (parameter `ref`).
    SecretStoreUnavailable = "SECRET_STORE_UNAVAILABLE",
    SecretNotFound = "SECRET_NOT_FOUND",
    SecretTooLarge = "SECRET_TOO_LARGE",
    // Background jobs (parameter `kind`).
    JobAlreadyRunning = "JOB_ALREADY_RUNNING",
    // Project discovery and projects.
    DiscoveryAlreadyRunning = "DISCOVERY_ALREADY_RUNNING",
    /// Nothing to scan (no volume or folder selected).
    DiscoveryNoRoots = "DISCOVERY_NO_ROOTS",
    /// Parameter `reason`: `volumeRoot`, `protectedFolder`, `notRepository`, `link`.
    ProjectDeleteRefused = "PROJECT_DELETE_REFUSED",
    /// Parameters `reason` and `path`.
    ProjectMoveRefused = "PROJECT_MOVE_REFUSED",
    /// Parameter `path`: another program uses the folder.
    ProjectInUse = "PROJECT_IN_USE",
    TrashFailed = "TRASH_FAILED",
    /// Parameter `name`.
    TagNameTaken = "TAG_NAME_TAKEN",
    // Git.
    /// Parameter `minimum`.
    GitNotInstalled = "GIT_NOT_INSTALLED",
    /// Parameters `version` and `minimum`.
    GitVersionUnsupported = "GIT_VERSION_UNSUPPORTED",
    GitNotARepo = "GIT_NOT_A_REPO",
    GitDubiousOwnership = "GIT_DUBIOUS_OWNERSHIP",
    GitUnsafeConfig = "GIT_UNSAFE_CONFIG",
    GitLocked = "GIT_LOCKED",
    GitConflict = "GIT_CONFLICT",
    GitAuthRequired = "GIT_AUTH_REQUIRED",
    GitNonFastForward = "GIT_NON_FAST_FORWARD",
    GitNetwork = "GIT_NETWORK",
    /// The remote repository was deleted, renamed, or is hidden from this
    /// account.
    GitRemoteNotFound = "GIT_REMOTE_NOT_FOUND",
    /// Parameter `ref`.
    GitRefInvalid = "GIT_REF_INVALID",
    /// Parameter `output` (credentials of URLs removed).
    GitFailed = "GIT_FAILED",
    GitDirty = "GIT_DIRTY",
    GitNothingToCommit = "GIT_NOTHING_TO_COMMIT",
    GitIdentityMissing = "GIT_IDENTITY_MISSING",
    GitNoUpstream = "GIT_NO_UPSTREAM",
    GitDiverged = "GIT_DIVERGED",
    /// Parameters `branch` and `commits`.
    GitBranchNotMerged = "GIT_BRANCH_NOT_MERGED",
    /// Parameter `branch`.
    GitBranchExists = "GIT_BRANCH_EXISTS",
    GitCommitPushed = "GIT_COMMIT_PUSHED",
    // Registries of packages.
    RegistryUnavailable = "REGISTRY_UNAVAILABLE",
    // HTTP requests of the user.
    /// Parameter `name`.
    RequestVariableMissing = "REQUEST_VARIABLE_MISSING",
    /// A secret in clear. Parameter `header`.
    RequestSecret = "REQUEST_SECRET",
    DatabaseUnavailable = "DATABASE_UNAVAILABLE",
    DatabasePassword = "DATABASE_PASSWORD",
    DatabaseReadOnly = "DATABASE_READ_ONLY",
    DatabaseRefused = "DATABASE_REFUSED",
    // GitLab and Bitbucket.
    ForgeUnavailable = "FORGE_UNAVAILABLE",
    /// The shared folder is not there, or cannot be written.
    SyncFolder = "SYNC_FOLDER",
    /// The files of the shared folder are written with another key.
    SyncKey = "SYNC_KEY",
    /// Too much to share in one file.
    SyncTooLarge = "SYNC_TOO_LARGE",
    /// It does not exist, or this account does not see it.
    ForgeNotFound = "FORGE_NOT_FOUND",
    ForgeForbidden = "FORGE_FORBIDDEN",
    /// Only told to those who have an account.
    ForgeAccountNeeded = "FORGE_ACCOUNT_NEEDED",
    /// To connect again.
    ForgeExpired = "FORGE_EXPIRED",
    ForgeLimited = "FORGE_LIMITED",
    /// The application of the user is not known there.
    ForgeAppRefused = "FORGE_APP_REFUSED",
    ForgeCodeExpired = "FORGE_CODE_EXPIRED",
    ForgeDenied = "FORGE_DENIED",
    /// No `kubectl` on this computer.
    KubernetesMissing = "KUBERNETES_MISSING",
    KubernetesUnavailable = "KUBERNETES_UNAVAILABLE",
    KubernetesForbidden = "KUBERNETES_FORBIDDEN",
    /// Parameter `message`.
    KubernetesRefused = "KUBERNETES_REFUSED",
    DockerUnavailable = "DOCKER_UNAVAILABLE",
    DockerForbidden = "DOCKER_FORBIDDEN",
    DockerRefused = "DOCKER_REFUSED",
    RequestUnreachable = "REQUEST_UNREACHABLE",
    RequestCertificate = "REQUEST_CERTIFICATE",
    RequestTimeout = "REQUEST_TIMEOUT",
    /// Not a description of an API, or too large.
    RequestDescriptionInvalid = "REQUEST_DESCRIPTION_INVALID",
    // GitHub.
    GitHubNotConnected = "GITHUB_NOT_CONNECTED",
    GitHubOffline = "GITHUB_OFFLINE",
    GitHubAuthExpired = "GITHUB_AUTH_EXPIRED",
    /// Parameter `scopes`.
    GitHubForbidden = "GITHUB_FORBIDDEN",
    /// Parameter `org`.
    GitHubOrgRestricted = "GITHUB_ORG_RESTRICTED",
    GitHubNotFound = "GITHUB_NOT_FOUND",
    /// Parameter `message` (GitHub's explanation).
    GitHubValidation = "GITHUB_VALIDATION",
    /// Parameter `reset` (milliseconds since the epoch).
    GitHubRateLimited = "GITHUB_RATE_LIMITED",
    GitHubUnavailable = "GITHUB_UNAVAILABLE",
    GitHubTokenInvalid = "GITHUB_TOKEN_INVALID",
    GitHubDeviceFlowUnavailable = "GITHUB_DEVICE_FLOW_UNAVAILABLE",
    GitHubDeviceExpired = "GITHUB_DEVICE_EXPIRED",
    GitHubDeviceDenied = "GITHUB_DEVICE_DENIED",
    // Terminal.
    /// Parameter `limit`.
    TerminalLimitReached = "TERMINAL_LIMIT_REACHED",
    TerminalConsentRequired = "TERMINAL_CONSENT_REQUIRED",
    // Extensions.
    /// Parameter `engine`: the versions of the extension API it asks for.
    PluginIncompatible = "PLUGIN_INCOMPATIBLE",
    /// Parameter `permission`.
    PluginPermissionDenied = "PLUGIN_PERMISSION_DENIED",
    /// It stopped on a defect.
    PluginFailed = "PLUGIN_FAILED",
    /// Parameter `reason`: the file of an extension is not accepted.
    PluginInvalid = "PLUGIN_INVALID",
    // Updates.
    /// The update server cannot be reached.
    UpdateUnavailable = "UPDATE_UNAVAILABLE",
    /// A manifest or a downloaded installer failed its checks (signature,
    /// size, fingerprint): nothing is installed.
    UpdateInvalid = "UPDATE_INVALID",
    /// Parameter `version`: the update to this version did not install.
    UpdateInstallFailed = "UPDATE_INSTALL_FAILED",
    // Assistant.
    /// No Gemini key in the settings.
    AiKeyMissing = "AI_KEY_MISSING",
    /// Google refused the Gemini key.
    AiKeyInvalid = "AI_KEY_INVALID",
    /// The quota of the Gemini key is used up.
    AiQuota = "AI_QUOTA",
    /// Gemini cannot be reached or gave no usable answer.
    AiUnavailable = "AI_UNAVAILABLE",
}

impl ErrorCode {
    /// The code of an error on a file or a folder: `PATH_NOT_FOUND`,
    /// `PATH_ACCESS_DENIED`, `DISK_FULL`, otherwise `INTERNAL`.
    #[must_use]
    pub fn of_io(error: &std::io::Error) -> Self {
        use std::io::ErrorKind;
        match error.kind() {
            ErrorKind::NotFound | ErrorKind::NotADirectory => ErrorCode::PathNotFound,
            ErrorKind::PermissionDenied => ErrorCode::PathAccessDenied,
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => ErrorCode::DiskFull,
            _ => ErrorCode::Internal,
        }
    }

    /// Whether retrying the same operation later may succeed.
    #[must_use]
    pub const fn is_retryable(self) -> bool {
        matches!(
            self,
            ErrorCode::Timeout
                | ErrorCode::DbBusy
                | ErrorCode::ProcessTimeout
                | ErrorCode::GitHubOffline
                | ErrorCode::GitHubUnavailable
                | ErrorCode::UpdateUnavailable
                | ErrorCode::AiUnavailable
                | ErrorCode::RegistryUnavailable
                | ErrorCode::AiQuota
        )
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for ErrorCode {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

type Cause = Box<dyn std::error::Error + Send + Sync + 'static>;

/// The error every crate returns across its boundary.
///
/// `params` are the values the translated message may show: never put a
/// secret or file content in them. The cause is only written to the logs.
pub struct AppError {
    code: ErrorCode,
    params: BTreeMap<String, String>,
    cause: Option<Cause>,
}

/// Result of an operation that fails with an [`AppError`].
pub type Result<T, E = AppError> = std::result::Result<T, E>;

impl AppError {
    /// A new error with `code` and no parameter.
    #[must_use]
    pub fn new(code: ErrorCode) -> Self {
        Self {
            code,
            params: BTreeMap::new(),
            cause: None,
        }
    }

    /// An `INTERNAL` error caused by `cause`: its raw message is only logged.
    #[must_use]
    pub fn internal(cause: impl Into<Cause>) -> Self {
        Self::new(ErrorCode::Internal).with_cause(cause)
    }

    /// Adds a parameter of the translated message.
    #[must_use]
    pub fn param(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.params.insert(key.into(), value.into());
        self
    }

    /// Keeps the technical cause, for the logs only.
    #[must_use]
    pub fn with_cause(mut self, cause: impl Into<Cause>) -> Self {
        self.cause = Some(cause.into());
        self
    }

    /// The stable code.
    #[must_use]
    pub fn code(&self) -> ErrorCode {
        self.code
    }

    /// The parameters of the translated message.
    #[must_use]
    pub fn params(&self) -> &BTreeMap<String, String> {
        &self.params
    }

    /// Whether retrying later may succeed.
    #[must_use]
    pub fn is_retryable(&self) -> bool {
        self.code.is_retryable()
    }
}

impl From<ErrorCode> for AppError {
    fn from(code: ErrorCode) -> Self {
        Self::new(code)
    }
}

/// For the logs: the code, then the cause.
impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.cause {
            Some(cause) => write!(f, "{}: {cause}", self.code),
            None => f.write_str(self.code.as_str()),
        }
    }
}

impl fmt::Debug for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppError")
            .field("code", &self.code)
            .field("params", &self.params)
            .field("cause", &self.cause.as_ref().map(ToString::to_string))
            .finish()
    }
}

impl std::error::Error for AppError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.cause
            .as_deref()
            .map(|c| c as &(dyn std::error::Error + 'static))
    }
}

/// Only the code, the parameters and the retry hint: never the cause.
impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut s = serializer.serialize_struct("AppError", 3)?;
        s.serialize_field("code", &self.code)?;
        s.serialize_field("params", &self.params)?;
        s.serialize_field("retryable", &self.is_retryable())?;
        s.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialization_hides_the_cause() {
        let err = AppError::new(ErrorCode::PathNotFound)
            .param("path", "C:/x")
            .with_cause(std::io::Error::other("secret detail"));
        let json = serde_json::to_string(&err).unwrap();
        assert_eq!(
            json,
            r#"{"code":"PATH_NOT_FOUND","params":{"path":"C:/x"},"retryable":false}"#
        );
        assert!(
            err.to_string().contains("secret detail"),
            "the logs keep the cause"
        );
    }

    #[test]
    fn retryable_codes() {
        assert!(AppError::new(ErrorCode::DbBusy).is_retryable());
        assert!(AppError::new(ErrorCode::GitHubOffline).is_retryable());
        assert!(!AppError::new(ErrorCode::NotFound).is_retryable());
    }

    #[test]
    fn internal_keeps_the_cause_as_source() {
        let err = AppError::internal(std::io::Error::other("disk"));
        assert_eq!(err.code(), ErrorCode::Internal);
        assert!(std::error::Error::source(&err).is_some());
    }

    #[test]
    fn codes_are_unique_and_round_trip() {
        let mut seen = std::collections::BTreeSet::new();
        for &code in ErrorCode::ALL {
            let text = code.as_str();
            assert!(seen.insert(text), "duplicate code {text}");
            assert!(text.chars().all(|c| c.is_ascii_uppercase() || c == '_'), "{text}");
            assert_eq!(ErrorCode::parse(text), Some(code));
        }
        assert_eq!(ErrorCode::parse("UNKNOWN"), None);
    }
}
