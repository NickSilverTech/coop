# Secret Manager shells — values are added out-of-band (console / gcloud), never in git.
resource "google_secret_manager_secret" "this" {
  for_each = var.secret_ids

  project   = var.project_id
  secret_id = each.value

  replication {
    auto {}
  }

  lifecycle {
    # Never delete or replace secrets: their values live only in Secret Manager.
    prevent_destroy = true
  }
}

# Lets the Cloud Run runtime SA read each secret.
resource "google_secret_manager_secret_iam_member" "accessor" {
  for_each = var.grant_accessor ? var.secret_ids : toset([])

  project   = var.project_id
  secret_id = google_secret_manager_secret.this[each.value].secret_id
  role      = "roles/secretmanager.secretAccessor"
  member    = "serviceAccount:${var.accessor_email}"
}
