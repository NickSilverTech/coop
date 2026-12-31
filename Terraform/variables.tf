variable "project_id" {
  description = "Google Cloud Project ID (your project — not Lindle's)"
  type        = string
}

variable "region" {
  description = "Google Cloud region"
  type        = string
  default     = "europe-central2"
}

variable "service_name" {
  description = "Cloud Run + Artifact Registry repository id for the gateway"
  type        = string
  default     = "coop-a2a"
}

variable "image_tag" {
  description = "Gateway image tag (e.g. prod-<git-sha>). Placeholder until first CI push."
  type        = string
  default     = "placeholder"
}

variable "github_sa_email" {
  description = "Deployer SA email when create_github_sa=false (must already exist)"
  type        = string
  default     = ""
}

variable "create_github_sa" {
  description = "Create github-actions-deployer SA (keys still out-of-band)"
  type        = bool
  default     = false
}

variable "create_run_runtime_sa" {
  description = "Create dedicated Cloud Run runtime SA with Secret Manager access"
  type        = bool
  default     = true
}

variable "gar_location" {
  description = "Artifact Registry location"
  type        = string
  default     = "europe-central2"
}

variable "allow_unauthenticated" {
  description = "Whether gateway Cloud Run allows unauthenticated invocations (Agent Card / A2A)"
  type        = bool
  default     = true
}

# --- Gateway upstreams (non-secret) ---

variable "procurement_orchestrator" {
  description = "COOP_PROCUREMENT_ORCHESTRATOR (1/0). Default 0 — Temporal owns multi-hop in prod; set 1 only for demo sequencer."
  type        = string
  default     = "0"
}

# --- Secret Manager secret ids (values set out-of-band via gcloud) ---

variable "agents_internal_secret_id" {
  description = "Secret Manager id kept for out-of-band POST /agents/connect scripts. Not mounted on any service. Kept so Terraform never tries to delete it (prevent_destroy)."
  type        = string
  default     = "agents-internal-secret"
}

variable "coop_redis_url_secret" {
  description = "Secret Manager id for COOP_REDIS_URL (Redis Cloud rediss:// URL for coop-store). Empty = no Redis."
  type        = string
  default     = "coop-redis-url"
}

variable "coop_secrets_kek_secret" {
  description = "Secret Manager id for COOP_SECRETS_KEK (encrypts agent secrets stored in Redis). Required when Redis is enabled."
  type        = string
  default     = "coop-secrets-kek"

  validation {
    condition     = var.coop_redis_url_secret == "" || var.coop_secrets_kek_secret != ""
    error_message = "coop_secrets_kek_secret is required when coop_redis_url_secret is set: agent secrets in Redis are encrypted with the KEK."
  }
}

variable "coop_api_key_secret" {
  description = "Secret Manager id for the worker's COOP_API_KEY (worker -> gateway). Required when the worker is deployed."
  type        = string
  default     = "coop-api-key"

  validation {
    condition     = !var.deploy_temporal_worker || var.coop_api_key_secret != ""
    error_message = "coop_api_key_secret is required when deploy_temporal_worker = true (otherwise the worker falls back to the demo key)."
  }
}

variable "temporal_api_key_secret" {
  description = "Secret Manager id for TEMPORAL_API_KEY (Temporal Cloud TLS + Bearer auth). Required when the worker is deployed."
  type        = string
  default     = "temporal-api-key"

  validation {
    condition     = !var.deploy_temporal_worker || var.temporal_api_key_secret != ""
    error_message = "temporal_api_key_secret is required when deploy_temporal_worker = true (Temporal Cloud needs it)."
  }
}

# --- JWT AuthN (gateway verifies, worker mints; set all three or none) ---

variable "coop_jwt_issuer" {
  description = "COOP_JWT_ISSUER (Lindle backend URL). Empty = JWT off."
  type        = string
  default     = "https://lindle-backend-ukddwnxkhq-lm.a.run.app"
}

variable "coop_jwt_audience" {
  description = "COOP_JWT_AUDIENCE. Empty = JWT off."
  type        = string
  default     = "coop-a2a"
}

