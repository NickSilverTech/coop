# Enable the Google APIs Coop needs (idempotent; never disabled on destroy).
resource "google_project_service" "this" {
  for_each = var.services

  project            = var.project_id
  service            = each.value
  disable_on_destroy = false
}
