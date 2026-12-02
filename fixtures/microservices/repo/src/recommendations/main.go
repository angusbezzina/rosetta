// Package main is the recommendations service.
//
// DEPRECATED (2024): switched off and scaled to zero. Do not add new callers.
package main

import (
	"log"
	"net"
	"os"

	"github.com/redis/go-redis/v9"
	"google.golang.org/grpc"
)

func main() {
	// Used to read precomputed "also bought" lists from Redis.
	_ = redis.NewClient(&redis.Options{Addr: os.Getenv("REDIS_ADDR")})
	lis, err := net.Listen("tcp", ":9090")
	if err != nil {
		log.Fatal(err)
	}
	g := grpc.NewServer()
	log.Fatal(g.Serve(lis))
}
