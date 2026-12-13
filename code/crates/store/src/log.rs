//! Writes runs, cases, decisions, tool calls and model calls to the `run` schema.
//!
//! Callers must log the entries of one case one after another: `seq` is the last value plus one.
//!
//! Imports: `ca_core` (model mode), `serde_json` (payloads), `sqlx` (Postgres).
//! Exports: [`Store`], [`RunId`], [`ModelCall`].
//! Functions: `Store::new`, `start_run`, `start_case`, `finish_case`, `log_decision`,
//! `log_tool_call`, `log_model_call`.

use crate::StoreError;
use ca_core::config::ModelMode;
use serde_json::Value;
use sqlx::PgPool;
use std::collections::BTreeMap;

/// Key of one row of `run.runs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RunId(pub i64);

/// Usage record of one model call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelCall {
    /// Provider name, for example `ollama`.
    pub provider: String,
    /// Model name.
    pub model: String,
    /// What the call was for, for example `narrative`.
    pub purpose: String,
    /// [`crate::ModelRequest::hash`] of the request.
    pub request_hash: String,
    /// Tokens sent.
    pub input_tokens: i64,
    /// Tokens received.
    pub output_tokens: i64,
    /// Duration in milliseconds.
    pub ms: i64,
    /// `true` when the response came from the cache.
    pub cached: bool,
}

/// Next `seq` of a case in one of the log tables.
macro_rules! next_seq {
    ($table:literal) => {
        concat!(
            "(SELECT COALESCE(MAX(seq), 0) + 1 FROM ",
            $table,
            " WHERE run_id = $1 AND case_id = $2)"
        )
    };
}

/// Writer of the `run` schema.
#[derive(Debug, Clone)]
pub struct Store {
    pool: PgPool,
}

impl Store {
    /// Wraps a pool of a role that may write the `run` schema.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Replaces the verdicts for one evaluation run in a transaction.
    ///
    /// Returns a database error if any verdict cannot be written.
    pub async fn save_verdicts(
        &self,
        run: RunId,
        verdicts: &BTreeMap<String, (&str, String, Value)>,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        // Serialize replacements for the same run without requiring write access to run.runs.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('eval.verdicts', $1))")
            .bind(run.0)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM eval.verdicts WHERE run_id = $1")
            .bind(run.0)
            .execute(&mut *tx)
            .await?;
        for (case, (status, reason, checks)) in verdicts {
            sqlx::query(
                "INSERT INTO eval.verdicts (run_id, case_id, verdict, reason, checks)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(run.0)
            .bind(case)
            .bind(status)
            .bind(reason)
            .bind(checks)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Records a new run.
    ///
    /// # Arguments
    /// * `mode` - live or replay.
    /// * `model_config` - endpoint and model names. It must not contain API keys.
    /// * `git_commit` - code version.
    ///
    /// # Returns
    /// The new run's key.
    ///
    /// # Errors
    /// [`StoreError::Postgres`] on a database failure.
    pub async fn start_run(
        &self,
        mode: ModelMode,
        model_config: &Value,
        git_commit: &str,
    ) -> Result<RunId, StoreError> {
        let mode = match mode {
            ModelMode::Live => "live",
            ModelMode::Replay => "replay",
        };
        let id = sqlx::query_scalar(
            "INSERT INTO run.runs (mode, model_config, git_commit) VALUES ($1, $2, $3) RETURNING run_id",
        )
        .bind(mode)
        .bind(model_config)
        .bind(git_commit)
        .fetch_one(&self.pool)
        .await?;
        Ok(RunId(id))
    }

    /// Records that a case started.
    ///
    /// # Errors
    /// [`StoreError::Postgres`], also when the case already exists in this run.
    pub async fn start_case(&self, run: RunId, case_id: &str) -> Result<(), StoreError> {
        sqlx::query("INSERT INTO run.cases (run_id, case_id, status) VALUES ($1, $2, 'running')")
            .bind(run.0)
            .bind(case_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Closes a case as `done`, or as `failed` when an error message is given.
    ///
    /// # Errors
    /// [`StoreError::Postgres`] on a database failure.
    pub async fn finish_case(
        &self,
        run: RunId,
        case_id: &str,
        error: Option<&str>,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "UPDATE run.cases SET status = CASE WHEN $3::text IS NULL THEN 'done' ELSE 'failed' END, \
             finished_at = now(), error = $3 WHERE run_id = $1 AND case_id = $2",
        )
        .bind(run.0)
        .bind(case_id)
        .bind(error)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Appends one decision of a case.
    ///
    /// # Arguments
    /// * `kind` - what was decided.
    /// * `payload` - tier, answer, confidence and cited records.
    ///
    /// # Errors
    /// [`StoreError::Postgres`], also when the case was not started.
    pub async fn log_decision(
        &self,
        run: RunId,
        case_id: &str,
        kind: &str,
        payload: &Value,
    ) -> Result<(), StoreError> {
        sqlx::query(concat!(
            "INSERT INTO run.decisions (run_id, case_id, seq, kind, payload) VALUES ($1, $2, ",
            next_seq!("run.decisions"),
            ", $3, $4)"
        ))
        .bind(run.0)
        .bind(case_id)
        .bind(kind)
        .bind(payload)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Appends one tool call of a case with its input, output and duration.
    ///
    /// # Errors
    /// [`StoreError::Postgres`], also when the case was not started.
    pub async fn log_tool_call(
        &self,
        run: RunId,
        case_id: &str,
        tool: &str,
        input: &Value,
        output: &Value,
        ms: i64,
    ) -> Result<(), StoreError> {
        sqlx::query(concat!(
            "INSERT INTO run.tool_calls (run_id, case_id, seq, tool, input, output, ms) VALUES ($1, $2, ",
            next_seq!("run.tool_calls"),
            ", $3, $4, $5, $6)"
        ))
        .bind(run.0)
        .bind(case_id)
        .bind(tool)
        .bind(input)
        .bind(output)
        .bind(ms)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Appends one model call of a case.
    ///
    /// # Errors
    /// [`StoreError::Postgres`], also when the case was not started.
    pub async fn log_model_call(
        &self,
        run: RunId,
        case_id: &str,
        call: &ModelCall,
    ) -> Result<(), StoreError> {
        sqlx::query(concat!(
            "INSERT INTO run.model_calls (run_id, case_id, seq, provider, model, purpose, request_hash, \
             input_tokens, output_tokens, ms, cached) VALUES ($1, $2, ",
            next_seq!("run.model_calls"),
            ", $3, $4, $5, $6, $7, $8, $9, $10)"
        ))
        .bind(run.0)
        .bind(case_id)
        .bind(&call.provider)
        .bind(&call.model)
        .bind(&call.purpose)
        .bind(&call.request_hash)
        .bind(call.input_tokens)
        .bind(call.output_tokens)
        .bind(call.ms)
        .bind(call.cached)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
