use rusqlite::{params, Connection, Result as SqlResult};

pub const LEDGER_ID: &str = "ledger-main";

pub fn now_iso() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

pub fn new_id(prefix: &str) -> String {
    format!("{}-{}", prefix, uuid::Uuid::new_v4().simple())
}

pub fn init(conn: &Connection) -> SqlResult<()> {
    conn.execute_batch(
        r#"
        PRAGMA journal_mode = WAL;
        PRAGMA foreign_keys = ON;

        CREATE TABLE IF NOT EXISTS ledgers (
            id          TEXT PRIMARY KEY,
            name        TEXT NOT NULL,
            currency    TEXT NOT NULL DEFAULT 'CNY',
            created_at  TEXT NOT NULL,
            updated_at  TEXT NOT NULL,
            deleted_at  TEXT
        );

        CREATE TABLE IF NOT EXISTS accounts (
            id                    TEXT PRIMARY KEY,
            ledger_id             TEXT NOT NULL,
            name                  TEXT NOT NULL,
            kind                  TEXT NOT NULL,
            icon                  TEXT NOT NULL DEFAULT '💳',
            color                 TEXT NOT NULL DEFAULT '#94A3B8',
            initial_balance_cents INTEGER NOT NULL DEFAULT 0,
            sort                  INTEGER NOT NULL DEFAULT 0,
            created_at            TEXT NOT NULL,
            updated_at            TEXT NOT NULL,
            deleted_at            TEXT
        );

        CREATE TABLE IF NOT EXISTS categories (
            id          TEXT PRIMARY KEY,
            ledger_id   TEXT NOT NULL,
            name        TEXT NOT NULL,
            kind        TEXT NOT NULL,
            icon        TEXT NOT NULL DEFAULT '✨',
            color       TEXT NOT NULL DEFAULT '#94A3B8',
            sort        INTEGER NOT NULL DEFAULT 0,
            created_at  TEXT NOT NULL,
            updated_at  TEXT NOT NULL,
            deleted_at  TEXT
        );

        CREATE TABLE IF NOT EXISTS transactions (
            id            TEXT PRIMARY KEY,
            ledger_id     TEXT NOT NULL,
            account_id    TEXT NOT NULL,
            category_id   TEXT NOT NULL,
            kind          TEXT NOT NULL,
            amount_cents  INTEGER NOT NULL,
            occurred_on   TEXT NOT NULL,
            note          TEXT NOT NULL DEFAULT '',
            created_at    TEXT NOT NULL,
            updated_at    TEXT NOT NULL,
            deleted_at    TEXT
        );

        CREATE INDEX IF NOT EXISTS idx_tx_date ON transactions(occurred_on);
        CREATE INDEX IF NOT EXISTS idx_tx_category ON transactions(category_id);

        CREATE TABLE IF NOT EXISTS settings (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        "#,
    )?;
    seed(conn)?;
    ensure_column(conn, "ledgers", "icon", "TEXT NOT NULL DEFAULT '📒'")?;
    ensure_column(conn, "ledgers", "color", "TEXT NOT NULL DEFAULT '#F59E0B'")?;
    Ok(())
}

/// Add a column with `ALTER TABLE` when an older database does not have it yet.
fn ensure_column(conn: &Connection, table: &str, column: &str, decl: &str) -> SqlResult<()> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({})", table))?;
    let exists = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(|name| name.ok())
        .any(|name| name == column);
    if !exists {
        conn.execute_batch(&format!(
            "ALTER TABLE {} ADD COLUMN {} {}",
            table, column, decl
        ))?;
    }
    Ok(())
}

fn seed(conn: &Connection) -> SqlResult<()> {
    let exists: i64 = conn.query_row("SELECT COUNT(*) FROM ledgers", [], |r| r.get(0))?;
    if exists > 0 {
        return Ok(());
    }

    let ts = now_iso();
    conn.execute(
        "INSERT INTO ledgers (id, name, currency, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
        params![LEDGER_ID, "日常账本", "CNY", ts],
    )?;

    let accounts: [(&str, &str, &str, &str); 5] = [
        ("现金", "cash", "💵", "#22C55E"),
        ("微信支付", "ewallet", "💚", "#16A34A"),
        ("支付宝", "ewallet", "💙", "#3B82F6"),
        ("银行卡", "bank", "🏦", "#6366F1"),
        ("信用卡", "credit", "💳", "#EF4444"),
    ];
    for (i, (name, kind, icon, color)) in accounts.iter().enumerate() {
        conn.execute(
            "INSERT INTO accounts (id, ledger_id, name, kind, icon, color, initial_balance_cents, sort, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?8, ?8)",
            params![new_id("acc"), LEDGER_ID, name, kind, icon, color, i as i64, ts],
        )?;
    }

    let categories: [(&str, &str, &str, &str); 16] = [
        ("餐饮", "expense", "🍜", "#F59E0B"),
        ("交通", "expense", "🚇", "#3B82F6"),
        ("购物", "expense", "🛍️", "#EC4899"),
        ("居住", "expense", "🏠", "#8B5CF6"),
        ("娱乐", "expense", "🎮", "#06B6D4"),
        ("医疗", "expense", "💊", "#EF4444"),
        ("学习", "expense", "📚", "#10B981"),
        ("人情", "expense", "🎁", "#F43F5E"),
        ("通讯", "expense", "📱", "#6366F1"),
        ("其他支出", "expense", "✨", "#94A3B8"),
        ("工资", "income", "💰", "#10B981"),
        ("奖金", "income", "🏆", "#F59E0B"),
        ("理财", "income", "📈", "#3B82F6"),
        ("兼职", "income", "💼", "#8B5CF6"),
        ("红包", "income", "🧧", "#EF4444"),
        ("其他收入", "income", "✨", "#94A3B8"),
    ];
    for (i, (name, kind, icon, color)) in categories.iter().enumerate() {
        conn.execute(
            "INSERT INTO categories (id, ledger_id, name, kind, icon, color, sort, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![new_id("cat"), LEDGER_ID, name, kind, icon, color, i as i64, ts],
        )?;
    }

    Ok(())
}
