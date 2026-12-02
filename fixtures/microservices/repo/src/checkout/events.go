package main

import (
	"encoding/json"

	"github.com/nats-io/nats.go"
)

const SubjectOrderPlaced = "orders.placed"

type OrderPlaced struct {
	OrderID    string `json:"order_id"`
	UserID     string `json:"user_id"`
	Email      string `json:"email"`
	TotalCents int64  `json:"total_cents"`
}

type Publisher struct {
	js nats.JetStreamContext
}

func NewPublisher(url string) (*Publisher, error) {
	nc, err := nats.Connect(url)
	if err != nil {
		return nil, err
	}
	js, err := nc.JetStream()
	if err != nil {
		return nil, err
	}
	return &Publisher{js: js}, nil
}

func (p *Publisher) OrderPlaced(ev OrderPlaced) error {
	body, err := json.Marshal(ev)
	if err != nil {
		return err
	}
	_, err = p.js.Publish(SubjectOrderPlaced, body)
	return err
}
