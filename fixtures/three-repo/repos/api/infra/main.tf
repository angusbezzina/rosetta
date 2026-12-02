terraform {
  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = "~> 5.0"
    }
  }
  backend "s3" {
    bucket = "inkwell-terraform-state"
    key    = "api/terraform.tfstate"
    region = "us-east-1"
  }
}

provider "aws" {
  region = "us-east-1"
}

resource "aws_sqs_queue" "send_dlq" {
  name = "inkwell-send-dlq"
}

resource "aws_sqs_queue" "send" {
  name                       = "inkwell-send"
  visibility_timeout_seconds = 120
  redrive_policy = jsonencode({
    deadLetterTargetArn = aws_sqs_queue.send_dlq.arn
    maxReceiveCount     = 5
  })
}

output "send_queue_url" {
  value = aws_sqs_queue.send.url
}
