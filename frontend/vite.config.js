import { defineConfig, loadEnv } from 'vite';
import react from '@vitejs/plugin-react';

export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, '.', '');
  const rustOrigin = env.SNAIL_RUST_ORIGIN || 'http://127.0.0.1:3000';
  return {
    plugins: [react()],
    server: { proxy: {
      '/api': { target: rustOrigin, changeOrigin: false },
      '/health': { target: rustOrigin, changeOrigin: false },
    } },
  };
});
