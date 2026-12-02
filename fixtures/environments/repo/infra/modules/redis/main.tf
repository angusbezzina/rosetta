variable "name" { type = string }

resource "aws_elasticache_cluster" "this" {
  cluster_id = var.name
  engine     = "redis"
}
