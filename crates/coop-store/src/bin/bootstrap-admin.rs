//! Bootstrap an Admin principal + one-time API key directly into Redis (`COOP_REDIS_URL`).

use anyhow::{bail, Result};
use coop_domain::{Principal, PrincipalStatus, Role};
use coop_store::{CoopStore, RedisConn, StoreConfig};

#[tokio::main]
async fn main() -> Result<()> {
    let mut id = "admin".to_string();
    let mut tenant_id = "default".to_string();
    let mut fleet_ids: Vec<String> = Vec::new();

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--id" => id = args.next().unwrap_or_default(),
            "--tenant" => tenant_id = args.next().unwrap_or_default(),
            "--fleet" => {
                if let Some(f) = args.next() {
                    if !f.trim().is_empty() {
                        fleet_ids.push(f.trim().to_string());
                    }
                }
            }
            "--help" | "-h" => {
                eprintln!(
                    "Usage: COOP_REDIS_URL=redis://... bootstrap-admin [--id admin] [--tenant default] [--fleet procurement]"
                );
                return Ok(());
            }
            other => bail!("unknown argument: {other}"),
        }
    }

    let id = id.trim().to_string();
    if id.is_empty() {
        bail!("--id cannot be empty");
    }

    let cfg = StoreConfig::from_env()?;
    let Some(redis_url) = cfg.redis_url else {
        bail!("COOP_REDIS_URL (or REDIS_URL) is required");
    };

    let conn = RedisConn::connect(&redis_url).await?;
    let store = CoopStore::new(conn, None);

    if store.get_principal(&id).await?.is_none() {
        let principal = Principal {
            agent_id: id.clone(),
            tenant_id,
            roles: vec![Role::Admin],
            fleet_ids,
            status: PrincipalStatus::Active,
            identity_revision: 1,
        };
        store.put_principal(&principal, "active").await?;
        eprintln!(
            "created Admin principal `{id}` in {}",
            store.connectivity().endpoint
        );
    } else {
        eprintln!(
            "minting key for existing principal `{id}` in {}",
            store.connectivity().endpoint
        );
    }

    let minted = store.mint_api_credential(&id, "bootstrap-admin").await?;
    eprintln!(
        "cred_ref={} identity_revision={}",
        minted.cred_ref, minted.identity_revision
    );
    println!("{}", minted.plaintext);
    Ok(())
}
