terraform {
  backend "s3" {
    bucket = "ledgerly-tfstate"
    key    = "prod.tfstate"
  }
}

provider "aws" {
  region              = "us-east-1"
  allowed_account_ids = ["111111111111"]
}

module "api" {
  source = "../modules/service"
  name   = "api"
}

module "db" {
  source = "../modules/postgres"
  name   = "db"
}

module "db_replica" {
  source = "../modules/postgres"
  name   = "db-replica"
}

module "cache" {
  source = "../modules/redis"
  name   = "cache"
}
