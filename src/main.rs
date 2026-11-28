use std::sync::Arc;

use rocket::get;
use rocket::response::Debug;
use rocket::routes;
use rocket::serde::json::Json;
use rocket::State;
use serde::{Deserialize, Serialize};

use ironcalc::base::{Model, UserModel};

use sqlx::mysql::MySqlPool;
use sqlx::Row;

#[derive(Serialize, Deserialize, Clone, Debug)]
struct SheetRecord {
    hash: String,
    name: String,
    csv: String,
}

struct AppState {
    ironcalc_url: String,
    pool: MySqlPool,
}

async fn fetch_list(ironcalc_url: &str) -> Result<Vec<String>, String> {
    let url = format!("{ironcalc_url}/api/list");
    let resp = reqwest::get(&url)
        .await
        .map_err(|e| format!("list request: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("list endpoint returned {}", resp.status()));
    }
    let text = resp.text().await.map_err(|e| format!("list body: {e}"))?;
    Ok(text
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect())
}

async fn fetch_model(ironcalc_url: &str, hash: &str) -> Result<Vec<u8>, String> {
    let url = format!("{ironcalc_url}/api/model/{hash}");
    let resp = reqwest::get(&url)
        .await
        .map_err(|e| format!("model request: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("model endpoint returned {}", resp.status()));
    }
    resp.bytes()
        .await
        .map(|b| b.to_vec())
        .map_err(|e| format!("model body: {e}"))
}

fn convert_xlsx(hash: &str, bytes: &[u8]) -> Result<Vec<SheetRecord>, String> {
    let model = Model::from_bytes(bytes, "en").map_err(|e| format!("model parse: {e}"))?;
    let mut um = UserModel::from_model(model);
    um.evaluate();

    let names = um.get_model().workbook.get_worksheet_names();
    let mut out = Vec::new();
    for (idx, name) in names.iter().enumerate() {
        let ws = um
            .get_model()
            .workbook
            .worksheet(idx as u32)
            .map_err(|e| format!("worksheet {idx}: {e}"))?;
        let dim = ws.dimension();
        let mut rows: Vec<Vec<String>> = Vec::new();
        for row in dim.min_row..=dim.max_row {
            let mut cells = Vec::new();
            for col in dim.min_column..=dim.max_column {
                cells.push(
                    um.get_formatted_cell_value(idx as u32, row, col)
                        .unwrap_or_default(),
                );
            }
            rows.push(cells);
        }
        out.push(SheetRecord {
            hash: hash.to_string(),
            name: name.clone(),
            csv: rows_to_csv(&rows),
        });
    }
    Ok(out)
}

fn rows_to_csv(rows: &[Vec<String>]) -> String {
    let mut wtr = csv::WriterBuilder::new().from_writer(Vec::new());
    for row in rows {
        if let Err(e) = wtr.write_record(row) {
            eprintln!("csv write error: {e}");
        }
    }
    if let Err(e) = wtr.flush() {
        eprintln!("csv flush error: {e}");
    }
    let buf = wtr.into_inner().map_err(|_| ()).unwrap_or_default();
    String::from_utf8(buf).unwrap_or_default()
}

async fn cache_get(pool: &MySqlPool, hash: &str) -> Result<Option<Vec<SheetRecord>>, String> {
    let row = sqlx::query("SELECT data FROM ironcalc_dump WHERE hash = ?")
        .bind(hash)
        .fetch_optional(pool)
        .await
        .map_err(|e| format!("cache select: {e}"))?;
    match row {
        Some(r) => {
            let data: String = r
                .try_get("data")
                .map_err(|e| format!("cache column: {e}"))?;
            serde_json::from_str(&data)
                .map(Some)
                .map_err(|e| format!("cache json: {e}"))
        }
        None => Ok(None),
    }
}

async fn cache_put(pool: &MySqlPool, hash: &str, records: &[SheetRecord]) -> Result<(), String> {
    let data = serde_json::to_string(records).map_err(|e| format!("cache serialize: {e}"))?;
    sqlx::query(
        "INSERT INTO ironcalc_dump (hash, data) VALUES (?, ?) \
         ON DUPLICATE KEY UPDATE data = VALUES(data)",
    )
    .bind(hash)
    .bind(&data)
    .execute(pool)
    .await
    .map_err(|e| format!("cache insert: {e}"))?;
    Ok(())
}

async fn load_hash(out: &mut Vec<SheetRecord>, pool: &MySqlPool, ironcalc_url: &str, hash: &str) {
    match cache_get(pool, hash).await {
        Ok(Some(recs)) if !recs.is_empty() => {
            out.extend(recs);
            return;
        }
        Ok(_) => { /* absent or empty cache: fall through to store */ }
        Err(e) => eprintln!("cache read failed for {hash}: {e} — falling through to store"),
    }
    match fetch_model(ironcalc_url, hash).await {
        Ok(bytes) => match convert_xlsx(hash, &bytes) {
            Ok(recs) if !recs.is_empty() => {
                if let Err(e) = cache_put(pool, hash, &recs).await {
                    eprintln!("cache write failed for {hash}: {e}");
                }
                out.extend(recs);
            }
            Ok(_) => eprintln!("convert produced no sheets for {hash} — not caching"),
            Err(e) => eprintln!("convert failed for {hash}: {e}"),
        },
        Err(e) => eprintln!("fetch failed for {hash}: {e}"),
    }
}

#[get("/api/list")]
async fn api_list(state: &State<Arc<AppState>>) -> Result<Json<Vec<SheetRecord>>, Debug<String>> {
    let hashes = fetch_list(&state.ironcalc_url)
        .await
        .map_err(|e| Debug(e.into()))?;
    let mut out = Vec::new();
    for hash in hashes {
        load_hash(&mut out, &state.pool, &state.ironcalc_url, &hash).await;
    }
    Ok(Json(out))
}

#[get("/api/spreadsheet/<hash>")]
async fn api_spreadsheet(
    hash: String,
    state: &State<Arc<AppState>>,
) -> Result<Json<Vec<SheetRecord>>, Debug<String>> {
    let mut out = Vec::new();
    load_hash(&mut out, &state.pool, &state.ironcalc_url, &hash).await;
    Ok(Json(out))
}

#[rocket::main]
async fn main() -> Result<(), rocket::Error> {
    let ironcalc_url = std::env::var("IRONCALC_URL")
        .unwrap_or_else(|_| "http://server.ironcalc.svc.cluster.local:8000".to_string());
    let db_url = std::env::var("DATABASE_URL").expect("DATABASE_URL (MariaDB DSN) must be set");
    let pool = MySqlPool::connect(&db_url)
        .await
        .expect("failed to connect to MariaDB");

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS ironcalc_dump ( \
            hash VARCHAR(64) PRIMARY KEY, \
            data JSON NOT NULL, \
            updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP \
        )",
    )
    .execute(&pool)
    .await
    .expect("failed to create ironcalc_dump table");

    let state = Arc::new(AppState { ironcalc_url, pool });
    let _ = rocket::build()
        .manage(state)
        .mount("/", routes![api_list, api_spreadsheet])
        .launch()
        .await?;
    Ok(())
}
