use serde::{Deserialize, Serialize};

#[derive(Serialize, Clone)]
pub struct Ledger {
    pub id: String,
    pub name: String,
    pub currency: String,
    pub icon: String,
    pub color: String,
}

#[derive(Serialize, Clone)]
pub struct LedgerStat {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color: String,
    pub tx_count: i64,
    pub expense_cents: i64,
    pub income_cents: i64,
    pub last_date: String,
}

#[derive(Deserialize)]
pub struct LedgerInput {
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub color: String,
}

#[derive(Serialize, Clone)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub icon: String,
    pub color: String,
    pub initial_balance_cents: i64,
    pub sort: i64,
}

#[derive(Serialize, Clone)]
pub struct AccountBalance {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub icon: String,
    pub color: String,
    pub balance_cents: i64,
}

#[derive(Serialize, Clone)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub icon: String,
    pub color: String,
    pub sort: i64,
    pub usage: i64,
}

#[derive(Serialize, Clone)]
pub struct Tx {
    pub id: String,
    pub kind: String,
    pub amount_cents: i64,
    pub occurred_on: String,
    pub note: String,
    pub category_id: String,
    pub category_name: String,
    pub category_icon: String,
    pub category_color: String,
    pub account_id: String,
    pub account_name: String,
    pub ledger_id: String,
    pub ledger_name: String,
    pub created_at: String,
}

#[derive(Deserialize)]
pub struct TxInput {
    pub id: Option<String>,
    #[serde(default)]
    pub ledger_id: String,
    pub kind: String,
    pub amount_cents: i64,
    pub occurred_on: String,
    #[serde(default)]
    pub note: String,
    pub category_id: String,
    pub account_id: String,
}

#[derive(Deserialize)]
pub struct AccountInput {
    pub id: Option<String>,
    pub name: String,
    pub kind: String,
    pub icon: String,
    pub color: String,
    #[serde(default)]
    pub initial_balance_cents: i64,
}

#[derive(Deserialize)]
pub struct CategoryInput {
    pub id: Option<String>,
    pub name: String,
    pub kind: String,
    pub icon: String,
    pub color: String,
}

#[derive(Serialize)]
pub struct Summary {
    pub expense_cents: i64,
    pub income_cents: i64,
    pub count: i64,
}

#[derive(Serialize)]
pub struct BreakdownItem {
    pub category_id: String,
    pub name: String,
    pub icon: String,
    pub color: String,
    pub amount_cents: i64,
}

#[derive(Serialize)]
pub struct TrendPoint {
    pub month: String,
    pub expense_cents: i64,
    pub income_cents: i64,
}

#[derive(Serialize)]
pub struct Bootstrap {
    pub ledger: Ledger,
    pub ledgers: Vec<LedgerStat>,
    pub accounts: Vec<Account>,
    pub categories: Vec<Category>,
    pub today: String,
    pub version: String,
    pub data_dir: String,
}

#[derive(Serialize, Debug)]
pub struct ImportResult {
    pub imported: i64,
    pub skipped: i64,
    pub created_categories: i64,
    pub created_accounts: i64,
}
