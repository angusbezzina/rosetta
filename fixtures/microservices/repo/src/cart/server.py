"""Cart service: carts are Redis hashes keyed by user id."""
import os
from concurrent import futures

import grpc
import redis

import cart_pb2
import cart_pb2_grpc

r = redis.Redis.from_url(os.environ.get("REDIS_URL", "redis://redis:6379/1"))
CART_TTL = 60 * 60 * 24 * 14


def _key(user_id: str) -> str:
    return f"cart:{user_id}"


class CartService(cart_pb2_grpc.CartServiceServicer):
    def AddItem(self, request, context):
        key = _key(request.user_id)
        r.hincrby(key, request.item.product_id, request.item.quantity)
        r.expire(key, CART_TTL)
        return cart_pb2.Empty()

    def GetCart(self, request, context):
        raw = r.hgetall(_key(request.user_id))
        items = [
            cart_pb2.CartItem(product_id=k.decode(), quantity=int(v)) for k, v in raw.items()
        ]
        return cart_pb2.Cart(user_id=request.user_id, items=items)

    def EmptyCart(self, request, context):
        r.delete(_key(request.user_id))
        return cart_pb2.Empty()


def serve() -> None:
    server = grpc.server(futures.ThreadPoolExecutor(max_workers=8))
    cart_pb2_grpc.add_CartServiceServicer_to_server(CartService(), server)
    server.add_insecure_port(f"[::]:{os.environ.get('PORT', '9090')}")
    server.start()
    server.wait_for_termination()


if __name__ == "__main__":
    serve()
