variable "project_id" {
  description = "GCP project ID"
  type        = string
}

variable "service_account_email" {
  description = "Email of the service account deploy.yml signs in as"
  type        = string
}

variable "roles" {
  description = "Project roles to grant to the deployer"
  type        = set(string)
  default = [
    "roles/run.developer",
    "roles/iam.serviceAccountUser",
    "roles/artifactregistry.writer",
    "roles/secretmanager.secretAccessor",
  ]
}
