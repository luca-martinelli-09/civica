import { paraglideVitePlugin } from '@inlang/paraglide-js';
import tailwindcss from '@tailwindcss/vite';
import adapter from '@sveltejs/adapter-node';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

export default defineConfig({
	plugins: [
		tailwindcss(),
		sveltekit({
			compilerOptions: {
				// Force runes mode for the project, except for libraries. Can be removed in svelte 6.
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes('node_modules') ? undefined : true
			},
			adapter: adapter()
		}),

		paraglideVitePlugin({
			project: './project.inlang',
			outdir: './src/lib/paraglide',
			emitTsDeclarations: true,
			// Back-office senza prefisso di lingua negli URL: preferenza salvata, poi browser, poi italiano.
			strategy: ['cookie', 'preferredLanguage', 'baseLocale']
		})
	],
	server: {
		// Ogni ente è un sottodominio: ente-a.localhost:5173, ente-b.localhost:5173…
		allowedHosts: ['.localhost'],
		// i testi legali stanno in docs/legale, fuori dal frontend
		fs: { allow: ['.', '../docs/legale'] },
		// porte da .env (le carica `npm run dev` dalla radice): WEB_PORT per le pagine, BIND per l'API
		port: Number(process.env.WEB_PORT ?? 5180),
		strictPort: true,
		// L'API riceve lo stesso Host del browser e da lì risolve l'ente.
		proxy: {
			'/api': { target: `http://${process.env.BIND ?? '127.0.0.1:3110'}`, changeOrigin: false }
		}
	}
});
