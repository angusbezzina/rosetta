# API service: ECS Fargate behind an ALB with HTTPS. Everything in this module
# (cluster, ECR repo, ALB, listener, target group, ACM cert, security groups,
# IAM roles) exists to serve the one API.

variable "name" { type = string }
variable "image_tag" { type = string }
variable "vpc_id" { type = string }
variable "public_subnet_ids" { type = list(string) }
variable "private_subnet_ids" { type = list(string) }
variable "domain_name" { type = string }
variable "zone_id" { type = string }
variable "desired_count" { type = number }
variable "redis_url" { type = string }
variable "labels_bucket_id" { type = string }
variable "labels_bucket_arn" { type = string }
variable "events_queue_url" { type = string }
variable "events_queue_arn" { type = string }
variable "database_url_param_arn" { type = string }
variable "twilio_auth_token_param_arn" { type = string }
variable "datadog_api_key_param_arn" { type = string }

data "aws_region" "current" {}

resource "aws_ecr_repository" "api" {
  name = var.name
}

resource "aws_ecs_cluster" "this" {
  name = var.name
}

resource "aws_security_group" "alb" {
  name   = "${var.name}-alb"
  vpc_id = var.vpc_id
  ingress {
    from_port   = 443
    to_port     = 443
    protocol    = "tcp"
    cidr_blocks = ["0.0.0.0/0"]
  }
  egress {
    from_port   = 0
    to_port     = 0
    protocol    = "-1"
    cidr_blocks = ["0.0.0.0/0"]
  }
}

resource "aws_security_group" "task" {
  name   = "${var.name}-task"
  vpc_id = var.vpc_id
  ingress {
    from_port       = 8000
    to_port         = 8000
    protocol        = "tcp"
    security_groups = [aws_security_group.alb.id]
  }
  egress {
    from_port   = 0
    to_port     = 0
    protocol    = "-1"
    cidr_blocks = ["0.0.0.0/0"]
  }
}

resource "aws_acm_certificate" "api" {
  domain_name       = "origin.${var.domain_name}"
  validation_method = "DNS"
}

resource "aws_lb" "this" {
  name               = var.name
  load_balancer_type = "application"
  subnets            = var.public_subnet_ids
  security_groups    = [aws_security_group.alb.id]
}

resource "aws_lb_target_group" "api" {
  name        = var.name
  port        = 8000
  protocol    = "HTTP"
  target_type = "ip"
  vpc_id      = var.vpc_id
  health_check {
    path = "/healthz"
  }
}

resource "aws_lb_listener" "https" {
  load_balancer_arn = aws_lb.this.arn
  port              = 443
  protocol          = "HTTPS"
  certificate_arn   = aws_acm_certificate.api.arn
  default_action {
    type             = "forward"
    target_group_arn = aws_lb_target_group.api.arn
  }
}

data "aws_iam_policy_document" "ecs_assume" {
  statement {
    actions = ["sts:AssumeRole"]
    principals {
      type        = "Service"
      identifiers = ["ecs-tasks.amazonaws.com"]
    }
  }
}

resource "aws_iam_role" "execution" {
  name               = "${var.name}-execution"
  assume_role_policy = data.aws_iam_policy_document.ecs_assume.json
}

resource "aws_iam_role_policy_attachment" "execution" {
  role       = aws_iam_role.execution.name
  policy_arn = "arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy"
}

resource "aws_iam_role_policy" "execution_secrets" {
  role = aws_iam_role.execution.id
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect   = "Allow"
      Action   = ["ssm:GetParameters"]
      Resource = [var.database_url_param_arn, var.twilio_auth_token_param_arn, var.datadog_api_key_param_arn]
    }]
  })
}

resource "aws_iam_role" "task" {
  name               = "${var.name}-task"
  assume_role_policy = data.aws_iam_policy_document.ecs_assume.json
}

resource "aws_iam_role_policy" "task" {
  role = aws_iam_role.task.id
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      { Effect = "Allow", Action = ["s3:PutObject", "s3:GetObject"], Resource = "${var.labels_bucket_arn}/*" },
      { Effect = "Allow", Action = ["sqs:SendMessage"], Resource = var.events_queue_arn },
    ]
  })
}

resource "aws_cloudwatch_log_group" "api" {
  name              = "/ecs/${var.name}"
  retention_in_days = 30
}

resource "aws_ecs_task_definition" "api" {
  family                   = var.name
  requires_compatibilities = ["FARGATE"]
  network_mode             = "awsvpc"
  cpu                      = 512
  memory                   = 1024
  execution_role_arn       = aws_iam_role.execution.arn
  task_role_arn            = aws_iam_role.task.arn

  container_definitions = jsonencode([
    {
      name         = "api"
      image        = "${aws_ecr_repository.api.repository_url}:${var.image_tag}"
      essential    = true
      portMappings = [{ containerPort = 8000 }]
      environment = [
        { name = "REDIS_URL", value = var.redis_url },
        { name = "LABELS_BUCKET", value = var.labels_bucket_id },
        { name = "EVENTS_QUEUE_URL", value = var.events_queue_url },
        { name = "DD_SERVICE", value = "parcelbeam-api" },
        { name = "DD_AGENT_HOST", value = "localhost" },
      ]
      secrets = [
        { name = "DATABASE_URL", valueFrom = var.database_url_param_arn },
        { name = "TWILIO_AUTH_TOKEN", valueFrom = var.twilio_auth_token_param_arn },
      ]
      logConfiguration = {
        logDriver = "awslogs"
        options = {
          awslogs-group         = aws_cloudwatch_log_group.api.name
          awslogs-region        = data.aws_region.current.name
          awslogs-stream-prefix = "api"
        }
      }
    },
    {
      name      = "datadog-agent"
      image     = "public.ecr.aws/datadog/agent:7"
      essential = false
      environment = [
        { name = "ECS_FARGATE", value = "true" },
        { name = "DD_SITE", value = "datadoghq.com" },
        { name = "DD_APM_ENABLED", value = "true" },
      ]
      secrets = [
        { name = "DD_API_KEY", valueFrom = var.datadog_api_key_param_arn },
      ]
    },
  ])
}

resource "aws_ecs_service" "api" {
  name            = var.name
  cluster         = aws_ecs_cluster.this.id
  task_definition = aws_ecs_task_definition.api.arn
  desired_count   = var.desired_count
  launch_type     = "FARGATE"

  network_configuration {
    subnets         = var.private_subnet_ids
    security_groups = [aws_security_group.task.id]
  }

  load_balancer {
    target_group_arn = aws_lb_target_group.api.arn
    container_name   = "api"
    container_port   = 8000
  }
}

output "alb_dns_name" { value = aws_lb.this.dns_name }
output "task_security_group_id" { value = aws_security_group.task.id }
output "ecr_repository_url" { value = aws_ecr_repository.api.repository_url }
