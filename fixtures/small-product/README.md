# small-product

**Mealplot** is a small subscription SaaS for weekly meal plans. It is a
Next.js app on Vercel backed by Supabase (Postgres, Auth, Storage), with
Stripe for billing, Resend for email and Sentry for errors. A Vercel cron
calls an API route each Monday, and that route invokes a Supabase Edge
Function (`weekly-digest`) that builds each subscriber's digest, stores it
and emails a link.

- `repo/` is the input repository.
- `truth.toml` is the expected graph (format: `docs/truth-format.md`).

## What it tests

- Recognising one Next.js deployable (pages, server actions, API routes,
  middleware) as a single part rather than one node per route.
- Webhook direction: Stripe calls the app (`app/api/stripe/webhook/route.ts`).
- A second runtime (Supabase Edge Function) reached through
  `functions.invoke`, and a scheduler entry declared only in `vercel.json`.
- A config-only edge: Supabase Auth sends mail through Resend SMTP
  (`supabase/config.toml`).
- Delivery layer: GitHub Actions ships migrations and the edge function;
  Vercel's Git integration ships the web app (no CI evidence for it).

## Traps

- `lib/legacy/sendgrid.ts`: dead mailer with its dependency still in
  `package.json`. No SendGrid node.
- `supabase/config.toml` local ports: local CLI stack, not extra parts.
