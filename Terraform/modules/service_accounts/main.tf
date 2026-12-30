# Runtime SA for Cloud Run services (reads secrets).
resource "google_service_account" "run_runtime" {
  count = var.create_run_runtime_sa ? 1 : 0

  project      = var.project_id
  account_id   = "coop-run-runtime"
  display_name = "Coop Cloud Run runtime"
}

# Optional deployer SA — keys are NEVER created in Terraform.
resource "google_service_account" "deployer" {
  count = var.create_github_sa ? 1 : 0

  project      = var.project_id
  account_id   = "github-actions-deployer"
  display_name = "GitHub Actions Deployer (Coop)"
}
