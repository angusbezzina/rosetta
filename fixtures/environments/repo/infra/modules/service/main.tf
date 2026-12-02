variable "name" { type = string }

resource "aws_ecs_cluster" "this" {
  name = var.name
}

resource "aws_ecs_service" "this" {
  name    = var.name
  cluster = aws_ecs_cluster.this.id
}
