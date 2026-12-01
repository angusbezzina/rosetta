package main

import (
	"context"
	"log"
	"net"
	"os"

	"github.com/jackc/pgx/v5/pgxpool"
	"google.golang.org/grpc"

	pb "example.com/larder/catalog/pb"
)

type server struct {
	pb.UnimplementedCatalogServiceServer
	store *Store
}

func (s *server) ListProducts(ctx context.Context, req *pb.ListProductsRequest) (*pb.ListProductsResponse, error) {
	products, err := s.store.List(ctx, req.GetCategory())
	if err != nil {
		return nil, err
	}
	return &pb.ListProductsResponse{Products: products}, nil
}

func (s *server) GetProduct(ctx context.Context, req *pb.GetProductRequest) (*pb.Product, error) {
	return s.store.Get(ctx, req.GetId())
}

func main() {
	ctx := context.Background()
	pool, err := pgxpool.New(ctx, os.Getenv("DATABASE_URL"))
	if err != nil {
		log.Fatalf("connect postgres: %v", err)
	}
	defer pool.Close()

	lis, err := net.Listen("tcp", ":"+getenv("PORT", "9090"))
	if err != nil {
		log.Fatal(err)
	}
	g := grpc.NewServer()
	pb.RegisterCatalogServiceServer(g, &server{store: &Store{pool: pool}})
	log.Fatal(g.Serve(lis))
}

func getenv(k, def string) string {
	if v := os.Getenv(k); v != "" {
		return v
	}
	return def
}
