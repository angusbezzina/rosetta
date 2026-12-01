terraform {
  required_version = ">= 1.9"
  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = "~> 5.80"
    }
    datadog = {
      source  = "DataDog/datadog"
      version = "~> 3.48"
    }
    random = {
      source  = "hashicorp/random"
      version = "~> 3.6"
    }
    archive = {
      source  = "hashicorp/archive"
      version = "~> 2.7"
    }
  }
}

provider "aws" {
  region = var.region
  default_tags {
    tags = { project = "parcelbeam", env = "staging" }
  }
}

provider "aws" {
  alias  = "us_east_1"
  region = "us-east-1"
}

# Keys come from TF_VAR_datadog_api_key / TF_VAR_datadog_app_key in CI.
provider "datadog" {
  api_key = var.datadog_api_key
  app_key = var.datadog_app_key
}
