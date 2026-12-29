output "roles" {
  description = "Roles granted to the deployer"
  value       = [for m in google_project_iam_member.this : m.role]
}
