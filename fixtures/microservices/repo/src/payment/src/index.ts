import * as grpc from "@grpc/grpc-js";
import * as protoLoader from "@grpc/proto-loader";
import Stripe from "stripe";
import { startWebhookServer } from "./webhook";

export const stripe = new Stripe(process.env.STRIPE_SECRET_KEY ?? "sk_test_placeholder", {
  apiVersion: "2024-04-10",
});

const def = protoLoader.loadSync("proto/payment.proto");
const pkg: any = grpc.loadPackageDefinition(def);

async function charge(call: any, callback: grpc.sendUnaryData<any>) {
  const { paymentToken, amountCents, currency, orderId } = call.request;
  try {
    const intent = await stripe.paymentIntents.create({
      amount: Number(amountCents),
      currency,
      payment_method: paymentToken,
      confirm: true,
      metadata: { order_id: orderId },
      automatic_payment_methods: { enabled: true, allow_redirects: "never" },
    });
    callback(null, { paymentRef: intent.id });
  } catch (err) {
    callback({ code: grpc.status.FAILED_PRECONDITION, message: (err as Error).message });
  }
}

const server = new grpc.Server();
server.addService(pkg.larder.payment.v1.PaymentService.service, { Charge: charge });
server.bindAsync("0.0.0.0:9090", grpc.ServerCredentials.createInsecure(), () => {
  console.log("payment gRPC listening on :9090");
});

startWebhookServer(Number(process.env.WEBHOOK_PORT ?? 8080));
