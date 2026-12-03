//! Skill → HTTP route helpers + `*_ROUTES_JSON` parsing.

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

pub fn get(path: &str, skills: &[&str]) -> Vec<SkillRoute> {
    map("GET", path, false, skills)
}

pub fn post(path: &str, skills: &[&str]) -> Vec<SkillRoute> {
    map("POST", path, false, skills)
}

/// MAS FastAPI: POST with Query params and empty body.
pub fn post_query(path: &str, skills: &[&str]) -> Vec<SkillRoute> {
    map("POST", path, true, skills)
}

fn map(method: &str, path: &str, query_only: bool, skills: &[&str]) -> Vec<SkillRoute> {
    skills
        .iter()
        .map(|skill| SkillRoute::new(*skill, method, path, query_only))
        .collect()
}

/// Keep routes whose skill is listed in a comma-separated env value.
pub fn filter_skills(routes: Vec<SkillRoute>, csv: &str) -> Vec<SkillRoute> {
    let want: Vec<&str> = csv
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if want.is_empty() {
        return routes;
    }
    let filtered: Vec<_> = routes
        .iter()
        .filter(|r| want.iter().any(|s| *s == r.skill))
        .cloned()
        .collect();
    if filtered.is_empty() {
        routes
    } else {
        filtered
    }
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
        if skills.is_empty() {
            bail!("{env_name} route missing skill(s)");
        }
        let method = row.method.trim().to_uppercase();
        if method != "GET" && method != "POST" {
            bail!("route method must be GET or POST");
        }
        let path = row.path.trim();
        if path.is_empty() {
            bail!("route missing path");
        }
        let skill_refs: Vec<&str> = skills.iter().map(String::as_str).collect();
        out.extend(map(&method, path, row.query_only, &skill_refs));
    }
    if out.is_empty() {
        bail!("{env_name} produced no routes");
    }
    Ok(out)
}
