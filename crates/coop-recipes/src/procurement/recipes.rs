//! Procurement hop recipes — signals, capability journey, tenant scenarios, and contract stages.

use crate::domain::SequenceHop;
use crate::procurement::agents::{
    EXA, LINDLE_HTTP, MAS, MCP_ENTERPRISE_PROC, MCP_LINDLE, MCP_ZAVORA_PROC, MCP_ZAVORA_SUPPLIER,
};

// ── Signals ────────────────────────────────────────────────────────────────

/// Signal pull: supplier catalog + high-risk suppliers + renewing contracts.
pub fn mcp_lindle_signal_core() -> Vec<SequenceHop> {
    vec![
        SequenceHop::cmd("1.signal.suppliers", MCP_LINDLE, "list-all-suppliers"),
        SequenceHop::cmd("1.signal.risk", MCP_LINDLE, "top-risk-suppliers"),
        SequenceHop::cmd("1.signal.renewals", MCP_LINDLE, "renewal-impact-analysis"),
    ]
}

/// Broader graph context (optional journeys).
pub fn mcp_lindle_pull_core() -> Vec<SequenceHop> {
    vec![
        SequenceHop::cmd("0.pull.suppliers", MCP_LINDLE, "list-all-suppliers"),
        SequenceHop::cmd("0.pull.renewals", MCP_LINDLE, "renewal-impact-analysis"),
        SequenceHop::cmd(
            "0.pull.concentration",
            MCP_LINDLE,
            "supplier-concentration-analysis",
        ),
    ]
}

/// Lindle signals → Exa web search per risky supplier.
pub fn mcp_pull_push() -> Vec<SequenceHop> {
    let mut hops = mcp_lindle_signal_core();
    hops.push(SequenceHop::foreach(
        "2.market.search",
        EXA,
        "web_search_exa",
        "1.signal.risk",
        "query",
        "supplier_name",
    ));
    hops
}

/// Risk & renewal market scan: requires `mcp-lindle` + `exa` (no MAS).
pub fn risk_renewal_market_scan() -> Vec<SequenceHop> {
    mcp_pull_push()
}

// ── Capability ─────────────────────────────────────────────────────────────

/// Lindle MCP pull → per-supplier Exa web search, then MAS / Lindle HTTP hops.
///
/// MCP agents must be connected on fleet `procurement` (`mcp-lindle`, `exa`).
pub fn capability_journey() -> Vec<SequenceHop> {
    let mut hops = mcp_pull_push();
    hops.extend([
        SequenceHop::cmd("2.analyze.investigate", LINDLE_HTTP, "investigate.execute"),
        SequenceHop::cmd("2.analyze.correlate", LINDLE_HTTP, "correlate.execute"),
        SequenceHop::cmd("2.analyze.finance", MAS, "finance.read"),
        SequenceHop::cmd("3.decide", MAS, "vote"),
        SequenceHop::cmd("4.negotiate.mas", MAS, "negotiate.execute"),
        SequenceHop::cmd("4.negotiate.lindle", LINDLE_HTTP, "lindle.negotiate"),
        SequenceHop::cmd("5.act.contract_request", LINDLE_HTTP, "contract.request"),
        SequenceHop::cmd("6.audit.runs", LINDLE_HTTP, "runs.read"),
    ]);
    hops
}

// ── Tenant scenarios ───────────────────────────────────────────────────────

/// Renewals → Exa web search per renewing supplier → RFQ/budget → Zavora RFQ.
/// Write hops (`generate_rfq`, `rfq_create`) require `dry_run` or `allow_writes: true`.
pub fn tenant_renewal_watch() -> Vec<SequenceHop> {
    vec![
        SequenceHop::cmd("1.renewals", MCP_LINDLE, "renewal-impact-analysis"),
        SequenceHop::cmd("2.contracts", MCP_LINDLE, "list-all-contracts"),
        SequenceHop::cmd("3.obligations", MCP_LINDLE, "obligation-status-check"),
        SequenceHop::foreach(
            "4.search",
            EXA,
            "web_search_exa",
            "1.renewals",
            "query",
            "supplier_name",
        ),
        SequenceHop::cmd("5.policy", MCP_ENTERPRISE_PROC, "search_policy"),
        SequenceHop::cmd("6.budget", MCP_ENTERPRISE_PROC, "check_budget_availability"),
        SequenceHop::write_cmd("7.rfq_doc", MCP_ENTERPRISE_PROC, "generate_rfq"),
        SequenceHop::write_cmd("8.rfq_sandbox", MCP_ZAVORA_PROC, "rfq_create"),
    ]
}

