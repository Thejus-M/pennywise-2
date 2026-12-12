import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

export default defineConfig({
	plugins: [
		sveltekit({
			compilerOptions: {
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes('node_modules') ? undefined : true
			},
			// A single-page app: the Rust server falls back to index.html.
			adapter: adapter({ fallback: 'index.html', precompress: false })
		})
	],
	server: {
		proxy: { '/api': { target: 'http://127.0.0.1:8787', changeOrigin: false } }
	}
});
