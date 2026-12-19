locals {
  name_prefix = "${var.college_prefix}-${var.environment}"
  common_labels = {
    application = "library-management-system"
    environment = var.environment
    managed_by  = "opentofu"
  }

  required_apis = toset([
    "run.googleapis.com",
    "sqladmin.googleapis.com",
    "compute.googleapis.com",
    "servicenetworking.googleapis.com",
    "secretmanager.googleapis.com",
    "identitytoolkit.googleapis.com",
    "storage.googleapis.com",
    "iam.googleapis.com",
  ])
}

# ------------------------------------------------------------------------------
# 1. Enable Required GCP APIs
# ------------------------------------------------------------------------------
resource "google_project_service" "enabled_apis" {
  for_each           = local.required_apis
  project            = var.project_id
  service            = each.value
  disable_on_destroy = false
}

# ------------------------------------------------------------------------------
# 2. VPC Networking & Private Service Access (for Cloud SQL)
# ------------------------------------------------------------------------------
resource "google_compute_network" "library_vpc" {
  name                    = "${local.name_prefix}-vpc"
  auto_create_subnetworks = false
  depends_on              = [google_project_service.enabled_apis]
}

resource "google_compute_subnetwork" "library_subnet" {
  name                     = "${local.name_prefix}-subnet"
  ip_cidr_range            = var.subnet_cidr
  region                   = var.region
  network                  = google_compute_network.library_vpc.id
  private_ip_google_access = true
}

resource "google_compute_global_address" "private_ip_range" {
  name          = "${local.name_prefix}-sql-peering-range"
  purpose       = "VPC_PEERING"
  address_type  = "INTERNAL"
  prefix_length = 16
  network       = google_compute_network.library_vpc.id
}

resource "google_service_networking_connection" "private_vpc_connection" {
  network                 = google_compute_network.library_vpc.id
  service                 = "servicenetworking.googleapis.com"
  reserved_peering_ranges = [google_compute_global_address.private_ip_range.name]
  depends_on              = [google_project_service.enabled_apis]
}

# ------------------------------------------------------------------------------
# 3. Cloud SQL (PostgreSQL 16 - Private IP Only)
# ------------------------------------------------------------------------------
resource "random_id" "db_suffix" {
  byte_length = 4
}

resource "random_password" "db_password" {
  length           = 24
  special          = true
  override_special = "!#$%&*()-_=+[]{}<>:?"
}

resource "google_sql_database_instance" "library_db" {
  name                = "${local.name_prefix}-pg-${random_id.db_suffix.hex}"
  database_version    = "POSTGRES_16"
  region              = var.region
  deletion_protection = var.deletion_protection

  settings {
    tier              = var.db_tier
    availability_type = var.environment == "prod" ? "REGIONAL" : "ZONAL"
    disk_autoresize   = true
    user_labels       = local.common_labels

    backup_configuration {
      enabled                        = true
      point_in_time_recovery_enabled = true
      start_time                     = "02:00"
    }

    ip_configuration {
      ipv4_enabled    = false
      private_network = google_compute_network.library_vpc.id
      ssl_mode        = "ENCRYPTED_ONLY"
    }
  }

  depends_on = [google_service_networking_connection.private_vpc_connection]
}

resource "google_sql_database" "catalog_db" {
  name     = "library_catalog"
  instance = google_sql_database_instance.library_db.name
}

resource "google_sql_user" "library_app_user" {
  name     = "lms_app"
  instance = google_sql_database_instance.library_db.name
  password = random_password.db_password.result
}

# ------------------------------------------------------------------------------
# 4. Cloud Storage (Digital Theses, E-Books & Library Assets)
# ------------------------------------------------------------------------------
resource "google_storage_bucket" "digital_assets" {
  name                        = "${var.project_id}-${local.name_prefix}-digital-assets"
  location                    = var.region
  force_destroy               = var.environment != "prod"
  uniform_bucket_level_access = true
  public_access_prevention    = "enforced"
  labels                      = local.common_labels

  versioning {
    enabled = true
  }

  depends_on = [google_project_service.enabled_apis]
}

