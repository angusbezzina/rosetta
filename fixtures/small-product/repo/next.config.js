const { withSentryConfig } = require("@sentry/nextjs");

/** @type {import('next').NextConfig} */
const nextConfig = {
  reactStrictMode: true,
  images: {
    remotePatterns: [
      { protocol: "https", hostname: "*.supabase.co", pathname: "/storage/v1/object/public/**" },
    ],
  },
};

module.exports = withSentryConfig(nextConfig, {
  org: "mealplot",
  project: "mealplot-web",
  silent: true,
  widenClientFileUpload: true,
});
