output "secret_ids" {
  description = "Secret ids managed here"
  value       = [for s in google_secret_manager_secret.this : s.secret_id]
}