# ------------------------------------------------------------------------------
# 5. Secret Manager (DB Credentials & Pluralsight SAML Signing Material)
# ------------------------------------------------------------------------------
resource "google_secret_manager_secret" "db_password" {
  secret_id = "${local.name_prefix}-db-password"
  labels    = local.common_labels

  replication {
    auto {}
  }

  depends_on = [google_project_service.enabled_apis]
}

resource "google_secret_manager_secret_version" "db_password_v1" {
  secret      = google_secret_manager_secret.db_password.id
  secret_data = random_password.db_password.result
}

resource "google_secret_manager_secret" "pluralsight_saml_key" {
  secret_id = "${local.name_prefix}-pluralsight-saml-signing-key"
  labels    = local.common_labels

  replication {
    auto {}
  }

  depends_on = [google_project_service.enabled_apis]
}

resource "google_secret_manager_secret_version" "pluralsight_saml_key_v1" {
  secret      = google_secret_manager_secret.pluralsight_saml_key.id
  secret_data = var.pluralsight_saml_signing_key
}

resource "google_secret_manager_secret" "pluralsight_saml_cert" {
  secret_id = "${local.name_prefix}-pluralsight-saml-signing-cert"
  labels    = local.common_labels

  replication {
    auto {}
  }

  depends_on = [google_project_service.enabled_apis]
}

resource "google_secret_manager_secret_version" "pluralsight_saml_cert_v1" {
  secret      = google_secret_manager_secret.pluralsight_saml_cert.id
  secret_data = var.pluralsight_saml_signing_cert
}

# ------------------------------------------------------------------------------
# 6. Identity Platform & SAML Configuration (College SSO)
# ------------------------------------------------------------------------------
resource "google_identity_platform_config" "library_identity" {
  project = var.project_id

  sign_in {
    allow_duplicate_emails = false
    email {
      enabled           = true
      password_required = true
    }
  }

  authorized_domains = [
    var.library_app_domain,
    "sso.pluralsight.com",
  ]

  depends_on = [google_project_service.enabled_apis]
}

resource "google_identity_platform_inbound_saml_config" "college_sso" {
  name         = "saml.college-idp"
  display_name = "Graduate College SAML SSO"
  enabled      = true

  idp_config {
    idp_entity_id = var.college_idp_entity_id
    sign_request  = true
    sso_url       = var.college_idp_sso_url

    idp_certificates {
      x509_certificate = var.college_idp_x509_cert
    }
  }

  sp_config {
    sp_entity_id = "https://${var.library_app_domain}/saml/metadata"
    callback_uri = "https://${var.project_id}.firebaseapp.com/__/auth/handler"
  }

  depends_on = [google_identity_platform_config.library_identity]
}

# ------------------------------------------------------------------------------
# 7. Service Account & Least-Privilege IAM for Cloud Run
# ------------------------------------------------------------------------------
resource "google_service_account" "library_app_sa" {
  account_id   = "${local.name_prefix}-run-sa"
  display_name = "Library Management System Cloud Run Runtime SA"
  depends_on   = [google_project_service.enabled_apis]
}

resource "google_project_iam_member" "sa_cloudsql_client" {
  project = var.project_id
  role    = "roles/cloudsql.client"
  member  = "serviceAccount:${google_service_account.library_app_sa.email}"
}

resource "google_storage_bucket_iam_member" "sa_bucket_access" {
  bucket = google_storage_bucket.digital_assets.name
  role   = "roles/storage.objectAdmin"
  member = "serviceAccount:${google_service_account.library_app_sa.email}"
}

resource "google_secret_manager_secret_iam_member" "sa_db_password_access" {
  secret_id = google_secret_manager_secret.db_password.secret_id
  role      = "roles/secretmanager.secretAccessor"
  member    = "serviceAccount:${google_service_account.library_app_sa.email}"
}

