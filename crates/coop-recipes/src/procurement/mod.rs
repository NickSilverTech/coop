//! Procurement recipe catalog, event identifiers, agent ids, and rule presets.

pub mod recipes;

use crate::application::StaticCatalog;
use crate::domain::RecipeDefinition;

pub use recipes::{
    capability_journey, contract_pipeline_close, contract_pipeline_draft,
    contract_pipeline_negotiate, mcp_lindle_pull_core, mcp_lindle_signal_core, mcp_pull_push,
    risk_renewal_market_scan, tenant_concentration, tenant_obligation_audit, tenant_renewal_watch,
    tenant_supplier_risk,
};

/// Canonical target agent ids referenced by procurement recipes.
pub mod agents {
    pub const EXA: &str = "exa";
    pub const LINDLE_HTTP: &str = "agents-http";
    pub const MAS: &str = "mas";
    pub const MCP_LINDLE: &str = "mcp-lindle";
    pub const PIPEWORX: &str = "pipeworx";
    pub const MCP_ENTERPRISE_PROC: &str = "mcp-enterprise-proc";
    pub const MCP_ZAVORA_PROC: &str = "mcp-zavora-proc";
    pub const MCP_ZAVORA_SUPPLIER: &str = "mcp-zavora-supplier";
}

/// Procurement domain event identifiers.
pub mod events {
    pub const CAPABILITY_JOURNEY: &str = "capability.journey";
    pub const RISK_RENEWAL_MARKET_SCAN: &str = "risk.renewal.market_scan";
    pub const TENANT_RENEWAL_WATCH: &str = "tenant.renewal_watch";
    pub const TENANT_SUPPLIER_RISK: &str = "tenant.supplier_risk";
    pub const TENANT_CONCENTRATION: &str = "tenant.concentration";
    pub const TENANT_OBLIGATION_AUDIT: &str = "tenant.obligation_audit";
    pub const CONTRACT_PIPELINE_DRAFT: &str = "contract.pipeline.draft";
    pub const CONTRACT_PIPELINE_NEGOTIATE: &str = "contract.pipeline.negotiate";
    pub const CONTRACT_PIPELINE_CLOSE: &str = "contract.pipeline.close";

    pub fn all() -> &'static [&'static str] {
        &[
            CAPABILITY_JOURNEY,
            RISK_RENEWAL_MARKET_SCAN,
            TENANT_RENEWAL_WATCH,
            TENANT_SUPPLIER_RISK,
            TENANT_CONCENTRATION,
            TENANT_OBLIGATION_AUDIT,
            CONTRACT_PIPELINE_DRAFT,
            CONTRACT_PIPELINE_NEGOTIATE,
            CONTRACT_PIPELINE_CLOSE,
        ]
    }
}

/// Procurement-specific domain metadata, arg-shaping rules, and briefing presets.
pub mod rules {
    use crate::application::BriefingRules;
    use crate::domain::{ArgRules, FieldAliasRule, FieldRename};

    pub const DOMAIN: &str = "procurement";

    pub mod categories {
        pub const SIGNALS: &str = "signals";
        pub const CAPABILITY: &str = "capability";
        pub const TENANT_SCENARIO: &str = "tenant_scenario";
        pub const CONTRACT_PIPELINE: &str = "contract_pipeline";
    }

    pub fn arg_rules() -> ArgRules {
        ArgRules {
            internal_keys: &["prior_hops", "tenant_id", "tenantId", "tenant"],
            renames: &[FieldRename {
                from: "days_ahead",
                to: "days",
            }],
            required_aliases: &[
                FieldAliasRule {
                    field: "vendor_name",
                    aliases: &["supplier_name", "name", "title"],
                },
                FieldAliasRule {
                    field: "supplier_id",
                    aliases: &["id", "supplier_name", "name"],
                },
                FieldAliasRule {
                    field: "contract_id",
                    aliases: &["id"],
                },
                FieldAliasRule {
                    field: "supplier_name",
                    aliases: &["vendor_name", "name"],
                },
            ],
        }
    }

