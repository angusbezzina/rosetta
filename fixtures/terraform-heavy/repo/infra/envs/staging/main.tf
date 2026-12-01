variable "env" { type = string }
variable "region" { type = string }
variable "domain_name" { type = string }
variable "zone_id" { type = string }
variable "api_image_tag" { type = string }
variable "api_count" { type = number }
variable "db_class" { type = string }
variable "redis_node" { type = string }
variable "twilio_account_sid" { type = string }
variable "twilio_from_number" { type = string }
variable "datadog_api_key" {
  type      = string
  sensitive = true
}
variable "datadog_app_key" {
  type      = string
  sensitive = true
}

locals {
  name = "parcelbeam-${var.env}"
}

module "network" {
  source = "../../modules/network"
  name   = local.name
  cidr   = "10.20.0.0/16"
  azs    = ["us-east-1a", "us-east-1b"]
}

# ── Secrets (SSM). Values are set out of band; Terraform only owns the names. ──
resource "aws_ssm_parameter" "twilio_auth_token" {
  name  = "/${local.name}/twilio/auth_token"
  type  = "SecureString"
  value = "placeholder"
  lifecycle {
    ignore_changes = [value]
  }
}

resource "aws_ssm_parameter" "datadog_api_key" {
  name  = "/${local.name}/datadog/api_key"
  type  = "SecureString"
  value = var.datadog_api_key
}

# ── Storage ──
module "labels_bucket" {
  source     = "../../modules/s3-bucket"
  name       = "${local.name}-labels"
  versioning = true
}

module "assets_bucket" {
  source = "../../modules/s3-bucket"
  name   = "${local.name}-docs-site"
}

module "events_queue" {
  source = "../../modules/queue"
  name   = "${local.name}-shipment-events"
}

resource "aws_security_group" "notifier" {
  name   = "${local.name}-notifier"
  vpc_id = module.network.vpc_id
  egress {
    from_port   = 0
    to_port     = 0
    protocol    = "-1"
    cidr_blocks = ["0.0.0.0/0"]
  }
}

module "db" {
  source                     = "../../modules/rds"
  name                       = local.name
  vpc_id                     = module.network.vpc_id
  subnet_ids                 = module.network.private_subnet_ids
  allowed_security_group_ids = [module.api.task_security_group_id, aws_security_group.notifier.id]
  instance_class             = var.db_class
}

module "cache" {
  source                     = "../../modules/redis"
  name                       = local.name
  vpc_id                     = module.network.vpc_id
  subnet_ids                 = module.network.private_subnet_ids
  allowed_security_group_ids = [module.api.task_security_group_id]
  node_type                  = var.redis_node
}

# ── Compute ──
module "api" {
  source                      = "../../modules/ecs-service"
  name                        = "${local.name}-api"
  image_tag                   = var.api_image_tag
  vpc_id                      = module.network.vpc_id
  public_subnet_ids           = module.network.public_subnet_ids
  private_subnet_ids          = module.network.private_subnet_ids
  domain_name                 = var.domain_name
  zone_id                     = var.zone_id
  desired_count               = var.api_count
  redis_url                   = module.cache.url
  labels_bucket_id            = module.labels_bucket.id
  labels_bucket_arn           = module.labels_bucket.arn
  events_queue_url            = module.events_queue.url
  events_queue_arn            = module.events_queue.arn
  database_url_param_arn      = module.db.database_url_param_arn
  twilio_auth_token_param_arn = aws_ssm_parameter.twilio_auth_token.arn
  datadog_api_key_param_arn   = aws_ssm_parameter.datadog_api_key.arn
}

module "notifier" {
  source             = "../../modules/lambda-consumer"
  name               = "${local.name}-notifier"
  source_dir         = "${path.root}/../../../functions/notifier"
  queue_arn          = module.events_queue.arn
  subnet_ids         = module.network.private_subnet_ids
  security_group_ids = [aws_security_group.notifier.id]
  ssm_param_arns     = [module.db.database_url_param_arn, aws_ssm_parameter.twilio_auth_token.arn]
  datadog_api_key_param_arn = aws_ssm_parameter.datadog_api_key.arn
  environment = {
    TWILIO_ACCOUNT_SID     = var.twilio_account_sid
    TWILIO_FROM_NUMBER     = var.twilio_from_number
    TWILIO_AUTH_TOKEN_PARAM = aws_ssm_parameter.twilio_auth_token.name
    DATABASE_URL_PARAM     = module.db.database_url_param_name
    STATUS_CALLBACK_URL    = "https://${var.domain_name}/webhooks/twilio/status"
  }
}

module "cdn" {
  source               = "../../modules/cdn"
  name                 = local.name
  domain_name          = var.domain_name
  alb_dns_name         = module.api.alb_dns_name
  assets_bucket_id     = module.assets_bucket.id
  assets_bucket_arn    = module.assets_bucket.arn
  assets_bucket_domain = module.assets_bucket.regional_domain_name
  providers = {
    aws           = aws
    aws.us_east_1 = aws.us_east_1
  }
}

# Full-text search was scoped out of v1. Flip count to 1 to bring it back.
module "search" {
  count      = 0
  source     = "../../modules/search"
  name       = "${local.name}-search"
  subnet_ids = module.network.private_subnet_ids
}

# Analytics export, parked until the data team picks a warehouse.
# module "analytics_firehose" {
#   source      = "../../modules/firehose"
#   name        = "${local.name}-analytics"
#   source_arn  = module.events_queue.arn
#   destination = "snowflake"
# }
