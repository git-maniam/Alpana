resource "google_secret_manager_secret" "secret" {
  secret_id = "example-secret"

  replication {
    auto {
    }
  }
}

resource "google_secret_manager_secret_version" "secret_version" {
  secret                 = google_secret_manager_secret.secret.id
  secret_data_wo         = var.db_root_password
  secret_data_wo_version = 1
}

resource "google_service_account" "run_sa" {
  account_id = "example-run"
}

resource "google_cloud_run_v2_service" "run" {
  location = "us-central1"
  name     = "example-run"

  template {
    service_account = google_service_account.run_sa.email

    containers {
      image = "us-docker.pkg.dev/cloudrun/container/hello"
    }
  }
}

resource "google_project_iam_member" "run_grant" {
  member  = google_service_account.run_sa.member
  project = "example-project"
  role    = "roles/cloudsql.client"
}

resource "google_sql_database_instance" "db" {
  root_password_wo         = var.db_root_password
  root_password_wo_version = 1
  database_version         = "POSTGRES_16"

  settings {
    tier = "db-f1-micro"
  }
}
