import { api, type Schemas } from '#lib/api.js';
import { DEFAULT_THEME } from '#lib/site-theme.js';
import type { LayoutLoad } from './$types';

// Back-office: rendering solo nel browser. Le pagine pubbliche (iscrizioni) potranno riattivare l'SSR.
export const ssr = false;

/** Ente del dominio: nome e se da qui si apre il back-office. */
// Il percorso si legge senza farne una dipendenza (`untrack`): altrimenti SvelteKit rifarebbe questo
// load, e con lui quelli che chiamano `parent()`, a ogni cambio di pagina.
export const load: LayoutLoad = async ({ fetch, url, untrack }) => ({
	// console, attivazione e testi legali sono della piattaforma, non di un ente
	site: untrack(() => ['/console', '/attiva', '/legale'].some((p) => url.pathname.startsWith(p)))
		? ({
				name: 'Console',
				backoffice: false,
				backoffice_host: '',
				family_signup: false,
				theme: DEFAULT_THEME
			} satisfies Schemas['Site'])
		: await api<Schemas['Site']>('/site', { fetch })
});
