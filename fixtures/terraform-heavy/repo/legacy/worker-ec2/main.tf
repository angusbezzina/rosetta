# Old EC2 poller. Not referenced from infra/envs/*; its state was destroyed.
resource "aws_instance" "poller" {
  ami           = "ami-00000000000000000"
  instance_type = "t3.small"
  user_data     = "#!/bin/bash\npython3 /opt/poller/poller.py"

  tags = {
    Name = "parcelbeam-notifier-poller"
  }
}

resource "aws_sns_sms_preferences" "sms" {
  default_sender_id = "PARCELBEAM"
  default_sms_type  = "Transactional"
}
