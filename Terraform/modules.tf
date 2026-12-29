module "apis" {
  source     = "./modules/project_apis"
  project_id = var.project_id
  services = [
    "run.googleapis.com",
    "artifactregistry.googleapis.com",
    "secretmanager.googleapis.com",
    "iam.googleapis.com",
  ]
}

module "registry" {
  source        = "./modules/artifact_registry"
  project_id    = var.project_id
  location      = var.gar_location
  repository_id = var.service_name

  depends_on = [module.apis]
}

module "service_accounts" {
  source                = "./modules/service_accounts"
  project_id            = var.project_id
  create_run_runtime_sa = var.create_run_runtime_sa
  create_github_sa      = var.create_github_sa
}

module "deployer_iam" {
  source                = "./modules/deployer_iam"
  project_id            = var.project_id
  service_account_email = local.github_sa_email
}

module "secrets" {
  source         = "./modules/secrets"
  project_id     = var.project_id
  secret_ids     = local.secret_ids
  grant_accessor = var.create_run_runtime_sa
  accessor_email = local.run_sa_email

  depends_on = [module.apis]
}

module "gateway" {
  source                = "./modules/cloud_run_service"
  project_id            = var.project_id
  region                = var.region
  name                  = var.service_name
  image                 = "${local.image_prefix}/${var.image_tag}"
  service_account_email = local.run_sa_email
  container_port        = 8080
  env                   = local.gateway_env
  cpu                   = var.service_cpu
  memory                = var.service_memory
  min_instances         = var.gateway_min_instances
  max_instances         = var.gateway_max_instances
  allow_unauthenticated = var.allow_unauthenticated

  depends_on = [module.apis, module.registry]
}

# ContractPipeline Temporal worker — polls Temporal Cloud; calls the gateway.
module "worker" {
  source = "./modules/cloud_run_service"
  count  = var.deploy_temporal_worker ? 1 : 0

  project_id            = var.project_id
  region                = var.region
  name                  = var.temporal_worker_name
  image                 = "${local.image_prefix}/temporal-worker:${var.temporal_worker_image_tag}"
  service_account_email = local.run_sa_email
  env                   = local.worker_env
  cpu                   = var.service_cpu
  memory                = var.service_memory
  cpu_idle              = true
  startup_cpu_boost     = true
  min_instances         = var.worker_min_instances
  max_instances         = var.worker_max_instances
  allow_unauthenticated = false

  depends_on = [module.apis, module.registry]
}
