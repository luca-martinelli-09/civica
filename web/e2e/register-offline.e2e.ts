/**
 * Registro senza rete (F6): con la build di produzione e il suo service worker, la settimana e la
 * lezione già viste si aprono senza rete, il salvataggio resta in coda sul telefono e arriva al
 * server quando la rete torna, senza doppioni.
 *
 * Richiede l'API in esecuzione e l'ente di sviluppo: `E2E_TENANT` (predefinito `ente-b`),
 * `DEV_SEED_EMAIL` e `DEV_SEED_PASSWORD` dall'`.env` del progetto.
 */
import { expect, test } from '@playwright/test';

// i testi dell'interfaccia sono quelli italiani
test.use({ locale: 'it-IT' });

const tenant = process.env.E2E_TENANT ?? 'ente-b';
const base = `http://${tenant}.localhost:4173`;

test('una lezione registrata senza rete arriva al server quando la rete torna', async ({
	page,
	context
}) => {
	const email = process.env.DEV_SEED_EMAIL;
	const password = process.env.DEV_SEED_PASSWORD;
	test.skip(!email || !password, 'servono DEV_SEED_EMAIL e DEV_SEED_PASSWORD');
	const api = context.request;
	const login = await api.post(`${base}/api/auth/login`, { data: { email, password } });
	expect(login.status()).toBe(204);

	// un'offerta di prova con una lezione domani alle 17
	const [types, units] = await Promise.all([
		api.get(`${base}/api/offer-types`).then((r) => r.json()),
		api.get(`${base}/api/units`).then((r) => r.json())
	]);
	const tomorrow = new Date(Date.now() + 86_400_000).toLocaleDateString('sv');
	const code = `e2e-${Date.now()}`;
	const offer = await api
		.post(`${base}/api/offers`, {
			data: {
				code,
				name: `Prova offline ${code}`,
				offer_type_id: types[0].id,
				section_id: units[0].id,
				status: 'draft',
				starts_on: tomorrow,
				ends_on: tomorrow
			}
		})
		.then((r) => r.json());
	await api.post(`${base}/api/offers/${offer.id}/schedules`, {
		data: { dtstart: `${tomorrow}T17:00:00`, duration_minutes: 60, rrule: null }
	});
	await api.post(`${base}/api/offers/${offer.id}/occurrences/generation`, { data: {} });
	const occurrences = await api
		.get(`${base}/api/occurrences`, {
			params: {
				from: `${tomorrow}T00:00:00Z`,
				to: `${tomorrow}T23:59:59Z`,
				offer_id: offer.id
			}
		})
		.then((r) => r.json());
	const lesson: string = occurrences[0].id;

	// con la rete: il service worker prende il controllo e tiene la copia di settimana e lezione
	await page.goto(`${base}/registro?settimana=${tomorrow}`);
	await page.waitForFunction(() => navigator.serviceWorker.ready.then(() => true));
	await page.reload();
	await expect(page.locator(`a[href="/registro/${lesson}"]`)).toBeVisible();
	await page.goto(`${base}/registro/${lesson}`);
	await expect(page.getByRole('button', { name: 'Salva il registro' })).toBeVisible();

	// senza rete: la settimana e la lezione si aprono dalla copia, il salvataggio va in coda
	await context.setOffline(true);
	await page.goto(`${base}/registro?settimana=${tomorrow}`);
	await page.locator(`a[href="/registro/${lesson}"]`).click();
	await page.fill('#topic', 'Registrata senza rete');
	await page.getByRole('button', { name: 'Salva il registro' }).click();
	await expect(page.getByText('in attesa di rete')).toBeVisible();

	// torna la rete: la coda si svuota e il server ha la registrazione
	await context.setOffline(false);
	await page.evaluate(() => dispatchEvent(new Event('online')));
	await expect
		.poll(() => page.evaluate(() => localStorage.getItem('register-queue') ?? '{}'))
		.toBe('{}');
	const saved = await api.get(`${base}/api/occurrences/${lesson}`).then((r) => r.json());
	expect(saved.content.topic).toBe('Registrata senza rete');
	expect(saved.occurrence.state).not.toBeNull();
});
