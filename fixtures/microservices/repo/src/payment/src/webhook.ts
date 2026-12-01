import express from "express";
import { stripe } from "./index";

// Stripe calls this endpoint (routed by the Ingress at /webhooks/stripe)
// to report asynchronous payment outcomes such as disputes and refunds.
export function startWebhookServer(port: number) {
  const app = express();
  app.post("/webhooks/stripe", express.raw({ type: "application/json" }), (req, res) => {
    const sig = req.header("stripe-signature") ?? "";
    let event;
    try {
      event = stripe.webhooks.constructEvent(
        req.body,
        sig,
        process.env.STRIPE_WEBHOOK_SECRET ?? "whsec_placeholder",
      );
    } catch {
      return res.status(400).send("bad signature");
    }
    switch (event.type) {
      case "charge.refunded":
      case "charge.dispute.created":
        console.log(`stripe event ${event.type} for ${event.data.object.id}`);
        break;
    }
    res.json({ received: true });
  });
  app.listen(port);
}
