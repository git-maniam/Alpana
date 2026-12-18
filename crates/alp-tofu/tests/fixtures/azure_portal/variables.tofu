variable "subscription_id" {
  description = "Azure Subscription ID"
  type        = string
}

variable "project_name" {
  description = "Prefix used for naming resources"
  type        = string
  default     = "schoolportal"
}

variable "environment" {
  description = "Deployment environment (dev, staging, prod)"
  type        = string
  default     = "prod"
}

variable "location" {
  description = "Azure region for deployment"
  type        = string
  default     = "East US"
}

variable "app_service_sku" {
  description = "App Service Plan SKU (e.g., B1 for dev, P1v3 for prod)"
  type        = string
  default     = "P1v3"
}

variable "db_admin_username" {
  description = "PostgreSQL administrator username"
  type        = string
  default     = "portaladmin"
}