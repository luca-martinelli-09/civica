/**
 * Server MCP: un client registrato chiede l'accesso, chi non ha fatto l'accesso passa dal login e
 * torna al consenso, concede la sola lettura e torna al client col codice; poi revoca il client da
 * Sicurezza.
 *
 * Richiede l'API in esecuzione e gli enti d'esempio creati con `ops/cargo.sh run -- db:seed examples`,
 * con `DEV_SEED_EMAIL` e `DEV_SEED_PASSWORD` dall'`.env` del progetto.
 */
import { expect, test } from '@playwright/test';

test.use({ locale: 'it-IT' });

const base = 'http://esempio-sport.localhost:4173';
const redirect = 'http://localhost:33418/callback';

test('consenso e revoca di un client MCP', async ({ page, request }) => {
	const email = process.env.DEV_SEED_EMAIL;
	const password = process.env.DEV_SEED_PASSWORD;
	test.skip(!email || !password, 'servono DEV_SEED_EMAIL e DEV_SEED_PASSWORD');

	const name = `Assistente ${Date.now()}`;
	const registered = await request.post(`${base}/api/oauth/register`, {
		data: { client_name: name, redirect_uris: [redirect] }
	});
	expect(registered.status()).toBe(201);
	const { client_id } = await registered.json();
	const query = new URLSearchParams({
		response_type: 'code',
		client_id,
		redirect_uri: redirect,
		code_challenge: 'E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM',
		code_challenge_method: 'S256',
		scope: 'read',
		state: 's1'
	});
	// il client in ascolto sul computer: qui basta che la pagina risponda
	await page.route(`${redirect}**`, (route) => route.fulfill({ body: 'ok' }));

	await page.goto(`${base}/autorizza?${query}`);
	await expect(page).toHaveURL(/\/login\?next=%2Fautorizza/);
	await page.getByLabel('Email').fill(email!);
	await page.getByLabel('Password').fill(password!);
	await page.getByRole('button', { name: 'Accedi', exact: true }).click();

	await expect(page.getByRole('heading', { name: `Collegare ${name}?` })).toBeVisible();
	await expect(page.getByText('Solo lettura: vede quello che vedi tu')).toBeVisible();
	await expect(page.getByText('Dopo la scelta tornerai su localhost:33418.')).toBeVisible();
	await page.screenshot({ path: test.info().outputPath('consenso.png') });
	await page.getByRole('button', { name: 'Consenti' }).click();
	await page.waitForURL(/localhost:33418\/callback\?code=[0-9a-f]{64}&state=s1&iss=/);

	await page.goto(`${base}/sicurezza`);
	await expect(page.getByRole('heading', { name: 'App collegate' })).toBeVisible();
	const app = page.getByRole('listitem').filter({ hasText: name });
	await expect(app).toContainText('Solo lettura');
	await page.screenshot({ path: test.info().outputPath('app-collegate.png'), fullPage: true });
	await app.getByRole('button', { name: `Revoca l'accesso di ${name}` }).click();
	await expect(app).toHaveCount(0);
});
