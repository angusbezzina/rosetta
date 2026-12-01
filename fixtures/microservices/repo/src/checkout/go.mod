module example.com/larder/checkout

go 1.22

require (
	github.com/google/uuid v1.6.0
	github.com/jackc/pgx/v5 v5.5.5
	github.com/nats-io/nats.go v1.34.1
	google.golang.org/grpc v1.63.2
)

require example.com/larder/catalog v0.0.0

replace example.com/larder/catalog => ../catalog
