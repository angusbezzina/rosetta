import express from "express";
import { cart, catalog, checkout } from "./clients";
import { sessions } from "./session";

const app = express();
app.use(express.json());
app.use(sessions);

function userId(req: express.Request): string {
  return req.sessionID;
}

app.get("/healthz", (_req, res) => res.send("ok"));

app.get("/api/products", (req, res) => {
  catalog.ListProducts({ category: req.query.category ?? "" }, (err: Error | null, out: any) => {
    if (err) return res.status(502).json({ error: err.message });
    res.json(out.products);
  });
});

app.post("/api/cart", (req, res) => {
  cart.AddItem({ userId: userId(req), item: req.body }, (err: Error | null) => {
    if (err) return res.status(502).json({ error: err.message });
    res.status(204).end();
  });
});

app.get("/api/cart", (req, res) => {
  cart.GetCart({ userId: userId(req) }, (err: Error | null, out: any) => {
    if (err) return res.status(502).json({ error: err.message });
    res.json(out);
  });
});

app.post("/api/checkout", (req, res) => {
  checkout.PlaceOrder(
    { userId: userId(req), email: req.body.email, paymentToken: req.body.paymentToken },
    (err: Error | null, out: any) => {
      if (err) return res.status(502).json({ error: err.message });
      res.json(out);
    },
  );
});

app.listen(Number(process.env.PORT ?? 8080));
