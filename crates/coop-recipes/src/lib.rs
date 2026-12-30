//! Shared workflow hop recipes — journey *what* (not *when*).
//!
//! Structured with Clean Architecture layers:
//! - [`domain`] — value objects, invariants, and outcome/schema rules
//! - [`application`] — `StaticCatalog`, `SequenceResolver`, `BriefingEngine`
//! - [`infrastructure`] — MCP envelope extraction/classification & reference tables
//! - [`procurement`] — built-in procurement recipe catalog & rule presets
//!
//! Root-level helpers keep default-wired procurement/MCP ergonomics for `coop-temporal` and `coop-a2a`.
//!
//! Source of truth: [WORKFLOWS.md](../../docs/WORKFLOWS.md).

use anyhow::Result;
use serde_json::Value;

pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod procurement;

pub use application::{parse_hops, BriefingEngine, BriefingRules, SequenceResolver, StaticCatalog};
pub use domain::{
    build_tool_args_with_rules, derive_run_state, quality_report, summarize_hops, ArgRules,
    FieldAliasRule, FieldRename, ForeachSpec, HopQuality, HopStatus, QualityCounts,
    RecipeDefinition, RecipeMeta, RecipeSpec, ResolvedSequence, RunState, SequenceHop, ToolSchema,
    FOREACH_CAP,
};
pub use infrastructure::{
    classify_payload, extract_data_items, hop_is_error, hops_summary_json, item_arg_value,
    item_arg_value_with_aliases, mcp_tool_payload, search_result_empty, tenant_from_data,
    SuffixNameNormalizer, TableCountryResolver,
};
pub use procurement::{
    capability_journey, contract_pipeline_close, contract_pipeline_draft,
    contract_pipeline_negotiate, events, mcp_lindle_pull_core, mcp_lindle_signal_core,
    mcp_pull_push, risk_renewal_market_scan, tenant_concentration, tenant_obligation_audit,
    tenant_renewal_watch, tenant_supplier_risk, PROCUREMENT_RECIPES,
};

fn default_catalog() -> StaticCatalog<'static> {
    procurement::catalog()
}

fn default_briefing() -> BriefingEngine {
    BriefingEngine::with_rules(procurement::rules::briefing_rules())
}

// ── Default-wired facade functions (procurement backward compatibility) ──────

pub fn stage_for(event: &str) -> Option<Vec<SequenceHop>> {
    default_catalog().stage_for(event)
}

pub fn next_event(event: &str) -> Option<String> {
    default_catalog().next_event(event)
}

pub fn domain_of(event: &str) -> Option<String> {
    default_catalog().domain_of(event)
}

pub fn category_of(event: &str) -> Option<String> {
    default_catalog().category_of(event)
}

pub fn event_names() -> &'static [&'static str] {
    events::all()
}

pub fn resolve_sequence(payload: &Value) -> Result<ResolvedSequence> {
    let catalog = default_catalog();
    SequenceResolver::new(&catalog).resolve(payload)
}

pub fn build_tool_args(
    schema: Option<&ToolSchema>,
    shared: &Value,
    item: Option<&Value>,
) -> Result<Value, String> {
    build_tool_args_with_rules(schema, shared, item, &procurement::rules::arg_rules())
}

pub fn apply_prior_briefing(keys: &[String], args: &mut Value, prior: &[Value]) {
    default_briefing().apply(keys, args, prior);
}

pub fn tender_query_from_prior(prior: &[Value]) -> Option<String> {
    default_briefing().join_names_from_prior(prior)
}

pub fn dominant_country_from_prior(prior: &[Value]) -> Option<String> {
    default_briefing().dominant_country_from_prior(prior)
}

pub fn industry_from_prior(prior: &[Value]) -> Option<String> {
    default_briefing().primary_category_from_prior(prior)
}

pub fn covered_country_name(country: &str, prior: &[Value]) -> Option<String> {
    default_briefing().covered_country_name(country, prior)
}

pub fn country_for_supplier(name: &str, prior: &[Value]) -> Option<String> {
    default_briefing().country_for_entity(name, prior)
}

pub fn industry_for_supplier(name: &str, prior: &[Value]) -> Option<String> {
    default_briefing().category_for_entity(name, prior)
}

pub fn industry_fallback_query(
    item: Option<&Value>,
    prior: &[Value],
    current_query: Option<&str>,
) -> Option<String> {
    default_briefing().fallback_category_query(item, prior, current_query)
}

pub fn short_supplier_query(name: &str) -> Option<String> {
    SuffixNameNormalizer::default().short_name(name)
}
