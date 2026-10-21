#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod db;
mod models;

use std::path::PathBuf;
use std::sync::Mutex;
use tauri::Manager;

pub struct AppState {
    pub conn: Mutex<rusqlite::Connection>,
    pub data_dir: PathBuf,
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app.path().app_data_dir().expect("无法定位应用数据目录");
            std::fs::create_dir_all(&data_dir).expect("无法创建应用数据目录");
            let db_path = data_dir.join("miji.db");
            let conn = rusqlite::Connection::open(&db_path).expect("无法打开本地数据库");
            db::init(&conn).expect("无法初始化数据库");
            app.manage(AppState {
                conn: Mutex::new(conn),
                data_dir,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::list_transactions,
            commands::save_transaction,
            commands::delete_transaction,
            commands::month_summary,
            commands::category_breakdown,
            commands::monthly_trend,
            commands::account_balances,
            commands::save_account,
            commands::delete_account,
            commands::save_category,
            commands::delete_category,
            commands::export_csv,
            commands::import_csv,
            commands::list_ledgers,
            commands::save_ledger,
            commands::delete_ledger,
            commands::reveal_data_dir,
        ])
        .run(tauri::generate_context!())
        .expect("蜜记启动失败");
}
