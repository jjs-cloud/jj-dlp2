import { defineConfig, loadEnv } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';

export default defineConfig(({ mode }) => {
  // Set JJDLP_HOST (e.g. http://192.168.1.50:8080) to proxy /api to a running jj-dlp host during `npm run dev`.
  const host = loadEnv(mode, process.cwd(), 'JJDLP_').JJDLP_HOST;
  return {
    plugins: [tailwindcss(), svelte()],
    build: {
      // Same output folder and asset prefix the jj-dlp host already serves (`out/`, `/_next/static/`).
      outDir: 'out',
      emptyOutDir: true,
      assetsDir: '_next/static',
    },
    server: host ? { proxy: { '/api': { target: host, changeOrigin: true } } } : {},
  };
});
