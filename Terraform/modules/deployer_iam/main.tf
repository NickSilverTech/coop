# Project roles for the account deploy.yml signs in as.
# iam_member (not iam_binding) so other members of these roles are left alone.
resource "google_project_iam_member" "this" {
  for_each = var.roles

  project = var.project_id
  role    = each.value
  member  = "serviceAccount:${var.service_account_email}"
}
