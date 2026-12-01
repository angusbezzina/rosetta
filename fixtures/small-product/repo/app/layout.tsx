import type { ReactNode } from "react";

export const metadata = { title: "Mealplot", description: "Weekly meal plans, done for you." };

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="en">
      <body>{children}</body>
    </html>
  );
}