    pub fn briefing_rules() -> BriefingRules {
        BriefingRules {
            name_fields: &["supplier_name", "vendor_name", "name"],
            industry_fields: &["industry", "category", "sector"],
            country_field: "country",
            query_target_key: "query",
            entity_target_key: "supplier_name",
            category_target_key: "category",
            max_query_names: 3,
            item_source_keys: &["item_id", "sku"],
        }
    }
}

use rules::{categories, DOMAIN};

const fn recipe(
    event: &'static str,
    category: &'static str,
    next_event: Option<&'static str>,
    build: fn() -> Vec<crate::domain::SequenceHop>,
) -> RecipeDefinition {
    RecipeDefinition {
        event,
        aliases: &[],
        domain: DOMAIN,
        category,
        next_event,
        build,
    }
}

/// Declarative procurement recipe table.
pub const PROCUREMENT_RECIPES: &[RecipeDefinition] = &[
    recipe(
        events::RISK_RENEWAL_MARKET_SCAN,
        categories::SIGNALS,
        None,
        risk_renewal_market_scan,
    ),
    recipe(
        events::CAPABILITY_JOURNEY,
        categories::CAPABILITY,
        None,
        capability_journey,
    ),
    recipe(
        events::TENANT_RENEWAL_WATCH,
        categories::TENANT_SCENARIO,
        None,
        tenant_renewal_watch,
    ),
    recipe(
        events::TENANT_SUPPLIER_RISK,
        categories::TENANT_SCENARIO,
        None,
        tenant_supplier_risk,
    ),
    recipe(
        events::TENANT_CONCENTRATION,
        categories::TENANT_SCENARIO,
        None,
        tenant_concentration,
    ),
    recipe(
        events::TENANT_OBLIGATION_AUDIT,
        categories::TENANT_SCENARIO,
        None,
        tenant_obligation_audit,
    ),
    recipe(
        events::CONTRACT_PIPELINE_DRAFT,
        categories::CONTRACT_PIPELINE,
        Some(events::CONTRACT_PIPELINE_NEGOTIATE),
        contract_pipeline_draft,
    ),
    recipe(
        events::CONTRACT_PIPELINE_NEGOTIATE,
        categories::CONTRACT_PIPELINE,
        Some(events::CONTRACT_PIPELINE_CLOSE),
        contract_pipeline_negotiate,
    ),
    recipe(
        events::CONTRACT_PIPELINE_CLOSE,
        categories::CONTRACT_PIPELINE,
        None,
        contract_pipeline_close,
    ),
];

/// Convenience builder returning procurement's [`StaticCatalog`].
pub const fn catalog() -> StaticCatalog<'static> {
    StaticCatalog::new(PROCUREMENT_RECIPES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipes_are_grouped_by_domain_and_category() {
        let cat = catalog();
        assert_eq!(cat.by_domain(DOMAIN).len(), 9);
        assert_eq!(cat.by_category(categories::SIGNALS).len(), 1);
        assert_eq!(cat.by_category(categories::CAPABILITY).len(), 1);
        assert_eq!(cat.by_category(categories::TENANT_SCENARIO).len(), 4);
        assert_eq!(cat.by_category(categories::CONTRACT_PIPELINE).len(), 3);
    }

    #[test]
    fn transitions_resolve_declaratively() {
        let cat = catalog();
        assert_eq!(cat.category_of("capability.journey.basic"), None);
        assert_eq!(
            cat.domain_of(events::CONTRACT_PIPELINE_DRAFT).as_deref(),
            Some(DOMAIN)
        );
        assert_eq!(
            cat.next_event(events::CONTRACT_PIPELINE_DRAFT).as_deref(),
            Some(events::CONTRACT_PIPELINE_NEGOTIATE)
        );
        assert_eq!(
            cat.next_event(events::CONTRACT_PIPELINE_NEGOTIATE)
                .as_deref(),
            Some(events::CONTRACT_PIPELINE_CLOSE)
        );
        assert_eq!(cat.next_event(events::CONTRACT_PIPELINE_CLOSE), None);
    }

    #[test]
    fn no_flow_aliases() {
        let cat = catalog();
        assert!(cat.stage_for("flow1").is_none());
        assert!(cat.stage_for("flow2a").is_none());
    }
}
