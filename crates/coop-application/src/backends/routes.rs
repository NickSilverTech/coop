//! Shared skill→HTTP route parsing (`MAS_ROUTES_JSON` / `AGENTS_ROUTES_JSON`).

use crate::backend::SkillRoute;
use anyhow::{bail, Context, Result};
use serde::Deserialize;

#[derive(Deserialize)]
struct RouteJson {
    #[serde(default)]
    skill: Option<String>,
    #[serde(default)]
    skills: Option<Vec<String>>,
    method: String,
    path: String,
    #[serde(default)]
    query_only: bool,
}

pub fn expand(
    method: &str,
    path: &str,
    query_only: bool,
    skills: &[String],
) -> Result<Vec<SkillRoute>> {
    let method = method.trim().to_uppercase();
    if method != "GET" && method != "POST" {
        bail!("route method must be GET or POST");
    }
    let path = path.trim().to_string();
    if path.is_empty() {
        bail!("route missing path");
    }
    if skills.is_empty() {
        bail!("route missing skills");
    }
    Ok(skills
        .iter()
        .map(|s| SkillRoute::new(s.trim(), method.clone(), path.clone(), query_only))
        .filter(|r| !r.skill.is_empty())
        .collect())
}

pub fn routes_from_default(rows: &[(&str, &str, bool, &[&str])]) -> Vec<SkillRoute> {
    rows.iter()
        .flat_map(|(method, path, q, skills)| {
            skills.iter().map(move |skill| {
                SkillRoute::new(*skill, (*method).to_string(), (*path).to_string(), *q)
            })
        })
        .collect()
}

pub fn routes_from_json(raw: &str, env_name: &str) -> Result<Vec<SkillRoute>> {
    let rows: Vec<RouteJson> =
        serde_json::from_str(raw).with_context(|| format!("parse {env_name}"))?;
    let mut out = Vec::new();
    for row in rows {
        let mut skills = row.skills.unwrap_or_default();
        if let Some(s) = row.skill {
            skills.push(s);
        }
        out.extend(expand(&row.method, &row.path, row.query_only, &skills)?);
    }
    if out.is_empty() {
        bail!("{env_name} produced no routes");
    }
    Ok(out)
}
