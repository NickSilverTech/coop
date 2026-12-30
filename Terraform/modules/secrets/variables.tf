variable "project_id" {
  description = "GCP project ID"
  type        = string
}

variable "secret_ids" {
  description = "Secret Manager secret ids to create (shells only)"
  type        = set(string)
}

variable "grant_accessor" {
  description = "Grant secretAccessor on every secret to accessor_email"
  type        = bool
}

variable "accessor_email" {
  description = "Service account email that may read the secrets (the Cloud Run runtime SA)"
  type        = string
  default     = null
}
