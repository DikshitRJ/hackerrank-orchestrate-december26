//! Runs the migrations in a throwaway database, then logs a case and records and replays a response.
//!
//! Needs `DATABASE_URL` of a role that may create databases; skips otherwise.
//!
//! Imports: `ca_store` (API under test), `sqlx` (database setup and read-back).
//! Functions:
//! - `with_database`: creates a database, runs a test body, drops the database.
//! - `logs_a_case_and_reads_it_back`, `replay_returns_recorded_bytes_and_fails_on_a_miss`: tests.

use ca_core::config::ModelMode;
use ca_store::{ModelCall, ModelRequest, ResponseCache, Store, StoreError};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Runs `body` against a new migrated database and drops it afterwards.
async fn with_database<F, Fut>(name: &str, body: F) -> TestResult
where
    F: FnOnce(PgPool) -> Fut,
    Fut: std::future::Future<Output = TestResult>,
{
    let Ok(url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set: skipping the store test");
        return Ok(());
    };
    let admin = PgPoolOptions::new().max_connections(1).connect(&url).await?;
    let db = format!("store_test_{name}_{}", std::process::id());
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE DATABASE {db}")))
        .execute(&admin)
        .await?;
    let options: PgConnectOptions = url.parse()?;
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options.database(&db))
        .await?;
    let outcome = async {
        ca_store::migrate(&pool).await?;
        ca_store::migrate(&pool).await?;
        body(pool.clone()).await
    }
    .await;
    pool.close().await;
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP DATABASE {db} WITH (FORCE)")))
        .execute(&admin)
        .await?;
    outcome
}

#[tokio::test]
async fn logs_a_case_and_reads_it_back() -> TestResult {
    with_database("log", |pool| async move {
        let store = Store::new(pool.clone());
        let run = store
            .start_run(ModelMode::Replay, &json!({"llm": "gemma4"}), "abc123")
            .await?;
        store.start_case(run, "case_01").await?;
        store
            .log_decision(run, "case_01", "constraint", &json!({"tier": "rule"}))
            .await?;
        store
            .log_decision(
                run,
                "case_01",
                "exclude",
                &json!({"tier": "laya", "confidence": 0.9}),
            )
            .await?;
        store
            .log_tool_call(run, "case_01", "math", &json!({"a": 1}), &json!({"b": 2}), 3)
            .await?;
        let call = ModelCall {
            provider: "ollama".into(),
            model: "gemma4".into(),
            purpose: "narrative".into(),
            request_hash: "h".into(),
            input_tokens: 10,
            output_tokens: 4,
            ms: 7,
            cached: true,
        };
        store.log_model_call(run, "case_01", &call).await?;
        store.finish_case(run, "case_01", None).await?;

        let kinds: Vec<(i32, String, Value)> = sqlx::query_as(
            "SELECT seq, kind, payload FROM run.decisions WHERE run_id = $1 AND case_id = $2 ORDER BY seq",
        )
        .bind(run.0)
        .bind("case_01")
        .fetch_all(&pool)
        .await?;
        assert_eq!(
            kinds.iter().map(|k| (k.0, k.1.as_str())).collect::<Vec<_>>(),
            [(1, "constraint"), (2, "exclude")]
        );
        assert_eq!(kinds[1].2["tier"], "laya");
        let (status, tokens, tools): (String, i64, i64) = sqlx::query_as(
            "SELECT c.status, m.input_tokens + m.output_tokens, \
             (SELECT count(*) FROM run.tool_calls t WHERE t.run_id = c.run_id) \
             FROM run.cases c JOIN run.model_calls m USING (run_id, case_id) WHERE c.run_id = $1",
        )
        .bind(run.0)
        .fetch_one(&pool)
        .await?;
        assert_eq!((status.as_str(), tokens, tools), ("done", 14, 1));
        Ok(())
    })
    .await
}

#[tokio::test]
async fn replay_returns_recorded_bytes_and_fails_on_a_miss() -> TestResult {
    with_database("replay", |pool| async move {
        let request = ModelRequest {
            provider: "ollama".into(),
            model: "gemma4".into(),
            body: json!({"messages": [{"role": "user", "content": "hi"}], "tools": []}),
        };
        let replay = ResponseCache::new(pool.clone(), ModelMode::Replay);
        let miss = replay
            .respond(&request, || async {
                Err::<Vec<u8>, _>(StoreError::Model("called in replay".into()))
            })
            .await;
        assert!(matches!(miss, Err(StoreError::CacheMiss { .. })), "{miss:?}");

        let bytes = b"{ \"b\": 1,  \"a\": 2 }\n\x00\xff".to_vec();
        let live = ResponseCache::new(pool, ModelMode::Live);
        let recorded = live
            .respond(&request, || async { Ok::<_, StoreError>(bytes.clone()) })
            .await?;
        assert!(!recorded.cached);
        let hit = replay
            .respond(&request, || async {
                Err::<Vec<u8>, _>(StoreError::Model("called in replay".into()))
            })
            .await?;
        assert!(hit.cached);
        assert_eq!(hit.bytes, bytes);
        assert_eq!(hit.request_hash, request.hash());
        Ok(())
    })
    .await
}
