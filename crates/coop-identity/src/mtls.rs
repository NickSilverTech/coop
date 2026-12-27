//! mTLS via TLS-terminator proxy headers.

use crate::directory::header_str;
use crate::MtlsLookup;
use anyhow::{anyhow, Result};
use async_trait::async_trait;
use coop_domain::{Principal, Role};
use http::HeaderMap;
use std::collections::HashMap;
use std::env;

const SUBJECT_HEADERS: &[&str] = &[
    "x-ssl-client-s-dn",
    "x-ssl-client-dn",
    "x-forwarded-client-cert-dn",
    "x-client-cert-dn",
    "x-client-cert-subject",
];

#[derive(Debug, Clone, Default)]
pub struct MtlsDirectory {
    by_subject: HashMap<String, Principal>,
}

impl MtlsDirectory {
    pub fn register(&mut self, subject_or_cn: impl Into<String>, principal: Principal) {
        self.by_subject.insert(subject_or_cn.into(), principal);
    }

    /// Demo CN bindings for local/dev and Redis seed-if-empty.
    pub fn demo_entries() -> Vec<(String, Principal)> {
        let p = Principal {
            agent_id: "operator".into(),
            tenant_id: "shared".into(),
            roles: vec![Role::Operator],
            fleet_ids: vec![],
            status: Default::default(),
            identity_revision: 0,
        };
        vec![
            ("operator.agents.local".into(), p.clone()),
            ("CN=operator.agents.local".into(), p),
        ]
    }

    pub fn demo() -> Self {
        Self {
            by_subject: Self::demo_entries().into_iter().collect(),
        }
    }

    pub fn from_env() -> Option<Self> {
        Self::mtls_proxy_headers_enabled().then(Self::demo)
    }

    pub fn mtls_proxy_headers_enabled() -> bool {
        env::var("COOP_MTLS_PROXY_HEADERS")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
    }

    /// True when the request carries proxy client-cert verify headers (possibly forged).
    pub fn client_supplied_mtls_headers(headers: &HeaderMap) -> bool {
        verified(headers) || subject(headers).is_some()
    }

    /// `Ok(None)` if headers do not indicate a verified client cert.
    /// `Ok(Some(subject))` when verified (CN preferred when DN present).
    pub fn verified_subject(headers: &HeaderMap) -> Result<Option<String>> {
        if !verified(headers) {
            return Ok(None);
        }
        let raw = subject(headers)
            .ok_or_else(|| anyhow!("mTLS verified but missing client subject header"))?;
        let cn = raw
            .split(',')
            .map(str::trim)
            .find_map(|p| p.strip_prefix("CN=").or_else(|| p.strip_prefix("cn=")))
            .map(str::trim)
            .unwrap_or(raw);
        Ok(Some(cn.to_string()))
    }
}

#[async_trait]
impl MtlsLookup for MtlsDirectory {
    async fn lookup_subject(&self, subject_or_cn: &str) -> Result<Option<Principal>> {
        Ok(self.by_subject.get(subject_or_cn).cloned())
    }
}

fn verified(headers: &HeaderMap) -> bool {
    [
        ("x-ssl-client-verify", "SUCCESS"),
        ("x-forwarded-tls-client-cert-verify", "SUCCESS"),
        ("x-client-cert-verified", "true"),
        ("x-client-cert-verified", "1"),
    ]
    .into_iter()
    .any(|(name, expected)| {
        header_str(headers, name).is_some_and(|v| v.eq_ignore_ascii_case(expected))
    })
}

fn subject(headers: &HeaderMap) -> Option<&str> {
    SUBJECT_HEADERS
        .iter()
        .find_map(|name| header_str(headers, name))
}
