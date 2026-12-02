package main

import (
	"context"
	"fmt"
	"log"
	"net"
	"os"

	"github.com/google/uuid"
	"github.com/jackc/pgx/v5/pgxpool"
	"google.golang.org/grpc"
	"google.golang.org/grpc/credentials/insecure"

	catalogpb "example.com/larder/catalog/pb"
	cartpb "example.com/larder/checkout/cartpb"
	paymentpb "example.com/larder/checkout/paymentpb"
	pb "example.com/larder/checkout/pb"
)

type server struct {
	pb.UnimplementedCheckoutServiceServer
	cart    cartpb.CartServiceClient
	catalog catalogpb.CatalogServiceClient
	payment paymentpb.PaymentServiceClient
	db      *pgxpool.Pool
	events  *Publisher
}

func (s *server) PlaceOrder(ctx context.Context, req *pb.PlaceOrderRequest) (*pb.PlaceOrderResponse, error) {
	cart, err := s.cart.GetCart(ctx, &cartpb.GetCartRequest{UserId: req.GetUserId()})
	if err != nil {
		return nil, fmt.Errorf("get cart: %w", err)
	}
	var total int64
	for _, item := range cart.GetItems() {
		p, err := s.catalog.GetProduct(ctx, &catalogpb.GetProductRequest{Id: item.GetProductId()})
		if err != nil {
			return nil, fmt.Errorf("get product %s: %w", item.GetProductId(), err)
		}
		total += p.GetPriceCents() * int64(item.GetQuantity())
	}

	orderID := uuid.NewString()
	charge, err := s.payment.Charge(ctx, &paymentpb.ChargeRequest{
		PaymentToken: req.GetPaymentToken(),
		AmountCents:  total,
		Currency:     "usd",
		OrderId:      orderID,
	})
	if err != nil {
		return nil, fmt.Errorf("charge: %w", err)
	}

	tx, err := s.db.Begin(ctx)
	if err != nil {
		return nil, err
	}
	defer tx.Rollback(ctx)
	if _, err := tx.Exec(ctx,
		`INSERT INTO orders (id, user_id, total_cents, payment_ref) VALUES ($1, $2, $3, $4)`,
		orderID, req.GetUserId(), total, charge.GetPaymentRef()); err != nil {
		return nil, err
	}
	for _, item := range cart.GetItems() {
		if _, err := tx.Exec(ctx,
			`INSERT INTO order_items (order_id, product_id, quantity) VALUES ($1, $2, $3)`,
			orderID, item.GetProductId(), item.GetQuantity()); err != nil {
			return nil, err
		}
	}
	if err := tx.Commit(ctx); err != nil {
		return nil, err
	}

	if err := s.events.OrderPlaced(OrderPlaced{OrderID: orderID, UserID: req.GetUserId(), Email: req.GetEmail(), TotalCents: total}); err != nil {
		log.Printf("publish orders.placed for %s: %v", orderID, err)
	}
	_, _ = s.cart.EmptyCart(ctx, &cartpb.EmptyCartRequest{UserId: req.GetUserId()})
	return &pb.PlaceOrderResponse{OrderId: orderID, TotalCents: total}, nil
}

func dial(envVar string) *grpc.ClientConn {
	conn, err := grpc.NewClient(os.Getenv(envVar), grpc.WithTransportCredentials(insecure.NewCredentials()))
	if err != nil {
		log.Fatalf("dial %s: %v", envVar, err)
	}
	return conn
}

func main() {
	ctx := context.Background()
	db, err := pgxpool.New(ctx, os.Getenv("DATABASE_URL"))
	if err != nil {
		log.Fatal(err)
	}
	events, err := NewPublisher(os.Getenv("NATS_URL"))
	if err != nil {
		log.Fatal(err)
	}
	s := &server{
		cart:    cartpb.NewCartServiceClient(dial("CART_ADDR")),
		catalog: catalogpb.NewCatalogServiceClient(dial("CATALOG_ADDR")),
		payment: paymentpb.NewPaymentServiceClient(dial("PAYMENT_ADDR")),
		db:      db,
		events:  events,
	}
	lis, err := net.Listen("tcp", ":9090")
	if err != nil {
		log.Fatal(err)
	}
	g := grpc.NewServer()
	pb.RegisterCheckoutServiceServer(g, s)
	log.Fatal(g.Serve(lis))
}
