variable "project_id" {
  description = "GCP project ID"
  type        = string
}

variable "region" {
  description = "Cloud Run region, e.g. europe-central2"
  type        = string
}

variable "name" {
  description = "Cloud Run service name"
  type        = string
}

variable "image" {
  description = "Container image used on first create/import only (deploy.yml owns it afterwards)"
  type        = string
}

variable "service_account_email" {
  description = "Runtime service account the service runs as"
  type        = string
  default     = null
}

variable "container_port" {
  description = "Container port; null leaves it to Cloud Run's default (8080)"
  type        = number
  default     = null
}

variable "env" {
  description = "Ordered env vars. Set value for plain text, or secret (Secret Manager id, version latest)"
  type = list(object({
    name   = string
    value  = optional(string)
    secret = optional(string)
  }))
  default = []
}

variable "cpu" {
  description = "CPU limit per instance"
  type        = string
}

variable "memory" {
  description = "Memory limit per instance"
  type        = string
}

variable "cpu_idle" {
  description = "true = CPU only during requests; null = Cloud Run default for this config"
  type        = bool
  default     = null
}

variable "startup_cpu_boost" {
  description = "Extra CPU during container start-up; null = not set"
  type        = bool
  default     = null
}

variable "min_instances" {
  description = "Minimum instances (0 = scale to zero / parked)"
  type        = number
}

variable "max_instances" {
  description = "Maximum instances (cost cap)"
  type        = number
}

variable "allow_unauthenticated" {
  description = "Make the service public (allUsers run.invoker)"
  type        = bool
  default     = false
}
