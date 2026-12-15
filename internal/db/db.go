package db

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"net/url"
	"path/filepath"
	"runtime"

	"modernc.org/sqlite"
	sqlite3 "modernc.org/sqlite/lib"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
)

// DB holds the two connection pools of the application database: a single
// writer connection (SQLite serialises writes anyway, this avoids
// SQLITE_BUSY between our own goroutines) and several read-only connections.
type DB struct {
	write *sql.DB
	read  *sql.DB
	path  string
}

func dsn(path string, readOnly bool) string {
	pragmas := []string{
		"journal_mode(WAL)",
		"foreign_keys(1)",
		"busy_timeout(5000)",
		"synchronous(NORMAL)",
		"temp_store(MEMORY)",
	}
	query := url.Values{"_pragma": pragmas}
	if readOnly {
		query.Set("_query_only", "1")
	} else {
		// Take the write lock when the transaction starts, not at its first
		// write, so that a transaction never fails half-way with SQLITE_BUSY.
		query.Set("_txlock", "immediate")
	}
	return (&url.URL{Scheme: "file", Opaque: filepath.ToSlash(path), RawQuery: query.Encode()}).String()
}

// Open opens (and creates if needed) the database at path. The pragmas are
// applied to every connection.
func Open(ctx context.Context, path string) (*DB, error) {
	write, err := sql.Open("sqlite", dsn(path, false))
	if err != nil {
		return nil, core.E(core.CodeDBUnavailable, err)
	}
	write.SetMaxOpenConns(1)
	write.SetConnMaxIdleTime(0)
	if err := write.PingContext(ctx); err != nil {
		_ = write.Close()
		return nil, Err(err)
	}
	read, err := sql.Open("sqlite", dsn(path, true))
	if err != nil {
		_ = write.Close()
		return nil, core.E(core.CodeDBUnavailable, err)
	}
	read.SetMaxOpenConns(max(4, runtime.NumCPU()))
	if err := read.PingContext(ctx); err != nil {
		_ = write.Close()
		_ = read.Close()
		return nil, Err(err)
	}
	return &DB{write: write, read: read, path: path}, nil
}

// Path returns the database file path.
func (d *DB) Path() string { return d.path }

// Writer returns the write pool, for migrations and maintenance.
func (d *DB) Writer() *sql.DB { return d.write }

// Read returns queries on the read-only pool.
func (d *DB) Read() *sqlc.Queries { return sqlc.New(d.read) }

// Tx runs fn in a write transaction. The transaction is rolled back if fn
// returns an error or panics, committed otherwise.
func (d *DB) Tx(ctx context.Context, fn func(q *sqlc.Queries) error) (err error) {
	tx, err := d.write.BeginTx(ctx, nil)
	if err != nil {
		return Err(err)
	}
	defer func() {
		if p := recover(); p != nil {
			_ = tx.Rollback()
			panic(p)
		}
		if err != nil {
			_ = tx.Rollback()
		}
	}()
	if err = fn(sqlc.New(tx)); err != nil {
		return Err(err)
	}
	return Err(tx.Commit())
}

// Close closes both pools.
func (d *DB) Close() error {
	return errors.Join(d.read.Close(), d.write.Close())
}

// Err converts a database error to an AppError: NOT_FOUND for missing rows,
// DB_BUSY when the database stayed locked, DB_CORRUPTED for a damaged file.
// AppErrors and nil are returned unchanged.
func Err(err error) error {
	if err == nil {
		return nil
	}
	if appErr, ok := errors.AsType[*core.AppError](err); ok {
		return appErr
	}
	if errors.Is(err, sql.ErrNoRows) {
		return core.E(core.CodeNotFound, err)
	}
	if sqlErr, ok := errors.AsType[*sqlite.Error](err); ok {
		switch sqlErr.Code() & 0xff { // primary result code
		case sqlite3.SQLITE_BUSY, sqlite3.SQLITE_LOCKED:
			return core.E(core.CodeDBBusy, err)
		case sqlite3.SQLITE_CORRUPT, sqlite3.SQLITE_NOTADB:
			return core.E(core.CodeDBCorrupted, err)
		case sqlite3.SQLITE_CANTOPEN, sqlite3.SQLITE_PERM, sqlite3.SQLITE_READONLY, sqlite3.SQLITE_FULL, sqlite3.SQLITE_IOERR:
			return core.E(core.CodeDBUnavailable, err)
		case sqlite3.SQLITE_CONSTRAINT:
			return core.E(core.CodeConflict, err)
		}
	}
	return core.AsAppError(fmt.Errorf("database: %w", err))
}
