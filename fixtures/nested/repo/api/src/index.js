const express = require("express");
const orders = require("./orders");
const billing = require("./billing");
const app = express();
app.use("/orders", orders.router);
app.use("/billing", billing.router);
app.listen(8080);
