import type { Metadata } from "next";
import "./globals.css";

export const metadata: Metadata = {
  title: "Load Balancer Dashboard",
  description: "Real-time monitoring and control for the Rust load balancer",
};

export default function RootLayout({
  children,
}: {
  children: React.ReactNode;
}) {
  return (
    <html lang="en">
      <body>{children}</body>
    </html>
  );
}
