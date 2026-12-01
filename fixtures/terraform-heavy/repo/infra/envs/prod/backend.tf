# TODO(launch): create the prod state bucket and lock table, then run the
# first apply. Until then this environment exists only on paper.
terraform {
  backend "s3" {
    bucket         = "parcelbeam-tfstate-prod"
    key            = "prod/terraform.tfstate"
    region         = "us-east-1"
    dynamodb_table = "parcelbeam-tflock-prod"
    encrypt        = true
  }
}
