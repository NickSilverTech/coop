output "run_runtime_email" {
  description = "coop-run-runtime email, or null when not created"
  value       = try(google_service_account.run_runtime[0].email, null)
}

output "deployer_email" {
  description = "github-actions-deployer email, or null when not created"
  value       = try(google_service_account.deployer[0].email, null)
}
