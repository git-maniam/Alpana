variable "app_container_image" {
  type        = string
  description = "Container image URI for the Library Management System web app."
}

variable "college_idp_sso_url" {
  type        = string
  description = "SSO Login URL of the Graduate College Identity Provider."
}

variable "college_idp_x509_cert" {
  type        = string
  description = "X.509 PEM certificate from the College IdP to verify inbound SAML assertions."
  sensitive   = true
}

variable "library_app_domain" {
  type        = string
  description = "Custom domain or callback host for the Library Management System."
}

variable "pluralsight_acs_url" {
  type        = string
  description = "Pluralsight Assertion Consumer Service (ACS) URL for receiving SAML tokens."
}

variable "pluralsight_saml_signing_cert" {
  type        = string
  description = "PEM-encoded X.509 public certificate uploaded to Pluralsight to verify SAML tokens."
  sensitive   = true
}

variable "pluralsight_saml_signing_key" {
  type        = string
  description = "PEM-encoded private key used to sign outbound SAML assertions sent to Pluralsight."
  sensitive   = true
}

variable "project_id" {
  type        = string
  description = "GCP Project ID hosting the Graduate College Library Management System."
}

variable "region" {
  description = "Primary GCP region for regional resources."
  type        = string
  default     = "us-central1"
}

variable "environment" {
  description = "Deployment environment (dev, staging, prod)."
  type        = string
  default     = "prod"

  validation {
    condition     = contains(["dev", "staging", "prod"], var.environment)
    error_message = "Environment must be one of: dev, staging, prod."
  }
}

variable "college_prefix" {
  description = "Short lowercase prefix for resource naming."
  type        = string
  default     = "gradlib"

  validation {
    condition     = can(regex("^[a-z][a-z0-9-]{2,14}$", var.college_prefix))
    error_message = "college_prefix must be 3-15 lowercase alphanumeric characters or hyphens, starting with a letter."
  }
}

variable "subnet_cidr" {
  description = "CIDR block for the private library application subnet."
  type        = string
  default     = "10.20.0.0/24"
}

variable "db_tier" {
  description = "Cloud SQL machine tier for PostgreSQL."
  type        = string
  default     = "db-custom-2-7680"
}

variable "deletion_protection" {
  description = "Enable deletion protection on Cloud SQL and Cloud Run."
  type        = bool
  default     = true
}

# --- Inbound SAML (College IdP -> Identity Platform) ---

variable "college_idp_entity_id" {
  description = "Entity ID of the Graduate College Identity Provider."
  type        = string
}

# --- Outbound SAML (Library System -> Pluralsight Digital Content SP) ---

variable "pluralsight_sp_entity_id" {
  description = "Pluralsight SAML 2.0 Service Provider Entity ID / Audience URI."
  type        = string
  default     = "https://sso.pluralsight.com/sp/metadata"
}
