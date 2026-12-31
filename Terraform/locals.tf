locals {
  run_sa_email    = module.service_accounts.run_runtime_email
  github_sa_email = var.create_github_sa ? module.service_accounts.deployer_email : var.github_sa_email

  image_prefix = "${var.gar_location}-docker.pkg.dev/${var.project_id}/${var.service_name}"

  # Secret Manager shells (empty ids are skipped). agents-internal-secret stays
  # managed (prevent_destroy) but is no longer mounted anywhere.
  # coop-jwt-hs256-secret is created and granted outside Terraform (mounted only).
  secret_ids = toset(compact([
    var.agents_internal_secret_id,
    var.coop_api_key_secret,
    var.coop_redis_url_secret,
    var.coop_secrets_kek_secret,
    var.temporal_api_key_secret,
    var.langfuse_secret_key_secret,
  ]))

  temporal_on = var.temporal_address != ""
  redis_on    = var.coop_redis_url_secret != ""
  jwt_on      = var.coop_jwt_issuer != ""

  # Gateway env, ordered list (keeps plans quiet: new entries go at the end).
  gateway_env_all = [
    { name = "RUST_LOG", value = "info", secret = null, on = true },
    { name = "COOP_PROCUREMENT_ORCHESTRATOR", value = var.procurement_orchestrator, secret = null, on = true },
    { name = "TEMPORAL_ADDRESS", value = var.temporal_address, secret = null, on = local.temporal_on },
    { name = "TEMPORAL_NAMESPACE", value = var.temporal_namespace, secret = null, on = local.temporal_on },
    { name = "TEMPORAL_TASK_QUEUE", value = var.temporal_task_queue, secret = null, on = local.temporal_on },
    { name = "TEMPORAL_API_KEY", value = null, secret = var.temporal_api_key_secret, on = local.temporal_on && var.temporal_api_key_secret != "" },
    { name = "COOP_REQUIRE_REDIS", value = "1", secret = null, on = local.redis_on },
    { name = "COOP_REDIS_URL", value = null, secret = var.coop_redis_url_secret, on = local.redis_on },
    { name = "COOP_SECRETS_KEK", value = null, secret = var.coop_secrets_kek_secret, on = local.redis_on },
    { name = "COOP_JWT_ISSUER", value = var.coop_jwt_issuer, secret = null, on = local.jwt_on },
    { name = "COOP_JWT_AUDIENCE", value = var.coop_jwt_audience, secret = null, on = local.jwt_on },
    { name = "COOP_JWT_HS256_SECRET", value = null, secret = var.coop_jwt_hs256_secret, on = local.jwt_on },
    { name = "LANGFUSE_PUBLIC_KEY", value = var.langfuse_public_key, secret = null, on = var.langfuse_enabled },
    { name = "LANGFUSE_BASE_URL", value = var.langfuse_base_url, secret = null, on = var.langfuse_enabled && var.langfuse_base_url != "" },
    { name = "LANGFUSE_SECRET_KEY", value = null, secret = var.langfuse_secret_key_secret, on = var.langfuse_enabled },
  ]
  gateway_env = [for e in local.gateway_env_all : { name = e.name, value = e.value, secret = e.secret } if e.on]

  # Worker env, ordered list. COOP_API_KEY is required via validation when the worker is deployed.
  worker_env_all = [
    { name = "RUST_LOG", value = "info", secret = null, on = true },
    { name = "TEMPORAL_ADDRESS", value = var.temporal_address, secret = null, on = true },
    { name = "TEMPORAL_NAMESPACE", value = var.temporal_namespace, secret = null, on = true },
    { name = "TEMPORAL_TASK_QUEUE", value = var.temporal_task_queue, secret = null, on = true },
    { name = "COOP_BASE_URL", value = var.coop_base_url != "" ? var.coop_base_url : module.gateway.uri, secret = null, on = true },
    { name = "COOP_DRY_RUN", value = var.coop_dry_run, secret = null, on = true },
    { name = "COOP_API_KEY", value = null, secret = var.coop_api_key_secret, on = true },
    { name = "TEMPORAL_API_KEY", value = null, secret = var.temporal_api_key_secret, on = var.temporal_api_key_secret != "" },
    { name = "COOP_JWT_ISSUER", value = var.coop_jwt_issuer, secret = null, on = local.jwt_on },
    { name = "COOP_JWT_AUDIENCE", value = var.coop_jwt_audience, secret = null, on = local.jwt_on },
    { name = "COOP_JWT_HS256_SECRET", value = null, secret = var.coop_jwt_hs256_secret, on = local.jwt_on },
  ]
  worker_env = [for e in local.worker_env_all : { name = e.name, value = e.value, secret = e.secret } if e.on]
}

check "github_sa_configured" {
  assert {
    condition     = var.create_github_sa || endswith(var.github_sa_email, ".iam.gserviceaccount.com")
    error_message = "Set create_github_sa = true or github_sa_email to an existing SA email"
  }
}
