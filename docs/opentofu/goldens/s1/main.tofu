resource "aws_iam_role" "app_role" {
  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      {
        Effect    = "Allow"
        Action    = "sts:AssumeRole"
        Principal = { Service = "ec2.amazonaws.com" }
      },
    ]
  })
}

resource "aws_iam_instance_profile" "app_profile" {
  role = aws_iam_role.app_role.name
}

resource "aws_s3_bucket" "files" {
  bucket = "example-files"
}

resource "aws_iam_policy" "app_policy" {
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      {
        Effect   = "Allow"
        Action   = ["s3:GetObject"]
        Resource = ["${aws_s3_bucket.files.arn}/*"]
      },
    ]
  })
}

resource "aws_iam_role_policy_attachment" "app_policy" {
  role       = aws_iam_role.app_role.name
  policy_arn = aws_iam_policy.app_policy.arn
}

resource "aws_vpc" "net" {
  cidr_block = "10.0.0.0/16"
}

resource "aws_lb_target_group" "lb_443_tg" {
  vpc_id   = aws_vpc.net.id
  port     = 80
  protocol = "HTTP"
}

resource "aws_security_group" "app_sg" {
  vpc_id = aws_vpc.net.id
}

resource "aws_security_group" "db_sg" {
  vpc_id = aws_vpc.net.id
}

resource "aws_security_group" "lb_sg" {
  vpc_id = aws_vpc.net.id
}

resource "aws_subnet" "back" {
  vpc_id            = aws_vpc.net.id
  cidr_block        = "10.0.2.0/24"
  availability_zone = "us-east-1b"
}

resource "aws_subnet" "front" {
  vpc_id            = aws_vpc.net.id
  cidr_block        = "10.0.1.0/24"
  availability_zone = "us-east-1a"
}

resource "aws_db_subnet_group" "db_subnet_group" {
  subnet_ids = [aws_subnet.back.id, aws_subnet.front.id]
}

resource "aws_db_instance" "db" {
  db_subnet_group_name   = aws_db_subnet_group.db_subnet_group.name
  engine                 = "postgres"
  instance_class         = "db.t3.micro"
  allocated_storage      = 20
  username               = "app"
  password_wo            = var.db_password
  password_wo_version    = 1
  vpc_security_group_ids = [aws_security_group.db_sg.id]
}

resource "aws_instance" "app" {
  subnet_id              = aws_subnet.front.id
  ami                    = "ami-example"
  instance_type          = "t3.micro"
  vpc_security_group_ids = [aws_security_group.app_sg.id]
  iam_instance_profile   = aws_iam_instance_profile.app_profile.name
}

resource "aws_lb" "lb" {
  subnets            = [aws_subnet.front.id, aws_subnet.back.id]
  load_balancer_type = "application"
  security_groups    = [aws_security_group.lb_sg.id]
}

resource "aws_lb_listener" "lb_443" {
  load_balancer_arn = aws_lb.lb.arn
  port              = 443
  protocol          = "HTTPS"
  certificate_arn   = "arn:aws:acm:us-east-1:000000000000:certificate/example"

  default_action {
    type             = "forward"
    target_group_arn = aws_lb_target_group.lb_443_tg.arn
  }
}

resource "aws_lb_target_group_attachment" "lb_443_tg_app" {
  target_group_arn = aws_lb_target_group.lb_443_tg.arn
  target_id        = aws_instance.app.id
  port             = 80
}

resource "aws_vpc_security_group_egress_rule" "app_to_db" {
  security_group_id            = aws_security_group.app_sg.id
  referenced_security_group_id = aws_security_group.db_sg.id
  ip_protocol                  = "tcp"
  from_port                    = 5432
  to_port                      = 5432
}

resource "aws_vpc_security_group_egress_rule" "lb_to_app" {
  security_group_id            = aws_security_group.lb_sg.id
  referenced_security_group_id = aws_security_group.app_sg.id
  ip_protocol                  = "tcp"
  from_port                    = 80
  to_port                      = 80
}

resource "aws_vpc_security_group_ingress_rule" "app_from_lb" {
  security_group_id            = aws_security_group.app_sg.id
  referenced_security_group_id = aws_security_group.lb_sg.id
  ip_protocol                  = "tcp"
  from_port                    = 80
  to_port                      = 80
}

resource "aws_vpc_security_group_ingress_rule" "db_from_app" {
  security_group_id            = aws_security_group.db_sg.id
  referenced_security_group_id = aws_security_group.app_sg.id
  ip_protocol                  = "tcp"
  from_port                    = 5432
  to_port                      = 5432
}

resource "aws_vpc_security_group_ingress_rule" "lb_clients_443" {
  security_group_id = aws_security_group.lb_sg.id
  cidr_ipv4         = var.lb_client_cidr
  ip_protocol       = "tcp"
  from_port         = 443
  to_port           = 443
}
