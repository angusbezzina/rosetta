# OpenSearch domain for full-text shipment search. Planned, never enabled.

variable "name" { type = string }
variable "subnet_ids" { type = list(string) }

resource "aws_opensearch_domain" "this" {
  domain_name    = var.name
  engine_version = "OpenSearch_2.13"

  cluster_config {
    instance_type  = "t3.small.search"
    instance_count = 1
  }

  ebs_options {
    ebs_enabled = true
    volume_size = 20
  }

  vpc_options {
    subnet_ids = var.subnet_ids
  }
}

output "endpoint" { value = aws_opensearch_domain.this.endpoint }
