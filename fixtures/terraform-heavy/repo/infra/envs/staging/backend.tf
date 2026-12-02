terraform {
  backend "s3" {
    bucket         = "parcelbeam-tfstate"
    key            = "staging/terraform.tfstate"
    region         = "us-east-1"
    dynamodb_table = "parcelbeam-tflock"
    encrypt        = true
  }
}
