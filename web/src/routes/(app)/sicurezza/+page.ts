import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, parent }) => {
	const { me } = await parent();
	return {
		twoFactor: await api<Schemas['TwoFactorStatus']>('/auth/2fa', { fetch }),
		// finché serve attivare la verifica in due passaggi l'API risponde solo a quella
		passkeys: me.two_factor_setup_required
			? []
			: await api<Schemas['PasskeyInfo'][]>('/auth/passkeys', { fetch }),
		apps: me.two_factor_setup_required
			? []
			: await api<Schemas['ConnectedApp'][]>('/oauth/grants', { fetch })
	};
};
