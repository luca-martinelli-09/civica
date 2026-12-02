/**
 * Ingresso senza rete (F8): due telefoni di volontari perdono la rete e fanno entrare lo stesso
 * biglietto; quando la rete torna i passaggi arrivano al server, il biglietto risulta entrato una
 * volta sola e il secondo passaggio resta come doppio da guardare.
 *
 * Richiede l'API in esecuzione e l'ente di sviluppo: `E2E_TENANT` (predefinito `ente-b`),
 * `DEV_SEED_EMAIL` e `DEV_SEED_PASSWORD` dall'`.env` del progetto.
 */
import { expect, test, type Browser } from '@playwright/test';

test.use({ locale: 'it-IT' });

const tenant = process.env.E2E_TENANT ?? 'ente-b';
const base = `http://${tenant}.localhost:4173`;

async function phone(browser: Browser, access: string) {
	const context = await browser.newContext({
		locale: 'it-IT',
		viewport: { width: 390, height: 844 }
	});
	const page = await context.newPage();
	await page.goto(`${base}/ingresso`);
	// il service worker deve prendere la pagina, per riaprirla senza rete
	await page.waitForFunction(() => navigator.serviceWorker.ready.then(() => true));
	await page.getByLabel("Codice d'accesso").fill(access);
	await page.getByRole('button', { name: "Apri l'ingresso" }).click();
	await expect(page.getByText('entrati')).toBeVisible();
	await page.reload();
	await expect(page.getByText('entrati')).toBeVisible();
	return { context, page };
}

test('due telefoni senza rete: un biglietto entra una volta, il doppio resta da guardare', async ({
	browser,
	request
}) => {
	const email = process.env.DEV_SEED_EMAIL;
	const password = process.env.DEV_SEED_PASSWORD;
	test.skip(!email || !password, 'servono DEV_SEED_EMAIL e DEV_SEED_PASSWORD');
	const login = await request.post(`${base}/api/auth/login`, { data: { email, password } });
	expect(login.status()).toBe(204);

	const units = await request.get(`${base}/api/units`).then((r) => r.json());
	const code = `e2e-${Date.now()}`;
	const tomorrow = new Date(Date.now() + 86_400_000);
	const event = await request
		.post(`${base}/api/events`, {
			data: {
				code,
				name: `Festa ${code}`,
				section_id: units[0].id,
				status: 'published',
				dates: [
					{
						starts_at: tomorrow.toISOString(),
						ends_at: new Date(tomorrow.getTime() + 4 * 3_600_000).toISOString()
					}
				],
				ticket_types: [{ code: 'ingresso', name: 'Ingresso', price_cents: 0 }]
			}
		})
		.then((r) => r.json());
	const created = await request
		.get(`${base}/api/events`)
		.then((r) => r.json())
		.then((all: { id: string; ticket_types: { id: string }[] }[]) =>
			all.find((e) => e.id === event.id)
		);
	const [ticket] = await request
		.post(`${base}/api/ticket-types/${created!.ticket_types[0].id}/tickets`, {
			data: { holder_name: 'Anna Neri', quantity: 1, payment_method: 'free' }
		})
		.then((r) => r.json());
	await request.put(`${base}/api/events/${event.id}/checkin-lists`, {
		data: [{ code: 'cancello', name: 'Cancello' }]
	});
	const [list] = await request
		.get(`${base}/api/events/${event.id}/checkin-lists`)
		.then((r) => r.json());
	const access = await request
		.post(`${base}/api/checkin-lists/${list.id}/accesses`, {
			data: { label: 'Volontari', valid_until: new Date(tomorrow.getTime() + 6 * 3_600_000) }
		})
		.then((r) => r.json());

	const a = await phone(browser, access.code);
	const b = await phone(browser, access.code);
	for (const p of [a, b]) {
		await p.context.setOffline(true);
		await p.page.getByLabel('Codice del biglietto').fill(ticket.code);
		await p.page.getByRole('button', { name: 'Controlla' }).click();
		await expect(p.page.getByText('Può entrare')).toBeVisible();
		await expect(p.page.getByText('1 da caricare')).toBeVisible();
		// sullo stesso telefono il secondo passaggio si ferma anche senza rete
		await p.page.getByLabel('Codice del biglietto').fill(ticket.code);
		await p.page.getByRole('button', { name: 'Controlla' }).click();
		await expect(p.page.getByText('Già entrato')).toBeVisible();
	}
	// la pagina si riapre senza rete, con la coda
	await a.page.reload();
	await expect(a.page.getByText('1 da caricare')).toBeVisible();

	for (const p of [a, b]) {
		await p.context.setOffline(false);
		await p.page.evaluate(() => dispatchEvent(new Event('online')));
		await expect(p.page.getByText('da caricare')).toBeHidden();
	}
	const [after] = await request
		.get(`${base}/api/events/${event.id}/checkin-lists`)
		.then((r) => r.json());
	expect([after.passed, after.duplicates]).toEqual([1, 1]);
});
