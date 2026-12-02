variable "name" { type = string }

resource "aws_lambda_function" "this" {
  function_name = var.name
  runtime       = "nodejs22.x"
  handler       = "index.handler"
}
