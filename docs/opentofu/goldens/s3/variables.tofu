variable "db_root_password" {
  type        = string
  description = "root_password of google_sql_database_instance.db"
  sensitive   = true
  ephemeral   = true
}
