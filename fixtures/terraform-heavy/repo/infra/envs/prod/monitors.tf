resource "datadog_monitor" "api_5xx" {
  name    = "[${var.env}] parcelbeam-api 5xx rate"
  type    = "query alert"
  query   = "sum(last_5m):sum:trace.fastapi.request.errors{service:parcelbeam-api,env:${var.env}}.as_count() > 25"
  message = "API is returning 5xx. @slack-parcelbeam-alerts"
}

resource "datadog_monitor" "notifier_dlq" {
  name    = "[${var.env}] shipment-events DLQ not empty"
  type    = "metric alert"
  query   = "max(last_10m):max:aws.sqs.approximate_number_of_messages_visible{queuename:${module.events_queue.dlq_name}} > 0"
  message = "Notifier is failing messages into the DLQ. @slack-parcelbeam-alerts"
}
