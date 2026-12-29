locals {
  # Secret Manager shells (empty ids are skipped).
  secret_ids = toset(compact([
    var.agents_internal_secret_id,
    var.coop_api_key_secret,
    var.coop_redis_url_secret,
    var.coop_secrets_kek_secret,
    var.temporal_api_key_secret,
    var.mas_secret_id,
    var.mcp_server_secret_id,
  ]))

  run_sa_email    = module.service_accounts.run_runtime_email
  github_sa_email = var.create_github_sa ? module.service_accounts.deployer_email : var.github_sa_email

  image_prefix = "${var.gar_location}-docker.pkg.dev/${var.project_id}/${var.service_name}"

  temporal_on = var.temporal_address != ""

  # Gateway env — same order and conditions as before the modules refactor.
  gateway_env_all = [
    { name = "RUST_LOG", value = "info", secret = null, on = true },
    { name = "COOP_PROCUREMENT_ORCHESTRATOR", value = var.procurement_orchestrator, secret = null, on = true },
    { name = "TEMPORAL_ADDRESS", value = var.temporal_address, secret = null, on = local.temporal_on },
    { name = "TEMPORAL_NAMESPACE", value = var.temporal_namespace, secret = null, on = local.temporal_on },
    { name = "TEMPORAL_TASK_QUEUE", value = var.temporal_task_queue, secret = null, on = local.temporal_on },
    { name = "TEMPORAL_API_KEY", value = null, secret = var.temporal_api_key_secret, on = local.temporal_on && var.temporal_api_key_secret != "" },
    { name = "AGENTS_SERVICE_URL", value = var.agents_service_url, secret = null, on = var.agents_service_url != "" },
    { name = "AGENTS_INTERNAL_SECRET", value = null, secret = var.agents_internal_secret_id, on = var.agents_internal_secret_id != "" },
    { name = "MAS_BASE_URL", value = var.mas_base_url, secret = null, on = var.mas_base_url != "" },
    { name = "MAS_SECRET", value = null, secret = var.mas_secret_id, on = var.mas_secret_id != "" },
    { name = "COOP_MCP_URL", value = var.mcp_url, secret = null, on = var.mcp_url != "" },
    { name = "MCP_SERVER_SECRET", value = null, secret = var.mcp_server_secret_id, on = var.mcp_server_secret_id != "" },
    { name = "COOP_REQUIRE_REDIS", value = "1", secret = null, on = var.coop_redis_url_secret != "" },
    { name = "COOP_REDIS_URL", value = null, secret = var.coop_redis_url_secret, on = var.coop_redis_url_secret != "" },
    { name = "COOP_SECRETS_KEK", value = null, secret = var.coop_secrets_kek_secret, on = var.coop_secrets_kek_secret != "" },
  ]
  gateway_env = [for e in local.gateway_env_all : { name = e.name, value = e.value, secret = e.secret } if e.on]

  # Worker env — same order and conditions as before the modules refactor.
  worker_env_all = [
    { name = "RUST_LOG", value = "info", secret = null, on = true },
    { name = "TEMPORAL_ADDRESS", value = var.temporal_address, secret = null, on = true },
    { name = "TEMPORAL_NAMESPACE", value = var.temporal_namespace, secret = null, on = true },
    { name = "TEMPORAL_TASK_QUEUE", value = var.temporal_task_queue, secret = null, on = true },
    { name = "COOP_BASE_URL", value = var.coop_base_url != "" ? var.coop_base_url : module.gateway.uri, secret = null, on = true },
    { name = "COOP_DRY_RUN", value = var.coop_dry_run, secret = null, on = true },
    { name = "COOP_API_KEY", value = null, secret = var.coop_api_key_secret, on = var.coop_api_key_secret != "" },
    { name = "TEMPORAL_API_KEY", value = null, secret = var.temporal_api_key_secret, on = var.temporal_api_key_secret != "" },
  ]
  worker_env = [for e in local.worker_env_all : { name = e.name, value = e.value, secret = e.secret } if e.on]
}

check "github_sa_configured" {
  assert {
    condition     = var.create_github_sa || endswith(var.github_sa_email, ".iam.gserviceaccount.com")
    error_message = "Set create_github_sa = true or github_sa_email to an existing SA email"
  }
}
