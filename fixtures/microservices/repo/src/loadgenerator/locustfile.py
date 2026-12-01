"""Synthetic shopper traffic for load tests. Not part of the product."""
import random

from locust import HttpUser, between, task

PRODUCTS = ["apple-gala", "oat-milk", "sourdough", "eggs-12", "coffee-beans"]


class Shopper(HttpUser):
    wait_time = between(1, 5)

    @task(10)
    def browse(self):
        self.client.get("/api/products")

    @task(3)
    def add_to_cart(self):
        self.client.post("/api/cart", json={"productId": random.choice(PRODUCTS), "quantity": 1})

    @task(1)
    def checkout(self):
        self.client.post(
            "/api/checkout",
            json={"email": "loadtest@example.com", "paymentToken": "pm_card_visa"},
        )
