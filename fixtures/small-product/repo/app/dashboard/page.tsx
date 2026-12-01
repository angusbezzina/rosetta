import { createClient } from "@/lib/supabase/server";
import { startCheckout } from "@/app/billing/actions";

export default async function Dashboard() {
  const supabase = createClient();
  const { data: { user } } = await supabase.auth.getUser();

  const { data: profile } = await supabase
    .from("profiles")
    .select("display_name, avatar_path, plan")
    .eq("id", user!.id)
    .single();

  const { data: plans } = await supabase
    .from("meal_plans")
    .select("id, week_of, title")
    .order("week_of", { ascending: false })
    .limit(4);

  const avatarUrl = profile?.avatar_path
    ? supabase.storage.from("avatars").getPublicUrl(profile.avatar_path).data.publicUrl
    : null;

  return (
    <main>
      {avatarUrl && <img src={avatarUrl} alt="" width={48} height={48} />}
      <h1>Hi {profile?.display_name ?? "there"}</h1>
      <ul>{plans?.map((p) => <li key={p.id}>{p.week_of}: {p.title}</li>)}</ul>
      {profile?.plan !== "pro" && (
        <form action={startCheckout}>
          <button type="submit">Upgrade to Pro</button>
        </form>
      )}
    </main>
  );
}