/// Risky suppliers → fan-out vendor risk → enterprise/SRM → Exa search per name.
pub fn tenant_supplier_risk() -> Vec<SequenceHop> {
    vec![
        SequenceHop::cmd("1.suppliers", MCP_LINDLE, "list-all-suppliers"),
        SequenceHop::cmd("2.top_risk", MCP_LINDLE, "top-risk-suppliers"),
        SequenceHop::foreach(
            "3.vendor_risk",
            MCP_LINDLE,
            "vendor-risk-analysis",
            "2.top_risk",
            "vendor_name",
            "supplier_name",
        ),
        SequenceHop::cmd("4.assess", MCP_ENTERPRISE_PROC, "assess_supplier_risk"),
        SequenceHop::cmd("5.policy", MCP_ENTERPRISE_PROC, "search_policy"),
        SequenceHop::cmd("6.scorecard", MCP_ZAVORA_SUPPLIER, "scorecard"),
        SequenceHop::cmd("7.sources", MCP_ZAVORA_SUPPLIER, "find_item_sources"),
        SequenceHop::foreach(
            "8.search",
            EXA,
            "web_search_exa",
            "2.top_risk",
            "query",
            "supplier_name",
        ),
    ]
}

/// Concentration → Exa web search per risk name → enterprise + Zavora spend.
pub fn tenant_concentration() -> Vec<SequenceHop> {
    vec![
        SequenceHop::cmd("1.suppliers", MCP_LINDLE, "list-all-suppliers"),
        SequenceHop::cmd(
            "2.concentration",
            MCP_LINDLE,
            "supplier-concentration-analysis",
        ),
        SequenceHop::cmd("3.risk", MCP_LINDLE, "top-risk-suppliers"),
        SequenceHop::foreach(
            "4.search",
            EXA,
            "web_search_exa",
            "3.risk",
            "query",
            "supplier_name",
        ),
        SequenceHop::cmd("5.spend_cat", MCP_ENTERPRISE_PROC, "spend_by_category"),
        SequenceHop::cmd("6.spend_z", MCP_ZAVORA_PROC, "spend_analysis"),
        SequenceHop::cmd("7.sources", MCP_ZAVORA_SUPPLIER, "find_item_sources"),
    ]
}

/// Contract/invoice/obligation spine → fan-out deps → policy → Zavora spend.
pub fn tenant_obligation_audit() -> Vec<SequenceHop> {
    vec![
        SequenceHop::cmd("1.contracts", MCP_LINDLE, "list-all-contracts"),
        SequenceHop::cmd("2.invoices", MCP_LINDLE, "list-all-invoices"),
        SequenceHop::cmd("3.obligations", MCP_LINDLE, "obligation-status-check"),
        SequenceHop::foreach(
            "4.deps",
            MCP_LINDLE,
            "contract-dependency-lookup",
            "1.contracts",
            "contract_id",
            "id",
        ),
        SequenceHop::cmd("5.policy", MCP_ENTERPRISE_PROC, "search_policy"),
        SequenceHop::cmd("6.suppliers_z", MCP_ZAVORA_PROC, "supplier_list"),
        SequenceHop::cmd("7.spend_z", MCP_ZAVORA_PROC, "spend_analysis"),
        SequenceHop::cmd("8.srm", MCP_ZAVORA_SUPPLIER, "list_suppliers"),
    ]
}

// ── Contract pipeline ──────────────────────────────────────────────────────

pub fn contract_pipeline_draft() -> Vec<SequenceHop> {
    vec![
        SequenceHop::cmd("1", LINDLE_HTTP, "contract.request"),
        SequenceHop::cmd("2", LINDLE_HTTP, "contract.draft"),
        SequenceHop::cmd("3", LINDLE_HTTP, "contract.dpa"),
        SequenceHop::gate("4", "human.review_drafts"),
    ]
}

pub fn contract_pipeline_negotiate() -> Vec<SequenceHop> {
    vec![
        SequenceHop::cmd("1", MAS, "negotiate.execute"),
        SequenceHop::cmd("2", LINDLE_HTTP, "lindle.negotiate"),
        SequenceHop::gate("3", "human.approve_terms"),
    ]
}

pub fn contract_pipeline_close() -> Vec<SequenceHop> {
    vec![
        SequenceHop::cmd("1", MAS, "vote"),
        SequenceHop::cmd("2", MAS, "vote"),
        SequenceHop::gate("3", "human.legal_approval"),
        SequenceHop::gate("4", "human.signature"),
    ]
}
