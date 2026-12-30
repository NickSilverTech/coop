locals {
  run_sa_email    = module.service_accounts.run_runtime_email
  github_sa_email = var.create_github_sa ? module.service_accounts.deployer_email : var.github_sa_email

  image_prefix = "${var.gar_location}-docker.pkg.dev/${var.project_id}/${var.service_name}"

  # Secret Manager shells (empty ids are skipped). agents-internal-secret stays
  # managed (prevent_destroy) but is no longer mounted anywhere.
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

  # Shared Temporal env (plain values and secrets), used by gateway and worker.
  temporal_plain_env = tomap({
    TEMPORAL_ADDRESS    = var.temporal_address
    TEMPORAL_NAMESPACE  = var.temporal_namespace
    TEMPORAL_TASK_QUEUE = var.temporal_task_queue
  })
  temporal_secret_env = var.temporal_api_key_secret != "" ? tomap({
    TEMPORAL_API_KEY = var.temporal_api_key_secret
  }) : tomap({})

  # Shared JWT env (gateway verifies, worker mints). Secret is managed outside Terraform.
  jwt_plain_env = local.jwt_on ? tomap({
    COOP_JWT_ISSUER   = var.coop_jwt_issuer
    COOP_JWT_AUDIENCE = var.coop_jwt_audience
  }) : tomap({})
  jwt_secret_env = local.jwt_on ? tomap({
    COOP_JWT_HS256_SECRET = var.coop_jwt_hs256_secret
  }) : tomap({})

  # Gateway: RUST_LOG, COOP_PROCUREMENT_ORCHESTRATOR, TEMPORAL_*, COOP_JWT_*, Redis + KEK, optional Langfuse.
  gateway_plain_env = merge(
    tomap({
      RUST_LOG                      = "info"
      COOP_PROCUREMENT_ORCHESTRATOR = var.procurement_orchestrator
    }),
    local.temporal_on ? local.temporal_plain_env : tomap({}),
    local.jwt_plain_env,
    local.redis_on ? tomap({ COOP_REQUIRE_REDIS = "1" }) : tomap({}),
    var.langfuse_enabled ? tomap({ LANGFUSE_PUBLIC_KEY = var.langfuse_public_key }) : tomap({}),
    var.langfuse_enabled && var.langfuse_base_url != "" ? tomap({ LANGFUSE_BASE_URL = var.langfuse_base_url }) : tomap({}),
  )
  gateway_secret_env = merge(
    local.temporal_on ? local.temporal_secret_env : tomap({}),
    local.jwt_secret_env,
    local.redis_on ? tomap({
      COOP_REDIS_URL   = var.coop_redis_url_secret
      COOP_SECRETS_KEK = var.coop_secrets_kek_secret
    }) : tomap({}),
    var.langfuse_enabled ? tomap({ LANGFUSE_SECRET_KEY = var.langfuse_secret_key_secret }) : tomap({}),
  )
  gateway_env = concat(
    [for k, v in local.gateway_plain_env : { name = k, value = v, secret = null }],
    [for k, s in local.gateway_secret_env : { name = k, value = null, secret = s }],
  )

  # Worker: RUST_LOG, TEMPORAL_*, COOP_JWT_*, COOP_BASE_URL, COOP_DRY_RUN, COOP_API_KEY (required via validation).
  worker_plain_env = merge(
    tomap({ RUST_LOG = "info" }),
    local.temporal_plain_env,
    local.jwt_plain_env,
    tomap({
      COOP_BASE_URL = var.coop_base_url != "" ? var.coop_base_url : module.gateway.uri
      COOP_DRY_RUN  = var.coop_dry_run
    }),
  )
  worker_secret_env = merge(
    tomap({ COOP_API_KEY = var.coop_api_key_secret }),
    local.temporal_secret_env,
    local.jwt_secret_env,
  )
  worker_env = concat(
    [for k, v in local.worker_plain_env : { name = k, value = v, secret = null }],
    [for k, s in local.worker_secret_env : { name = k, value = null, secret = s }],
  )
}

check "github_sa_configured" {
  assert {
    condition     = var.create_github_sa || endswith(var.github_sa_email, ".iam.gserviceaccount.com")
    error_message = "Set create_github_sa = true or github_sa_email to an existing SA email"
  }
}
