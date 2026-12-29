# One-off: tells Terraform each resource only changed address in the modules refactor,
# so nothing is destroyed or recreated. Delete this file in a follow-up PR once applied.

# APIs
moved {
  from = google_project_service.run
  to   = module.apis.google_project_service.this["run.googleapis.com"]
}
moved {
  from = google_project_service.artifactregistry
  to   = module.apis.google_project_service.this["artifactregistry.googleapis.com"]
}
moved {
  from = google_project_service.secretmanager
  to   = module.apis.google_project_service.this["secretmanager.googleapis.com"]
}
moved {
  from = google_project_service.iam
  to   = module.apis.google_project_service.this["iam.googleapis.com"]
}

# Artifact Registry
moved {
  from = google_artifact_registry_repository.coop
  to   = module.registry.google_artifact_registry_repository.this
}

# Service accounts
moved {
  from = google_service_account.run_runtime
  to   = module.service_accounts.google_service_account.run_runtime
}
moved {
  from = google_service_account.github_sa
  to   = module.service_accounts.google_service_account.deployer
}

# Deployer project roles
moved {
  from = google_project_iam_member.cloudrun_deployer
  to   = module.deployer_iam.google_project_iam_member.this["roles/run.developer"]
}
moved {
  from = google_project_iam_member.cloudrun_sa_user
  to   = module.deployer_iam.google_project_iam_member.this["roles/iam.serviceAccountUser"]
}
moved {
  from = google_project_iam_member.artifact_registry_writer
  to   = module.deployer_iam.google_project_iam_member.this["roles/artifactregistry.writer"]
}
moved {
  from = google_project_iam_member.secretmanager_accessor
  to   = module.deployer_iam.google_project_iam_member.this["roles/secretmanager.secretAccessor"]
}

# Secrets
moved {
  from = google_secret_manager_secret.app
  to   = module.secrets.google_secret_manager_secret.this
}
moved {
  from = google_secret_manager_secret_iam_member.run_runtime_accessor
  to   = module.secrets.google_secret_manager_secret_iam_member.accessor
}

# Cloud Run
moved {
  from = google_cloud_run_v2_service.coop
  to   = module.gateway.google_cloud_run_v2_service.this
}
moved {
  from = google_cloud_run_v2_service_iam_member.public_invoker
  to   = module.gateway.google_cloud_run_v2_service_iam_member.public
}
moved {
  from = google_cloud_run_v2_service.temporal_worker[0]
  to   = module.worker[0].google_cloud_run_v2_service.this
}
