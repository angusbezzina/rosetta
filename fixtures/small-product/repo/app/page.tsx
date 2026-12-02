import Link from "next/link";

export default function Home() {
  return (
    <main>
      <h1>Mealplot</h1>
      <p>Plan a week of dinners in two minutes.</p>
      <Link href="/login">Get started</Link>
    </main>
  );
}
