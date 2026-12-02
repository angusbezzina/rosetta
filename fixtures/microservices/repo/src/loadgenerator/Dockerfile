FROM locustio/locust:2.24.1
COPY locustfile.py /home/locust/locustfile.py
ENV FRONTEND_ADDR=http://frontend:80
CMD ["-f", "/home/locust/locustfile.py", "--headless", "-u", "20", "-r", "2", "--host", "http://frontend:80"]
