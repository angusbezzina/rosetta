const { db } = require("../shared/db");
module.exports.total = (id) => db.query("SELECT sum(price) FROM order_lines WHERE order_id = $1", [id]);