resource "google_secret_manager_secret_iam_member" "sa_saml_key_access" {
  secret_id = google_secret_manager_secret.pluralsight_saml_key.secret_id
  role      = "roles/secretmanager.secretAccessor"
  member    = "serviceAccount:${google_service_account.library_app_sa.email}"
}

resource "google_secret_manager_secret_iam_member" "sa_saml_cert_access" {
  secret_id = google_secret_manager_secret.pluralsight_saml_cert.secret_id
  role      = "roles/secretmanager.secretAccessor"
  member    = "serviceAccount:${google_service_account.library_app_sa.email}"
}

# ------------------------------------------------------------------------------
# 8. Cloud Run v2 Service (Library Web App & Pluralsight SAML Token Broker)
# ------------------------------------------------------------------------------
resource "google_cloud_run_v2_service" "library_web" {
  name                = "${local.name_prefix}-web"
  location            = var.region
  ingress             = "INGRESS_TRAFFIC_ALL"
  deletion_protection = var.deletion_protection
  labels              = local.common_labels

  template {
    service_account = google_service_account.library_app_sa.email

    scaling {
      min_instance_count = var.environment == "prod" ? 1 : 0
      max_instance_count = 10
    }

    vpc_access {
      egress = "PRIVATE_RANGES_ONLY"
      network_interfaces {
        network    = google_compute_network.library_vpc.name
        subnetwork = google_compute_subnetwork.library_subnet.name
      }
    }

    containers {
      image = var.app_container_image

      ports {
        container_port = 8080
      }

      resources {
        limits = {
          cpu    = "1"
          memory = "1Gi"
        }
      }

      env {
        name  = "DB_HOST"
        value = google_sql_database_instance.library_db.private_ip_address
      }

      env {
        name  = "DB_NAME"
        value = google_sql_database.catalog_db.name
      }

      env {
        name  = "DB_USER"
        value = google_sql_user.library_app_user.name
      }

      env {
        name = "DB_PASSWORD"
        value_source {
          secret_key_ref {
            secret  = google_secret_manager_secret.db_password.secret_id
            version = "latest"
          }
        }
      }

      env {
        name  = "DIGITAL_ASSETS_BUCKET"
        value = google_storage_bucket.digital_assets.name
      }

      env {
        name  = "SAML_INBOUND_PROVIDER_ID"
        value = google_identity_platform_inbound_saml_config.college_sso.name
      }

      env {
        name  = "PLURALSIGHT_SP_ENTITY_ID"
        value = var.pluralsight_sp_entity_id
      }

      env {
        name  = "PLURALSIGHT_ACS_URL"
        value = var.pluralsight_acs_url
      }

      env {
        name  = "PLURALSIGHT_SAML_ISSUER"
        value = "https://${var.library_app_domain}/saml/idp"
      }

      env {
        name = "PLURALSIGHT_SAML_SIGNING_KEY"
        value_source {
          secret_key_ref {
            secret  = google_secret_manager_secret.pluralsight_saml_key.secret_id
            version = "latest"
          }
        }
      }

      env {
        name = "PLURALSIGHT_SAML_SIGNING_CERT"
        value_source {
          secret_key_ref {
            secret  = google_secret_manager_secret.pluralsight_saml_cert.secret_id
            version = "latest"
          }
        }
      }
    }
  }

  depends_on = [
    google_secret_manager_secret_iam_member.sa_db_password_access,
    google_secret_manager_secret_iam_member.sa_saml_key_access,
    google_secret_manager_secret_iam_member.sa_saml_cert_access,
    google_project_iam_member.sa_cloudsql_client,
  ]
}

resource "google_cloud_run_v2_service_iam_member" "public_invoker" {
  project  = var.project_id
  location = google_cloud_run_v2_service.library_web.location
  name     = google_cloud_run_v2_service.library_web.name
  role     = "roles/run.invoker"
  member   = "allUsers"
}
