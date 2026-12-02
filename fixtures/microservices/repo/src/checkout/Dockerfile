FROM golang:1.22 AS build
WORKDIR /src
COPY . .
RUN CGO_ENABLED=0 go build -o /checkout .

FROM gcr.io/distroless/static
COPY --from=build /checkout /checkout
EXPOSE 9090
ENTRYPOINT ["/checkout"]
