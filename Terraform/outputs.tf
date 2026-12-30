output "artifact_registry" {
  value = module.registry.name
}

output "cloud_run_uri" {
  value = module.gateway.uri
}

output "image_prefix" {
  value = local.image_prefix
}

output "temporal_worker_uri" {
  value = try(module.worker[0].uri, null)
}

output "temporal_worker_image" {
  value = "${local.image_prefix}/temporal-worker"
}

output "github_sa_email" {
  value = local.github_sa_email
}

output "run_runtime_sa_email" {
  value = local.run_sa_email
}
