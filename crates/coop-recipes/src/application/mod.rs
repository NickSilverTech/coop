//! Application layer — static catalog, sequence resolution, and briefing engine.

pub mod briefing;

pub use briefing::{BriefingEngine, BriefingRules};

use crate::domain::{
    normalize_event, ForeachSpec, RecipeDefinition, RecipeMeta, ResolvedSequence, SequenceHop,
    FOREACH_CAP,
};
use anyhow::{bail, Result};
use serde_json::Value;

/// Zero-allocation static slice-backed catalog of [`RecipeDefinition`]s.
#[derive(Clone, Copy, Debug)]
pub struct StaticCatalog<'a> {
    recipes: &'a [RecipeDefinition],
}

impl<'a> StaticCatalog<'a> {
    pub const fn new(recipes: &'a [RecipeDefinition]) -> Self {
        Self { recipes }
    }

    pub fn find(&self, event: &str) -> Option<RecipeMeta> {
        let normalized = normalize_event(event);
        self.recipes
            .iter()
            .find(|def| def.matches(&normalized))
            .map(RecipeDefinition::meta)
    }

    pub fn stage_for(&self, event: &str) -> Option<Vec<SequenceHop>> {
        let normalized = normalize_event(event);
        self.recipes
            .iter()
            .find(|def| def.matches(&normalized))
            .map(RecipeDefinition::hops)
    }

    pub fn event_names(&self) -> Vec<String> {
        self.recipes
            .iter()
            .map(|def| def.event.to_string())
            .collect()
    }

    pub fn by_domain(&self, domain: &str) -> Vec<RecipeMeta> {
        let target = normalize_event(domain);
        self.recipes
            .iter()
            .filter(|def| def.domain.eq_ignore_ascii_case(&target))
            .map(RecipeDefinition::meta)
            .collect()
    }

    pub fn by_category(&self, category: &str) -> Vec<RecipeMeta> {
        let target = normalize_event(category);
        self.recipes
            .iter()
            .filter(|def| def.category.eq_ignore_ascii_case(&target))
            .map(RecipeDefinition::meta)
            .collect()
    }

    pub fn next_event(&self, event: &str) -> Option<String> {
        self.find(event).and_then(|meta| meta.next_event)
    }

    pub fn domain_of(&self, event: &str) -> Option<String> {
        self.find(event).map(|meta| meta.domain)
    }

    pub fn category_of(&self, event: &str) -> Option<String> {
        self.find(event).map(|meta| meta.category)
    }
}

/// Sequence resolver over a [`StaticCatalog`].
pub struct SequenceResolver<'a> {
    catalog: &'a StaticCatalog<'a>,
}

impl<'a> SequenceResolver<'a> {
    pub const fn new(catalog: &'a StaticCatalog<'a>) -> Self {
        Self { catalog }
    }

    pub fn resolve(&self, payload: &Value) -> Result<ResolvedSequence> {
        let on = payload
            .get("on")
            .or_else(|| payload.get("event"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let mut hops = Vec::new();
        let mut meta = None;
        if let Some(ref event) = on {
            let found = self.catalog.find(event).ok_or_else(|| {
                anyhow::anyhow!(
                    "unknown event `{event}` — try {}",
                    self.catalog.event_names().join(", ")
                )
            })?;
            hops = self.catalog.stage_for(event).unwrap_or_default();
            meta = Some(found);
        }

        if let Some(arr) = payload.get("sequence").and_then(|v| v.as_array()) {
            hops.extend(parse_hops(arr)?);
        }

        if hops.is_empty() {
            bail!(
                "sequence needs `on` ({}) and/or `sequence[]`",
                self.catalog.event_names().join(", ")
            );
        }

        Ok(ResolvedSequence {
            on,
            domain: meta.as_ref().map(|m| m.domain.clone()),
            category: meta.as_ref().map(|m| m.category.clone()),
            next: meta.and_then(|m| m.next_event),
            hops,
        })
    }
}

/// Parse hop descriptors from JSON (used for caller-injected `sequence[]`).
pub fn parse_hops(arr: &[Value]) -> Result<Vec<SequenceHop>> {
    let mut out = Vec::with_capacity(arr.len());
    for (i, row) in arr.iter().enumerate() {
        let id = row
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| format!("inject.{}", i + 1));
        let target = row
            .get("target_agent")
            .or_else(|| row.get("target"))
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("sequence[{i}] missing target_agent"))?
            .to_string();
        let skill = row
            .get("skill")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("sequence[{i}] missing skill"))?
            .to_string();
        let human_gate = row
            .get("human_gate")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let write = row.get("write").and_then(|v| v.as_bool()).unwrap_or(false);
        let foreach = parse_foreach(row.get("foreach"));
        out.push(SequenceHop {
            id,
            target_agent: target,
            skill,
            human_gate,
            foreach,
            write,
        });
    }
    Ok(out)
}

fn parse_foreach(value: Option<&Value>) -> Option<ForeachSpec> {
    let f = value?;
    let prior_hop = f.get("prior_hop")?.as_str()?.to_string();
    let item_arg = f
        .get("item_arg")
        .and_then(|v| v.as_str())
        .unwrap_or("id")
        .to_string();
    let item_field = f
        .get("item_field")
        .and_then(|v| v.as_str())
        .unwrap_or(item_arg.as_str())
        .to_string();
    let max = f
        .get("max")
        .and_then(|v| v.as_u64())
        .map(|n| n as usize)
        .unwrap_or(FOREACH_CAP)
        .min(FOREACH_CAP);
    Some(ForeachSpec {
        prior_hop,
        item_arg,
        item_field,
        max,
    })
}
