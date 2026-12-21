import { defineConfig } from "vitest/config";
export default defineConfig({
  // HT-136: tests see the Teams screens (src/lib/teams.ts)
  test: { include: ["src/**/*.test.ts", "src/**/*.test.tsx", "scripts/**/*.test.mjs"], environment: "node", env: { VITE_HERSIR_TEAMS: "1" } },
});
