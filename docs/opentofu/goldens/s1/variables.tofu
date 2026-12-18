variable "db_password" {
  type        = string
  description = "password of aws_db_instance.db"
  sensitive   = true
  ephemeral   = true
}

variable "lb_client_cidr" {
  type        = string
  description = "Address range (CIDR) allowed to call aws_lb.lb"
}
