const express = require("express");
const Stripe = require("stripe");
const stripe = new Stripe(process.env.STRIPE_SECRET_KEY);
const router = express.Router();
router.post("/charge", async (req, res) => res.json(await stripe.charges.create(req.body)));
module.exports = { router };
