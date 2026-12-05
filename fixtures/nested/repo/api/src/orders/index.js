const express = require("express");
const { db } = require("../shared/db");
const router = express.Router();
router.get("/", async (_req, res) => res.json(await db.query("SELECT id FROM orders")));
module.exports = { router };
