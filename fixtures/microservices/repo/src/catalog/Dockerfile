FROM golang:1.22 AS build
WORKDIR /src
COPY . .
RUN CGO_ENABLED=0 go build -o /catalog .

FROM gcr.io/distroless/static
COPY --from=build /catalog /catalog
EXPOSE 9090
ENTRYPOINT ["/catalog"]