variable "coop_jwt_hs256_secret" {
  description = "Secret Manager id for COOP_JWT_HS256_SECRET. Created and granted outside Terraform (not in secret_ids). Empty = JWT off."
  type        = string
  default     = "coop-jwt-hs256-secret"

  validation {
    condition     = (var.coop_jwt_issuer == "") == (var.coop_jwt_audience == "") && (var.coop_jwt_issuer == "") == (var.coop_jwt_hs256_secret == "")
    error_message = "Set coop_jwt_issuer, coop_jwt_audience and coop_jwt_hs256_secret together (or all empty): the services reject partial JWT config."
  }
}

# --- Temporal worker ---

variable "temporal_worker_name" {
  description = "Cloud Run service name for the ContractPipeline Temporal worker"
  type        = string
  default     = "coop-temporal-worker"
}

variable "temporal_worker_image_tag" {
  description = "Image tag for coop-temporal worker"
  type        = string
  default     = "placeholder"
}

variable "temporal_address" {
  description = "Temporal Cloud frontend host:port (no scheme)"
  type        = string
  default     = ""
}

variable "temporal_namespace" {
  description = "Temporal namespace"
  type        = string
  default     = "default"
}

variable "temporal_task_queue" {
  description = "Task queue polled by the worker"
  type        = string
  default     = "procurement"
}

variable "coop_base_url" {
  description = "Gateway base URL for the worker (empty → gateway Cloud Run URI)"
  type        = string
  default     = ""
}

variable "coop_dry_run" {
  description = "Worker COOP_DRY_RUN (1 = plan hops only)"
  type        = string
  default     = "0"
}

variable "deploy_temporal_worker" {
  description = "Create Cloud Run service for coop-temporal worker"
  type        = bool
  default     = false
}
variable "worker_min_instances" {
  description = "Temporal worker min instances. 0 = parked (default, no cost), 1 = running (polls Temporal Cloud)"
  type        = number
  default     = 0
}

variable "worker_max_instances" {
  description = "Temporal worker max instances (cost cap under load)"
  type        = number
  default     = 3
}

variable "gateway_min_instances" {
  description = "Gateway min instances. 0 = scale to zero when idle (cold start on first request)"
  type        = number
  default     = 0
}

variable "gateway_max_instances" {
  description = "Gateway max instances (cost cap under load)"
  type        = number
  default     = 3
}

variable "service_cpu" {
  description = "CPU limit per instance for the gateway and worker Cloud Run services"
  type        = string
  default     = "1"
}

variable "service_memory" {
  description = "Memory limit per instance for the gateway and worker Cloud Run services"
  type        = string
  default     = "512Mi"
}

variable "enabled_apis" {
  description = "Google APIs to enable in the project (never disabled on destroy)"
  type        = set(string)
  default = [
    "run.googleapis.com",
    "artifactregistry.googleapis.com",
    "secretmanager.googleapis.com",
    "iam.googleapis.com",
  ]
}

variable "langfuse_enabled" {
  description = "Mount Langfuse env on the gateway. Turn on only after the Langfuse secret has a value in Secret Manager."
  type        = bool
  default     = false

  validation {
    condition     = !var.langfuse_enabled || (var.langfuse_secret_key_secret != "" && var.langfuse_public_key != "")
    error_message = "langfuse_enabled needs langfuse_secret_key_secret and langfuse_public_key."
  }
}

variable "langfuse_secret_key_secret" {
  description = "Secret Manager id for LANGFUSE_SECRET_KEY (e.g. langfuse-secret-key). Empty = no secret created."
  type        = string
  default     = ""
}

variable "langfuse_public_key" {
  description = "LANGFUSE_PUBLIC_KEY (Langfuse project public key / id, not secret)"
  type        = string
  default     = ""
}

variable "langfuse_base_url" {
  description = "LANGFUSE_BASE_URL. Empty = app default (https://cloud.langfuse.com)"
  type        = string
  default     = ""
}
