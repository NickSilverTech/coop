variable "project_id" {
  description = "GCP project ID"
  type        = string
}

variable "location" {
  description = "Artifact Registry location, e.g. europe-central2"
  type        = string
}

variable "repository_id" {
  description = "Repository name, e.g. coop-a2a"
  type        = string
}

variable "description" {
  description = "Repository description"
  type        = string
  default     = "Coop A2A edge images"
}
