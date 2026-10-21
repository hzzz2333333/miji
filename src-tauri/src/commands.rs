use crate::db::{self, LEDGER_ID};
use crate::models::*;
use crate::AppState;
use chrono::{Datelike, Local, Months, NaiveDate};
use rusqlite::{params, OptionalExtension};
use std::sync::MutexGuard;
use tauri::State;

type CmdResult<T> = Result<T, String>;

fn lock<'a>(state: &'a State<'_, AppState>) -> CmdResult<MutexGuard<'a, rusqlite::Connection>> {
    state.conn.lock().map_err(|_| "数据库忙，请重试".to_string())
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

const TX_SELECT: &str = "SELECT t.id, t.kind, t.amount_cents, t.occurred_on, t.note, t.category_id,
        COALESCE(c.name,'未分类'), COALESCE(c.icon,'✨'), COALESCE(c.color,'#94A3B8'),
        t.account_id, COALESCE(a.name,''), t.ledger_id, COALESCE(l.name,'未分类项目'), t.created_at
 FROM transactions t
 LEFT JOIN categories c ON c.id = t.category_id
 LEFT JOIN accounts a ON a.id = t.account_id
 LEFT JOIN ledgers l ON l.id = t.ledger_id";

fn row_to_tx(r: &rusqlite::Row<'_>) -> rusqlite::Result<Tx> {
    Ok(Tx {
        id: r.get(0)?,
        kind: r.get(1)?,
        amount_cents: r.get(2)?,
        occurred_on: r.get(3)?,
        note: r.get(4)?,
        category_id: r.get(5)?,
        category_name: r.get(6)?,
        category_icon: r.get(7)?,
        category_color: r.get(8)?,
        account_id: r.get(9)?,
        account_name: r.get(10)?,
        ledger_id: r.get(11)?,
        ledger_name: r.get(12)?,
        created_at: r.get(13)?,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn bootstrap(state: State<'_, AppState>) -> CmdResult<Bootstrap> {
    let c = lock(&state)?;
    let ledger = c
        .query_row(
            "SELECT id, name, currency, icon, color FROM ledgers
             WHERE deleted_at IS NULL ORDER BY created_at, name LIMIT 1",
            [],
            |r| {
                Ok(Ledger {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    currency: r.get(2)?,
                    icon: r.get(3)?,
                    color: r.get(4)?,
                })
            },
        )
        .map_err(err)?;

    let mut stmt = c
        .prepare(
            "SELECT id, name, kind, icon, color, initial_balance_cents, sort
             FROM accounts WHERE deleted_at IS NULL ORDER BY sort, name",
        )
        .map_err(err)?;
    let accounts: Vec<Account> = stmt
        .query_map([], |r| {
            Ok(Account {
                id: r.get(0)?,
                name: r.get(1)?,
                kind: r.get(2)?,
                icon: r.get(3)?,
                color: r.get(4)?,
                initial_balance_cents: r.get(5)?,
                sort: r.get(6)?,
            })
        })
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(err)?;

    let mut stmt = c
        .prepare(
            "SELECT c.id, c.name, c.kind, c.icon, c.color, c.sort,
                    (SELECT COUNT(*) FROM transactions t WHERE t.category_id = c.id AND t.deleted_at IS NULL)
             FROM categories c WHERE c.deleted_at IS NULL ORDER BY c.kind, c.sort, c.name",
        )
        .map_err(err)?;
    let categories: Vec<Category> = stmt
        .query_map([], |r| {
            Ok(Category {
                id: r.get(0)?,
                name: r.get(1)?,
                kind: r.get(2)?,
                icon: r.get(3)?,
                color: r.get(4)?,
                sort: r.get(5)?,
                usage: r.get(6)?,
            })
        })
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(err)?;

    let mut stmt = c
        .prepare(
            "SELECT l.id, l.name, l.icon, l.color,
                    (SELECT COUNT(*) FROM transactions t WHERE t.ledger_id = l.id AND t.deleted_at IS NULL),
                    (SELECT COALESCE(SUM(t.amount_cents),0) FROM transactions t
                       WHERE t.ledger_id = l.id AND t.deleted_at IS NULL AND t.kind = 'expense'),
                    (SELECT COALESCE(SUM(t.amount_cents),0) FROM transactions t
                       WHERE t.ledger_id = l.id AND t.deleted_at IS NULL AND t.kind = 'income'),
                    (SELECT COALESCE(MAX(t.occurred_on),'') FROM transactions t
                       WHERE t.ledger_id = l.id AND t.deleted_at IS NULL)
             FROM ledgers l WHERE l.deleted_at IS NULL ORDER BY l.created_at, l.name",
        )
        .map_err(err)?;
    let ledgers: Vec<LedgerStat> = stmt
        .query_map([], |r| {
            Ok(LedgerStat {
                id: r.get(0)?,
                name: r.get(1)?,
                icon: r.get(2)?,
                color: r.get(3)?,
                tx_count: r.get(4)?,
                expense_cents: r.get(5)?,
                income_cents: r.get(6)?,
                last_date: r.get(7)?,
            })
        })
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(err)?;

    Ok(Bootstrap {
        ledger,
        ledgers,
        accounts,
        categories,
        today: db::today(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        data_dir: state.data_dir.to_string_lossy().to_string(),
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn list_transactions(
    state: State<'_, AppState>,
    ledger_id: Option<String>,
    month: Option<String>,
    kind: Option<String>,
    category_id: Option<String>,
    account_id: Option<String>,
    keyword: Option<String>,
) -> CmdResult<Vec<Tx>> {
    let c = lock(&state)?;
    let mut sql = String::from(TX_SELECT);
    sql.push_str(" WHERE t.deleted_at IS NULL");
    let mut args: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

    if let Some(l) = ledger_id.filter(|s| !s.is_empty()) {
        sql.push_str(" AND t.ledger_id = ?");
        args.push(Box::new(l));
    }
    if let Some(m) = month.filter(|m| !m.trim().is_empty()) {
        sql.push_str(" AND substr(t.occurred_on,1,7) = ?");
        args.push(Box::new(m));
    }
    if let Some(k) = kind.filter(|k| k == "expense" || k == "income") {
        sql.push_str(" AND t.kind = ?");
        args.push(Box::new(k));
    }
    if let Some(cat) = category_id.filter(|s| !s.is_empty()) {
        sql.push_str(" AND t.category_id = ?");
        args.push(Box::new(cat));
    }
    if let Some(acc) = account_id.filter(|s| !s.is_empty()) {
        sql.push_str(" AND t.account_id = ?");
        args.push(Box::new(acc));
    }
    if let Some(kw) = keyword.filter(|s| !s.trim().is_empty()) {
        let like = format!("%{}%", kw.trim());
        sql.push_str(" AND (t.note LIKE ? OR c.name LIKE ?)");
        args.push(Box::new(like.clone()));
        args.push(Box::new(like));
    }
    sql.push_str(" ORDER BY t.occurred_on DESC, t.created_at DESC LIMIT 800");

    let mut stmt = c.prepare(&sql).map_err(err)?;
    let refs: Vec<&dyn rusqlite::ToSql> = args.iter().map(|b| b.as_ref()).collect();
    let rows = stmt.query_map(refs.as_slice(), row_to_tx).map_err(err)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(err)?);
    }
    Ok(out)
}

fn fetch_tx(c: &rusqlite::Connection, id: &str) -> CmdResult<Tx> {
    let sql = format!("{} WHERE t.id = ?1", TX_SELECT);
    c.query_row(&sql, params![id], row_to_tx).map_err(err)
}

#[tauri::command(rename_all = "snake_case")]
pub fn save_transaction(state: State<'_, AppState>, input: TxInput) -> CmdResult<Tx> {
    if input.amount_cents <= 0 {
        return Err("金额需要大于 0".into());
    }
    if input.kind != "expense" && input.kind != "income" {
        return Err("类型只能是支出或收入".into());
    }
    if input.occurred_on.len() < 10 {
        return Err("日期格式不正确".into());
    }
    if input.category_id.trim().is_empty() || input.account_id.trim().is_empty() {
        return Err("请选择分类和账户".into());
    }
    let ledger_id = if input.ledger_id.trim().is_empty() {
        LEDGER_ID.to_string()
    } else {
        input.ledger_id.trim().to_string()
    };

    let c = lock(&state)?;
    let ts = db::now_iso();
    let id = input
        .id
        .clone()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| db::new_id("tx"));

    c.execute(
        "INSERT INTO transactions (id, ledger_id, account_id, category_id, kind, amount_cents, occurred_on, note, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)
         ON CONFLICT(id) DO UPDATE SET
            ledger_id = excluded.ledger_id,
            account_id = excluded.account_id,
            category_id = excluded.category_id,
            kind = excluded.kind,
            amount_cents = excluded.amount_cents,
            occurred_on = excluded.occurred_on,
            note = excluded.note,
            updated_at = excluded.updated_at",
        params![
            id,
            ledger_id,
            input.account_id,
            input.category_id,
            input.kind,
            input.amount_cents,
            input.occurred_on,
            input.note,
            ts
        ],
    )
    .map_err(err)?;

    fetch_tx(&c, &id)
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_transaction(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let c = lock(&state)?;
    let ts = db::now_iso();
    c.execute(
        "UPDATE transactions SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2",
        params![ts, id],
    )
    .map_err(err)?;
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn month_summary(
    state: State<'_, AppState>,
    ledger_id: Option<String>,
    month: String,
) -> CmdResult<Summary> {
    let c = lock(&state)?;
    c.query_row(
        "SELECT COALESCE(SUM(CASE WHEN kind='expense' THEN amount_cents ELSE 0 END),0),
                COALESCE(SUM(CASE WHEN kind='income' THEN amount_cents ELSE 0 END),0),
                COUNT(*)
         FROM transactions
         WHERE deleted_at IS NULL AND substr(occurred_on,1,7) = ?1
           AND (?2 IS NULL OR ledger_id = ?2)",
        params![month, ledger_id],
        |r| {
            Ok(Summary {
                expense_cents: r.get(0)?,
                income_cents: r.get(1)?,
                count: r.get(2)?,
            })
        },
    )
    .map_err(err)
}

#[tauri::command(rename_all = "snake_case")]
pub fn category_breakdown(
    state: State<'_, AppState>,
    ledger_id: Option<String>,
    month: String,
    kind: String,
) -> CmdResult<Vec<BreakdownItem>> {
    let c = lock(&state)?;
    let mut stmt = c
        .prepare(
            "SELECT c.id, c.name, c.icon, c.color, SUM(t.amount_cents) AS total
             FROM transactions t JOIN categories c ON c.id = t.category_id
             WHERE t.deleted_at IS NULL AND t.kind = ?2 AND substr(t.occurred_on,1,7) = ?1
               AND (?3 IS NULL OR t.ledger_id = ?3)
             GROUP BY c.id ORDER BY total DESC",
        )
        .map_err(err)?;
    let rows = stmt
        .query_map(params![month, kind, ledger_id], |r| {
            Ok(BreakdownItem {
                category_id: r.get(0)?,
                name: r.get(1)?,
                icon: r.get(2)?,
                color: r.get(3)?,
                amount_cents: r.get(4)?,
            })
        })
        .map_err(err)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(err)?);
    }
    Ok(out)
}

#[tauri::command(rename_all = "snake_case")]
pub fn monthly_trend(
    state: State<'_, AppState>,
    ledger_id: Option<String>,
    months: i64,
) -> CmdResult<Vec<TrendPoint>> {
    let months = months.clamp(1, 24);
    let c = lock(&state)?;
    let today = Local::now().date_naive();
    let mut start = NaiveDate::from_ymd_opt(today.year(), today.month(), 1)
        .ok_or_else(|| "日期计算失败".to_string())?;
    for _ in 0..(months - 1) {
        start = start
            .checked_sub_months(Months::new(1))
            .ok_or_else(|| "日期计算失败".to_string())?;
    }
    let start_date = start.format("%Y-%m-01").to_string();

    let mut stmt = c
        .prepare(
            "SELECT substr(occurred_on,1,7) AS m,
                    COALESCE(SUM(CASE WHEN kind='expense' THEN amount_cents ELSE 0 END),0),
                    COALESCE(SUM(CASE WHEN kind='income' THEN amount_cents ELSE 0 END),0)
             FROM transactions
             WHERE deleted_at IS NULL AND occurred_on >= ?1
               AND (?2 IS NULL OR ledger_id = ?2)
             GROUP BY m",
        )
        .map_err(err)?;
    let rows = stmt
        .query_map(params![start_date, ledger_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(err)?;

    let current = today.format("%Y-%m").to_string();
    let mut out = Vec::new();
    let mut cursor = start;
    loop {
        let key = cursor.format("%Y-%m").to_string();
        let (expense, income) = rows
            .iter()
            .find(|(m, _, _)| m == &key)
            .map(|(_, e, i)| (*e, *i))
            .unwrap_or((0, 0));
        out.push(TrendPoint {
            month: key.clone(),
            expense_cents: expense,
            income_cents: income,
        });
        if key >= current {
            break;
        }
        cursor = match cursor.checked_add_months(Months::new(1)) {
            Some(d) => d,
            None => break,
        };
    }
    Ok(out)
}

#[tauri::command(rename_all = "snake_case")]
pub fn account_balances(
    state: State<'_, AppState>,
    ledger_id: Option<String>,
) -> CmdResult<Vec<AccountBalance>> {
    let c = lock(&state)?;
    let mut stmt = c
        .prepare(
            "SELECT a.id, a.name, a.kind, a.icon, a.color,
                    a.initial_balance_cents + COALESCE(SUM(
                        CASE WHEN t.kind = 'income' THEN t.amount_cents
                             WHEN t.kind = 'expense' THEN -t.amount_cents
                             ELSE 0 END), 0)
             FROM accounts a
             LEFT JOIN transactions t ON t.account_id = a.id AND t.deleted_at IS NULL
                  AND (?1 IS NULL OR t.ledger_id = ?1)
             WHERE a.deleted_at IS NULL
             GROUP BY a.id ORDER BY a.sort, a.name",
        )
        .map_err(err)?;
    let rows = stmt
        .query_map(params![ledger_id], |r| {
            Ok(AccountBalance {
                id: r.get(0)?,
                name: r.get(1)?,
                kind: r.get(2)?,
                icon: r.get(3)?,
                color: r.get(4)?,
                balance_cents: r.get(5)?,
            })
        })
        .map_err(err)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(err)?);
    }
    Ok(out)
}

#[tauri::command(rename_all = "snake_case")]
pub fn save_account(state: State<'_, AppState>, input: AccountInput) -> CmdResult<()> {
    if input.name.trim().is_empty() {
        return Err("账户名称不能为空".into());
    }
    let c = lock(&state)?;
    let ts = db::now_iso();
    match input.id.filter(|s| !s.is_empty()) {
        Some(id) => {
            c.execute(
                "UPDATE accounts SET name=?1, kind=?2, icon=?3, color=?4, initial_balance_cents=?5, updated_at=?6
                 WHERE id=?7",
                params![
                    input.name.trim(),
                    input.kind,
                    input.icon,
                    input.color,
                    input.initial_balance_cents,
                    ts,
                    id
                ],
            )
            .map_err(err)?;
        }
        None => {
            let sort: i64 = c
                .query_row("SELECT COALESCE(MAX(sort),0)+1 FROM accounts", [], |r| r.get(0))
                .unwrap_or(0);
            c.execute(
                "INSERT INTO accounts (id, ledger_id, name, kind, icon, color, initial_balance_cents, sort, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?9)",
                params![
                    db::new_id("acc"),
                    LEDGER_ID,
                    input.name.trim(),
                    input.kind,
                    input.icon,
                    input.color,
                    input.initial_balance_cents,
                    sort,
                    ts
                ],
            )
            .map_err(err)?;
        }
    }
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_account(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let c = lock(&state)?;
    let used: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM transactions WHERE account_id=?1 AND deleted_at IS NULL",
            params![id],
            |r| r.get(0),
        )
        .map_err(err)?;
    if used > 0 {
        return Err(format!("该账户下还有 {} 笔流水，不能删除", used));
    }
    let ts = db::now_iso();
    c.execute(
        "UPDATE accounts SET deleted_at=?1, updated_at=?1 WHERE id=?2",
        params![ts, id],
    )
    .map_err(err)?;
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn save_category(state: State<'_, AppState>, input: CategoryInput) -> CmdResult<()> {
    if input.name.trim().is_empty() {
        return Err("分类名称不能为空".into());
    }
    if input.kind != "expense" && input.kind != "income" {
        return Err("分类类型不正确".into());
    }
    let c = lock(&state)?;
    let ts = db::now_iso();
    match input.id.filter(|s| !s.is_empty()) {
        Some(id) => {
            c.execute(
                "UPDATE categories SET name=?1, icon=?2, color=?3, updated_at=?4 WHERE id=?5",
                params![input.name.trim(), input.icon, input.color, ts, id],
            )
            .map_err(err)?;
        }
        None => {
            let sort: i64 = c
                .query_row("SELECT COALESCE(MAX(sort),0)+1 FROM categories", [], |r| r.get(0))
                .unwrap_or(0);
            c.execute(
                "INSERT INTO categories (id, ledger_id, name, kind, icon, color, sort, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8)",
                params![
                    db::new_id("cat"),
                    LEDGER_ID,
                    input.name.trim(),
                    input.kind,
                    input.icon,
                    input.color,
                    sort,
                    ts
                ],
            )
            .map_err(err)?;
        }
    }
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_category(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let c = lock(&state)?;
    let used: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM transactions WHERE category_id=?1 AND deleted_at IS NULL",
            params![id],
            |r| r.get(0),
        )
        .map_err(err)?;
    if used > 0 {
        return Err(format!("该分类下还有 {} 笔流水，不能删除", used));
    }
    let ts = db::now_iso();
    c.execute(
        "UPDATE categories SET deleted_at=?1, updated_at=?1 WHERE id=?2",
        params![ts, id],
    )
    .map_err(err)?;
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn export_csv(state: State<'_, AppState>, ledger_id: Option<String>) -> CmdResult<String> {
    let c = lock(&state)?;
    let dir = state.data_dir.join("exports");
    std::fs::create_dir_all(&dir).map_err(err)?;
    let file = dir.join(format!(
        "miji-{}.csv",
        Local::now().format("%Y%m%d-%H%M%S")
    ));
    // Write a UTF-8 BOM so Excel on Windows opens the file with correct encoding.
    let mut raw = std::fs::File::create(&file).map_err(err)?;
    {
        use std::io::Write;
        raw.write_all(&[0xEF, 0xBB, 0xBF]).map_err(err)?;
    }
    let mut wtr = csv::Writer::from_writer(raw);
    wtr.write_record(["日期", "类型", "项目", "分类", "金额", "账户", "备注"])
        .map_err(err)?;

    let mut stmt = c
        .prepare(&format!(
            "{} WHERE t.deleted_at IS NULL AND (?1 IS NULL OR t.ledger_id = ?1)
             ORDER BY t.occurred_on DESC, t.created_at DESC",
            TX_SELECT
        ))
        .map_err(err)?;
    let rows = stmt.query_map(params![ledger_id], row_to_tx).map_err(err)?;
    for row in rows {
        let tx = row.map_err(err)?;
        wtr.write_record([
            tx.occurred_on.as_str(),
            if tx.kind == "expense" { "支出" } else { "收入" },
            tx.ledger_name.as_str(),
            tx.category_name.as_str(),
            &format!("{:.2}", tx.amount_cents as f64 / 100.0),
            tx.account_name.as_str(),
            tx.note.as_str(),
        ])
        .map_err(err)?;
    }
    wtr.flush().map_err(err)?;
    Ok(file.to_string_lossy().to_string())
}

fn find_or_create_category(
    c: &rusqlite::Connection,
    name: &str,
    kind: &str,
    ts: &str,
) -> CmdResult<(String, bool)> {
    let existing: Option<String> = c
        .query_row(
            "SELECT id FROM categories WHERE name = ?1 AND kind = ?2 AND deleted_at IS NULL LIMIT 1",
            params![name, kind],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    if let Some(id) = existing {
        return Ok((id, false));
    }
    let id = db::new_id("cat");
    let color = if kind == "expense" { "#94A3B8" } else { "#10B981" };
    c.execute(
        "INSERT INTO categories (id, ledger_id, name, kind, icon, color, sort, created_at, updated_at)
         VALUES (?1,?2,?3,?4,'✨',?5,999,?6,?6)",
        params![id, LEDGER_ID, name, kind, color, ts],
    )
    .map_err(err)?;
    Ok((id, true))
}

fn find_or_create_account(c: &rusqlite::Connection, name: &str, ts: &str) -> CmdResult<(String, bool)> {
    let existing: Option<String> = c
        .query_row(
            "SELECT id FROM accounts WHERE name = ?1 AND deleted_at IS NULL LIMIT 1",
            params![name],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    if let Some(id) = existing {
        return Ok((id, false));
    }
    let id = db::new_id("acc");
    c.execute(
        "INSERT INTO accounts (id, ledger_id, name, kind, icon, color, initial_balance_cents, sort, created_at, updated_at)
         VALUES (?1,?2,?3,'other','💳','#94A3B8',0,999,?4,?4)",
        params![id, LEDGER_ID, name, ts],
    )
    .map_err(err)?;
    Ok((id, true))
}

fn normalize_header(h: &str) -> String {
    h.trim()
        .trim_start_matches('\u{feff}')
        .to_lowercase()
        .replace([' ', '_', '-', '(', ')', '（', '）'], "")
}

fn parse_amount(raw: &str) -> Option<(i64, bool)> {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-' || *c == '+')
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    let value: f64 = cleaned.parse().ok()?;
    let negative = value < 0.0;
    let cents = (value.abs() * 100.0).round() as i64;
    if cents == 0 {
        return None;
    }
    Some((cents, negative))
}

fn normalize_date(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let normalized = s.replace('/', "-").replace('.', "-");
    let date_part = normalized.split([' ', 'T']).next()?.to_string();
    let parts: Vec<&str> = date_part.split('-').filter(|p| !p.is_empty()).collect();
    if parts.len() != 3 {
        return None;
    }
    let (y, m, d) = (parts[0], parts[1], parts[2]);
    if y.len() != 4 {
        return None;
    }
    let mi: u32 = m.parse().ok()?;
    let di: u32 = d.parse().ok()?;
    if !(1..=12).contains(&mi) || !(1..=31).contains(&di) {
        return None;
    }
    Some(format!("{}-{:02}-{:02}", y, mi, di))
}

#[tauri::command(rename_all = "snake_case")]
pub fn import_csv(
    state: State<'_, AppState>,
    ledger_id: Option<String>,
    text: String,
) -> CmdResult<ImportResult> {
    let c = lock(&state)?;
    let target = ledger_id
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| LEDGER_ID.to_string());
    import_into(&c, &target, &text)
}

/// Parse CSV text into transactions. Shared by the Tauri command and unit tests.
pub fn import_into(
    c: &rusqlite::Connection,
    ledger_id: &str,
    text: &str,
) -> CmdResult<ImportResult> {
    let mut rdr = csv::ReaderBuilder::new()
        .flexible(true)
        .from_reader(text.as_bytes());
    let headers = rdr.headers().map_err(err)?.clone();
    let names: Vec<String> = headers.iter().map(normalize_header).collect();

    let idx_of = |cands: &[&str]| -> Option<usize> {
        cands
            .iter()
            .find_map(|cand| names.iter().position(|n| n == cand))
    };

    let date_idx = idx_of(&["日期", "时间", "date", "occurredon", "交易时间", "记账日期"]);
    let kind_idx = idx_of(&["类型", "收支", "收支类型", "type", "kind"]);
    let amount_idx = idx_of(&["金额", "amount", "金额元", "交易金额", "money"]);
    let cat_idx = idx_of(&["分类", "类别", "category", "分类名称"]);
    let acc_idx = idx_of(&["账户", "账号", "account", "支付方式", "账户名称"]);
    let note_idx = idx_of(&["备注", "说明", "note", "memo", "备注信息"]);

    let (date_idx, amount_idx) = match (date_idx, amount_idx) {
        (Some(d), Some(a)) => (d, a),
        _ => {
            return Err(
                "CSV 需要包含「日期」和「金额」两列表头，例如：日期,类型,分类,金额,账户,备注"
                    .into(),
            )
        }
    };

    let mut imported = 0i64;
    let mut skipped = 0i64;
    let mut created_categories = 0i64;
    let mut created_accounts = 0i64;
    let ts = db::now_iso();

    for result in rdr.records() {
        let record = match result {
            Ok(r) => r,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        let get = |idx: Option<usize>| -> String {
            idx.and_then(|i| record.get(i))
                .unwrap_or("")
                .trim()
                .to_string()
        };

        let date = match normalize_date(&get(Some(date_idx))) {
            Some(d) => d,
            None => {
                skipped += 1;
                continue;
            }
        };
        let raw_amount = get(Some(amount_idx));
        let parsed = match parse_amount(&raw_amount) {
            Some(p) => p,
            None => {
                skipped += 1;
                continue;
            }
        };
        let (amount_cents, negative) = parsed;

        let kind_raw = get(kind_idx);
        let kind = if kind_raw.contains("收入") || kind_raw.eq_ignore_ascii_case("income") {
            "income"
        } else if kind_raw.contains("支出") || kind_raw.eq_ignore_ascii_case("expense") {
            "expense"
        } else if negative {
            "expense"
        } else {
            "expense"
        };

        let mut cat_name = get(cat_idx);
        if cat_name.is_empty() {
            cat_name = if kind == "expense" {
                "其他支出".to_string()
            } else {
                "其他收入".to_string()
            };
        }
        let mut acc_name = get(acc_idx);
        if acc_name.is_empty() {
            acc_name = "现金".to_string();
        }

        let (category_id, created_cat) = find_or_create_category(&c, &cat_name, kind, &ts)?;
        if created_cat {
            created_categories += 1;
        }
        let (account_id, created_acc) = find_or_create_account(&c, &acc_name, &ts)?;
        if created_acc {
            created_accounts += 1;
        }

        c.execute(
            "INSERT INTO transactions (id, ledger_id, account_id, category_id, kind, amount_cents, occurred_on, note, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?9)",
            params![
                db::new_id("tx"),
                ledger_id,
                account_id,
                category_id,
                kind,
                amount_cents,
                date,
                get(note_idx),
                ts
            ],
        )
        .map_err(err)?;
        imported += 1;
    }

    Ok(ImportResult {
        imported,
        skipped,
        created_categories,
        created_accounts,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub fn list_ledgers(state: State<'_, AppState>) -> CmdResult<Vec<LedgerStat>> {
    let c = lock(&state)?;
    let mut stmt = c
        .prepare(
            "SELECT l.id, l.name, l.icon, l.color,
                    (SELECT COUNT(*) FROM transactions t WHERE t.ledger_id = l.id AND t.deleted_at IS NULL),
                    (SELECT COALESCE(SUM(t.amount_cents),0) FROM transactions t
                       WHERE t.ledger_id = l.id AND t.deleted_at IS NULL AND t.kind = 'expense'),
                    (SELECT COALESCE(SUM(t.amount_cents),0) FROM transactions t
                       WHERE t.ledger_id = l.id AND t.deleted_at IS NULL AND t.kind = 'income'),
                    (SELECT COALESCE(MAX(t.occurred_on),'') FROM transactions t
                       WHERE t.ledger_id = l.id AND t.deleted_at IS NULL)
             FROM ledgers l WHERE l.deleted_at IS NULL ORDER BY l.created_at, l.name",
        )
        .map_err(err)?;
    let rows = stmt
        .query_map([], |r| {
            Ok(LedgerStat {
                id: r.get(0)?,
                name: r.get(1)?,
                icon: r.get(2)?,
                color: r.get(3)?,
                tx_count: r.get(4)?,
                expense_cents: r.get(5)?,
                income_cents: r.get(6)?,
                last_date: r.get(7)?,
            })
        })
        .map_err(err)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(err)?);
    }
    Ok(out)
}

#[tauri::command(rename_all = "snake_case")]
pub fn save_ledger(state: State<'_, AppState>, input: LedgerInput) -> CmdResult<String> {
    if input.name.trim().is_empty() {
        return Err("项目名称不能为空".into());
    }
    let icon = if input.icon.trim().is_empty() {
        "📒".to_string()
    } else {
        input.icon.trim().to_string()
    };
    let color = if input.color.trim().is_empty() {
        "#F59E0B".to_string()
    } else {
        input.color.trim().to_string()
    };

    let c = lock(&state)?;
    let ts = db::now_iso();
    let id = match input.id.filter(|s| !s.is_empty()) {
        Some(id) => {
            c.execute(
                "UPDATE ledgers SET name=?1, icon=?2, color=?3, updated_at=?4 WHERE id=?5",
                params![input.name.trim(), icon, color, ts, id],
            )
            .map_err(err)?;
            id
        }
        None => {
            let id = db::new_id("led");
            c.execute(
                "INSERT INTO ledgers (id, name, currency, icon, color, created_at, updated_at)
                 VALUES (?1,?2,'CNY',?3,?4,?5,?5)",
                params![id, input.name.trim(), icon, color, ts],
            )
            .map_err(err)?;
            id
        }
    };
    Ok(id)
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_ledger(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let c = lock(&state)?;
    let total: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM ledgers WHERE deleted_at IS NULL",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    if total <= 1 {
        return Err("至少需要保留一个项目".into());
    }
    let used: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM transactions WHERE ledger_id=?1 AND deleted_at IS NULL",
            params![id],
            |r| r.get(0),
        )
        .map_err(err)?;
    if used > 0 {
        return Err(format!("该项目下还有 {} 笔记录，先处理记录再删除项目", used));
    }
    let ts = db::now_iso();
    c.execute(
        "UPDATE ledgers SET deleted_at=?1, updated_at=?1 WHERE id=?2",
        params![ts, id],
    )
    .map_err(err)?;
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn reveal_data_dir(state: State<'_, AppState>) -> CmdResult<()> {
    std::process::Command::new("explorer.exe")
        .arg(state.data_dir.as_os_str())
        .spawn()
        .map_err(err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().expect("memory db");
        crate::db::init(&conn).expect("schema");
        conn
    }

    #[test]
    fn imports_mixed_dates_amounts_and_creates_categories() {
        let conn = setup();
        let data = "日期,类型,分类,金额,账户,备注\n\
2026/10/2,支出,宠物,58.00,微信支付,猫砂\n\
2026-10-3,收入,兼职,800,支付宝,写稿\n\
2026-10-04,支出,餐饮,\"1,280.50\",信用卡,朋友聚餐\n\
2026-10-05,支出,交通,-12.5,现金,打车\n";
        let result = import_into(&conn, LEDGER_ID, data).expect("import");
        assert_eq!(result.imported, 4);
        assert_eq!(result.skipped, 0);
        assert_eq!(result.created_categories, 1, "宠物 should be auto-created");

        let total: i64 = conn
            .query_row("SELECT SUM(amount_cents) FROM transactions", [], |r| r.get(0))
            .unwrap();
        assert_eq!(total, 5_800 + 80_000 + 128_050 + 1_250);

        let mut stmt = conn
            .prepare("SELECT occurred_on, kind FROM transactions ORDER BY occurred_on")
            .unwrap();
        let rows: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(rows[0].0, "2026-10-02");
        assert_eq!(rows[1].0, "2026-10-03");
        assert_eq!(rows[1].1, "income");
        assert_eq!(rows[3].0, "2026-10-05");
        assert_eq!(rows[3].1, "expense");
    }

    #[test]
    fn skips_rows_without_valid_date_or_amount() {
        let conn = setup();
        let data = "日期,金额\nnot-a-date,12\n2026-10-01,abc\n2026-10-02,9.9\n";
        let result = import_into(&conn, LEDGER_ID, data).expect("import");
        assert_eq!(result.imported, 1);
        assert_eq!(result.skipped, 2);
    }

    #[test]
    fn rejects_csv_without_required_headers() {
        let conn = setup();
        let error = import_into(&conn, LEDGER_ID, "a,b\n1,2\n").unwrap_err();
        assert!(error.contains("日期"), "unexpected error: {error}");
    }
}

