// Supabase Edge Function (Deno). Invoked weekly by the web app's cron route.
import { createClient } from "jsr:@supabase/supabase-js@2";
import { Resend } from "npm:resend@4.0.1";

const supabase = createClient(
  Deno.env.get("SUPABASE_URL")!,
  Deno.env.get("SUPABASE_SERVICE_ROLE_KEY")!,
);
const resend = new Resend(Deno.env.get("RESEND_API_KEY")!);

Deno.serve(async (req) => {
  const { weekOf } = await req.json();

  const { data: subscribers, error } = await supabase
    .from("profiles")
    .select("id, display_name, meal_plans(title, recipes, week_of)")
    .eq("plan", "pro");
  if (error) return new Response(error.message, { status: 500 });

  let sent = 0;
  for (const profile of subscribers ?? []) {
    const { data: userRes } = await supabase.auth.admin.getUserById(profile.id);
    const email = userRes.user?.email;
    if (!email) continue;

    const digest = JSON.stringify(profile.meal_plans ?? [], null, 2);
    const path = `${profile.id}/${weekOf}.json`;
    await supabase.storage.from("digests").upload(path, new Blob([digest]), { upsert: true });
    const { data: signed } = await supabase.storage.from("digests").createSignedUrl(path, 60 * 60 * 24 * 7);

    await resend.emails.send({
      from: Deno.env.get("EMAIL_FROM") ?? "Mealplot <hello@example.com>",
      to: email,
      subject: `Your Mealplot week of ${weekOf}`,
      html: `<p>Your plan is ready. <a href="${signed?.signedUrl}">Download it</a>.</p>`,
    });
    sent++;
  }

  return Response.json({ sent });
});
