import { NextResponse } from "next/server";
import { createClient } from "@/lib/supabase/server";

export async function POST(req: Request) {
  const supabase = createClient();
  const { data: { user } } = await supabase.auth.getUser();
  if (!user) return NextResponse.json({ error: "unauthorized" }, { status: 401 });

  const form = await req.formData();
  const file = form.get("file") as File;
  const path = `${user.id}/${Date.now()}-${file.name}`;

  const { error } = await supabase.storage.from("avatars").upload(path, file, { upsert: true });
  if (error) return NextResponse.json({ error: error.message }, { status: 400 });

  await supabase.from("profiles").update({ avatar_path: path }).eq("id", user.id);
  return NextResponse.json({ path });
}
