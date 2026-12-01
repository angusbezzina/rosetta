import * as grpc from "@grpc/grpc-js";
import * as protoLoader from "@grpc/proto-loader";
import path from "path";

const PROTO_DIR = process.env.PROTO_DIR ?? path.join(__dirname, "..", "proto");

function load(file: string): any {
  const def = protoLoader.loadSync(path.join(PROTO_DIR, file), { keepCase: false });
  return grpc.loadPackageDefinition(def);
}

function required(name: string): string {
  const v = process.env[name];
  if (!v) throw new Error(`${name} is not set`);
  return v;
}

const creds = grpc.credentials.createInsecure();

export const catalog = new (load("catalog.proto").larder.catalog.v1.CatalogService)(
  required("CATALOG_ADDR"),
  creds,
);

export const cart = new (load("cart.proto").larder.cart.v1.CartService)(
  required("CART_ADDR"),
  creds,
);

export const checkout = new (load("checkout.proto").larder.checkout.v1.CheckoutService)(
  required("CHECKOUT_ADDR"),
  creds,
);

// Recommendations were switched off; RECOMMENDATIONS_ENABLED is never set in k8s.
export const recommendations =
  process.env.RECOMMENDATIONS_ENABLED === "true"
    ? new (load("recommendations.proto").larder.recommendations.v1.RecommendationService)(
        process.env.RECOMMENDATIONS_ADDR ?? "recommendations:9090",
        creds,
      )
    : null;
