variable "project_id" {
  description = "GCP project ID"
  type        = string
}

variable "create_run_runtime_sa" {
  description = "Create the coop-run-runtime service account"
  type        = bool
}

variable "create_github_sa" {
  description = "Create the github-actions-deployer service account"
  type        = bool
}
