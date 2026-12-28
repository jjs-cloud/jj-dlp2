import { defineConfig, loadEnv } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';

// The one Node global used here, declared so that type checking does not need Node's typings.
declare const process: { cwd(): string };

export default defineConfig(({ mode }) => {
  // Set JJDLP_HOST (e.g. http://192.168.1.50:8080) to proxy /api to a running jj-dlp host during `npm run dev`.
  const host = loadEnv(mode, process.cwd(), 'JJDLP_').JJDLP_HOST;
  const buildTime = new Date().toISOString();
  return {
    // Stamped each time vite runs, shown on the Settings page.
    define: { __BUILD_TIME__: JSON.stringify(buildTime) },
    plugins: [tailwindcss(), svelte()],
    build: {
      // Same output folder and asset prefix the jj-dlp host already serves (`out/`, `/_next/static/`).
      outDir: 'out',
      emptyOutDir: true,
      assetsDir: '_next/static',
      // hls.js is one library (about 580 kB) that is only loaded when an HLS stream plays, so it cannot usefully be split.
      chunkSizeWarningLimit: 600,
    },
    server: host ? { proxy: { '/api': { target: host, changeOrigin: true } } } : {},
  };
});
