variable "project_id" {
  description = "GCP project ID"
  type        = string
}

variable "services" {
  description = "API service names to enable, e.g. run.googleapis.com"
  type        = set(string)
}
