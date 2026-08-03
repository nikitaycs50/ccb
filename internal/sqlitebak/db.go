package sqlitebak

import (
	"database/sql"
)

type sqliteDB struct {
	*sql.DB
}

func newSQLiteDB(connStr string) (*sqliteDB, error) {
	db, err := sql.Open("sqlite", connStr)
	if err != nil {
		return nil, err
	}
	if err := db.Ping(); err != nil {
		db.Close()
		return nil, err
	}
	return &sqliteDB{db}, nil
}

func (db *sqliteDB) Close() error {
	return db.DB.Close()
}

func (db *sqliteDB) Exec(query string, args ...interface{}) (sql.Result, error) {
	return db.DB.Exec(query, args...)
}
