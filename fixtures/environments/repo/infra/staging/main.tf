terraform {
  backend "s3" {
    bucket = "ledgerly-tfstate"
    key    = "staging.tfstate"
  }
}

provider "aws" {
  region              = "us-west-2"
  allowed_account_ids = ["222222222222"]
}

module "api" {
  source = "../modules/service"
  name   = "api"
}

module "db" {
  source = "../modules/postgres"
  name   = "db"
}

module "debug_console" {
  source = "../modules/function"
  name   = "debug-console"
}
