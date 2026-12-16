package settings

// Keys of the backup settings.
const (
	KeyBackupDaily = "backup.daily"
	KeyBackupKeep  = "backup.keep"
)

// BackupDefinitions returns the settings of the database backups.
func BackupDefinitions() []Definition {
	return []Definition{
		{Key: KeyBackupDaily, Kind: Bool, Default: true, Category: "backup"},
		// Number of daily backups kept.
		{Key: KeyBackupKeep, Kind: Int, Default: int64(7), Min: 1, Max: 60, Category: "backup"},
	}
}
