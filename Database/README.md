# FerroDesk — Local Database & Cloud Migration Directory

This folder stores the local SQLite database, ANSI-portable SQL migrations, automatic snapshots, and 7-year LHDN Tax Compliance Certificate (TCC) supporting receipts for your **FerroDesk** workspace.

## Directory Layout
- `workspace.db` *(created automatically on first launch; legacy `admnz_ssm.db` is also auto-detected if present)* — Local SQLite 3 database (WAL mode, zero background daemon/CPU overhead).
- `migrations/` — ANSI-portable SQL migrations compatible with both **SQLite** (local) and **PostgreSQL** (server/cloud).
- `backups/` — Scheduled or pre-restore snapshots kept before major filings or migrations.
- `receipts/` — Attached supplier bills, payment proofs, bank transfer slips, and LHDN acknowledgments organized by tax year (`receipts/2026/...`) for 7-year Malaysian LHDN audit retention.
- `claims_archive/` — Archived `claim_form.pdf` submissions verified by FerroDesk's Expense Claims auto-tally engine (`expense_claims` & `expense_claim_items` tables).
- `inventory_images/` — Manually uploaded component/material pictures for the Warehouse & Stock Inventory module (`inventory_items`, `inventory_serials`, `inventory_movements`, `app_sequences` tables).

## Porting from Local SQLite to Server PostgreSQL (Supabase / Neon / VPS)
Because the database schema uses portable SQL types (`INTEGER` sen amounts, ISO-8601 dates, standard `CHECK` constraints, and no SQLite-only pragmas in schema DDL):

1. Provision a PostgreSQL 15+ instance (e.g., **Supabase**, **Neon**, or a self-hosted VPS).
2. Configure the connection string in your local `.env` file (never commit `.env` to Git):
   ```env
   # Local (default)
   DATABASE_URL=sqlite://../Database/workspace.db?mode=rwc

   # Server (PostgreSQL / Supabase)
   # DATABASE_URL=postgres://user:password@db.your-host.com:5432/ferrodesk?sslmode=require
   ```
3. Apply `migrations/001_initial_schema.sql` against the target database and transfer your local records cleanly.
