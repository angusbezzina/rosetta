const express = require("express");
const { Pool } = require("pg");
const Stripe = require("stripe");

const db = new Pool({ connectionString: process.env.DATABASE_URL });
const stripe = new Stripe(process.env.STRIPE_SECRET_KEY);
const app = express();

app.post("/orders", async (req, res) => {
  const intent = await stripe.paymentIntents.create({ amount: req.body.amount, currency: "eur" });
  await db.query("INSERT INTO orders (intent) VALUES ($1)", [intent.id]);
  res.json({ ok: true });
});

app.listen(8080);
