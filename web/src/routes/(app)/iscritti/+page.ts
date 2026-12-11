import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Gli stati del filtro rapido: quelli della card dell'offerta. */
const SEGMENTS: Record<string, string> = {
	active: 'active,trial',
	pending: 'pending_approval,pending_signature,pending_payment',
	waitlist: 'waitlisted,place_offered',
	ended: 'withdrawn,rejected,transferred'
};

export const load: PageLoad = async ({ fetch, url }) => {
	const get = (k: string) => url.searchParams.get(k);
	const stato = get('stato') ?? 'active';
	const query = new URLSearchParams();
	if (get('cerca')) query.set('q', get('cerca')!);
	if (stato in SEGMENTS) query.set('status', SEGMENTS[stato]);
	if (get('offerta')) query.set('offer', get('offerta')!);
	if (get('stagione')) query.set('season', get('stagione')!);
	if (get('pagamento')) query.set('payment', get('pagamento')!);
	const n = Number(get('pagina'));
	if (n > 1) query.set('page', String(n));
	const [enrollments, offers, seasons] = await Promise.all([
		api<Schemas['Page_EnrollmentRow']>(`/enrollments?${query}`, { fetch }),
		api<Schemas['Offer'][]>('/offers', { fetch }),
		api<Schemas['Season'][]>('/seasons', { fetch })
	]);
	return { enrollments, offers, seasons };
};
