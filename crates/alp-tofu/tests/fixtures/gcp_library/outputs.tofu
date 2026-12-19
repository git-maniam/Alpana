output "library_web_url" {
  description = "Public HTTPS URL of the Library Management System on Cloud Run."
  value       = google_cloud_run_v2_service.library_web.uri
}

output "cloud_sql_private_ip" {
  description = "Private IPv4 address of the PostgreSQL catalog database."
  value       = google_sql_database_instance.library_db.private_ip_address
}

output "cloud_sql_connection_name" {
  description = "Cloud SQL connection name."
  value       = google_sql_database_instance.library_db.connection_name
}

output "digital_assets_bucket" {
  description = "GCS bucket name for e-books, journals, and graduate theses."
  value       = google_storage_bucket.digital_assets.name
}

output "inbound_saml_provider_id" {
  description = "Identity Platform SAML provider ID for frontend authentication."
  value       = google_identity_platform_inbound_saml_config.college_sso.name
}

output "pluralsight_saml_issuer_uri" {
  description = "IdP Entity ID / Issuer URI to register inside the Pluralsight SSO admin portal."
  value       = "https://${var.library_app_domain}/saml/idp"
}
