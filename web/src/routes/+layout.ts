import { api, type Schemas } from '#lib/api.js';
import type { LayoutLoad } from './$types';

// Back-office: rendering solo nel browser. Le pagine pubbliche (iscrizioni) potranno riattivare l'SSR.
export const ssr = false;

/** Ente del dominio: nome e se da qui si apre il back-office. */
export const load: LayoutLoad = async ({ fetch, url }) => ({
	// console, attivazione e testi legali sono della piattaforma, non di un ente
	site: ['/console', '/attiva', '/legale'].some((p) => url.pathname.startsWith(p))
		? ({
				name: 'Console',
				backoffice: false,
				backoffice_host: '',
				family_signup: false
			} satisfies Schemas['Site'])
		: await api<Schemas['Site']>('/site', { fetch })
});
