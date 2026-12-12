import { paraglideVitePlugin } from '@inlang/paraglide-js';
import tailwindcss from '@tailwindcss/vite';
import adapter from '@sveltejs/adapter-node';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

export default defineConfig(({ command }) => ({
	plugins: [
		tailwindcss(),
		sveltekit({
			compilerOptions: {
				// Force runes mode for the project, except for libraries. Can be removed in svelte 6.
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes('node_modules') ? undefined : true
			},
			adapter: adapter(),
			// Content Security Policy delle pagine: script solo dal sito, con il nonce di SvelteKit per quelli
			// in linea (anche quello del tema in `app.html`). Gli stili restano `'unsafe-inline'`: Svelte e
			// bits-ui scrivono attributi `style` (posizione dei popover, `style:`) che un nonce non copre, e
			// con un nonce nella direttiva il browser ignorerebbe `'unsafe-inline'`. Nessuna origine esterna:
			// Stripe e SSO sono reindirizzamenti, i font sono del pacchetto. `frame-ancestors` lo cambia
			// `hooks.server.ts` per le pagine /widget/….
			// shortcut: solo nella build, il server di sviluppo con la CSP non è stato provato;
			// per attivarla anche lì basta togliere la condizione dopo una prova nel browser
			csp:
				command === 'build'
					? {
							mode: 'auto',
							directives: {
								'default-src': ['self'],
								'script-src': ['self'],
								'style-src': ['self', 'unsafe-inline'],
								'img-src': ['self', 'data:', 'blob:'],
								'font-src': ['self', 'data:'],
								'connect-src': ['self'],
								'object-src': ['none'],
								'base-uri': ['self'],
								'form-action': ['self'],
								'frame-ancestors': ['none']
							}
						}
					: undefined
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
}));
