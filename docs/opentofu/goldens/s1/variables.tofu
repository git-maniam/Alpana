variable "db_password" {
  type        = string
  description = "password of aws_db_instance.db"
  sensitive   = true
  ephemeral   = true
}
