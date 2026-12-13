//! The campaign agent: per-case loop, constraint cascade, narrative writer and validators.
//!
//! The engine decides every number. The decision model and the LLM only resolve creative
//! requirements and unbound sentences, and write the text fields; validators reject any number
//! or record ID that is not in the fact pack, and templates replace rejected drafts.
//!
//! Exports:
//! - [`adversarial`]: LLM review of sampled cases against the engine plan.
//! - [`run`]: [`run::plan_case`] and [`run::Models`].
//! - [`facts`]: engine analysis and the fact pack.
//! - [`row`]: deterministic output parts and templates.
//! - [`narrative`]: the LLM writer.
//! - [`constraints`]: the rules, Laya and LLM cascade.
//! - [`extract`]: LLM extraction of the constraints in unparsed request sentences.
//! - [`llm`]: rig client, response cache and usage records.
//! - [`validate`]: number and ID checks.
//! - [`recordings`]: file recordings of decision-model replies.

pub mod adversarial;
pub mod constraints;
pub mod extract;
pub mod facts;
pub mod llm;
pub mod narrative;
pub mod recordings;
pub mod row;
pub mod run;
pub mod validate;
