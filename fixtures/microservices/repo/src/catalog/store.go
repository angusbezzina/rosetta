package main

import (
	"context"

	"github.com/jackc/pgx/v5/pgxpool"

	pb "example.com/larder/catalog/pb"
)

type Store struct {
	pool *pgxpool.Pool
}

func (s *Store) List(ctx context.Context, category string) ([]*pb.Product, error) {
	rows, err := s.pool.Query(ctx,
		`SELECT id, name, description, price_cents, category FROM products
		 WHERE $1 = '' OR category = $1 ORDER BY name`, category)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []*pb.Product
	for rows.Next() {
		p := &pb.Product{}
		if err := rows.Scan(&p.Id, &p.Name, &p.Description, &p.PriceCents, &p.Category); err != nil {
			return nil, err
		}
		out = append(out, p)
	}
	return out, rows.Err()
}

func (s *Store) Get(ctx context.Context, id string) (*pb.Product, error) {
	p := &pb.Product{}
	err := s.pool.QueryRow(ctx,
		`SELECT id, name, description, price_cents, category FROM products WHERE id = $1`, id).
		Scan(&p.Id, &p.Name, &p.Description, &p.PriceCents, &p.Category)
	return p, err
}
