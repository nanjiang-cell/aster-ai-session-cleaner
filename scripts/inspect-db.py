"""Ad-hoc inspection helper for the P1 database (not part of the app)."""
import sqlite3
import sys

path = sys.argv[1]
con = sqlite3.connect(path)
cur = con.cursor()
cur.execute("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
print("tables:", [row[0] for row in cur.fetchall()])
cur.execute("SELECT version, name, checksum, applied_at FROM schema_migrations ORDER BY version")
for row in cur.fetchall():
    print("migration:", row)
cur.execute("PRAGMA journal_mode")
print("journal_mode:", cur.fetchone())
cur.execute("PRAGMA foreign_keys")
print("foreign_keys:", cur.fetchone())
con.close()
