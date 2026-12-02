import { NextResponse } from "next/server";
import * as Sentry from "@sentry/nextjs";
import { supabaseAdmin } from "@/lib/supabase/admin";

// Triggered by the Vercel cron in vercel.json (Mondays 07:00 UTC).
export async function GET(req: Request) {
  if (req.headers.get("authorization") !== `Bearer ${process.env.CRON_SECRET}`) {
    return NextResponse.json({ error: "unauthorized" }, { status: 401 });
  }

  const { data, error } = await supabaseAdmin.functions.invoke("weekly-digest", {
    body: { weekOf: new Date().toISOString().slice(0, 10) },
  });
  if (error) {
    Sentry.captureException(error);
    return NextResponse.json({ error: "digest failed" }, { status: 502 });
  }
  return NextResponse.json(data);
}
