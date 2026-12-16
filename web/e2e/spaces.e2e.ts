/**
 * Le impostazioni di ogni spazio degli enti d'esempio si aprono senza errori, anche
 * quando le regole salvate non hanno un campo facoltativo (es. `max_per_person` assente).
 *
 * Richiede l'API in esecuzione e gli enti d'esempio, con `DEV_SEED_EMAIL` e `DEV_SEED_PASSWORD`.
 * Alcuni errori di Svelte (es. `props_invalid_value`) escono solo in sviluppo: con
 * `E2E_PORT=5180` la prova gira sul server di `ops/dev.sh` invece che sulla build.
 */
import { expect, test } from '@playwright/test';

test.use({ locale: 'it-IT' });

for (const slug of ['esempio-sport', 'esempio-banda', 'esempio-aps', 'esempio-oratorio']) {
	test(`${slug}: le pagine degli spazi si aprono`, async ({ page }) => {
		const email = process.env.DEV_SEED_EMAIL;
		const password = process.env.DEV_SEED_PASSWORD;
		test.skip(!email || !password, 'servono DEV_SEED_EMAIL e DEV_SEED_PASSWORD');
		const base = `http://${slug}.localhost:${process.env.E2E_PORT ?? '4173'}`;

		await page.goto(`${base}/login`);
		await page.getByLabel('Email').fill(email!);
		await page.getByLabel('Password').fill(password!);
		await page.getByRole('button', { name: 'Accedi', exact: true }).click();
		await expect(page).toHaveURL(`${base}/`);

		const spaces: { id: string }[] = await (await page.request.get(`${base}/api/spaces`)).json();
		for (const { id } of spaces) {
			const errors: string[] = [];
			page.on('pageerror', (e) => errors.push(e.message));
			// gli errori di Svelte durante l'idratazione arrivano come errori della console
			page.on('console', (msg) => msg.type() === 'error' && errors.push(msg.text()));
			await page.goto(`${base}/prenotazioni/spazi/${id}`, { waitUntil: 'networkidle' });
			await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
			await expect(page.getByText('Qualcosa non ha funzionato')).toHaveCount(0);
			expect(errors, id).toEqual([]);
			page.removeAllListeners('pageerror');
			page.removeAllListeners('console');
		}
	});
}
