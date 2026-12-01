import RedisStore from "connect-redis";
import session from "express-session";
import Redis from "ioredis";

const redis = new Redis(process.env.REDIS_URL ?? "redis://redis:6379/0");

export const sessions = session({
  store: new RedisStore({ client: redis, prefix: "sess:" }),
  secret: process.env.SESSION_SECRET ?? "change-me",
  resave: false,
  saveUninitialized: true,
  cookie: { maxAge: 7 * 24 * 3600 * 1000 },
});
