/**
 * Profili completi (F14): ognuno dei quattro enti d'esempio si apre dal browser con la segreteria,
 * mostra le persone, il libro soci e (se il profilo ha corsi) l'offerta con l'iscrizione pagata.
 *
 * Richiede l'API in esecuzione e gli enti d'esempio creati con `ops/cargo.sh run -- db:seed examples`,
 * con `DEV_SEED_EMAIL` e `DEV_SEED_PASSWORD` dall'`.env` del progetto.
 */
import { expect, test } from '@playwright/test';

test.use({ locale: 'it-IT' });

const examples = [
	{ slug: 'esempio-sport', offer: 'Corso 2026/27' },
	{ slug: 'esempio-banda', offer: 'Corso collettivo 2026/27' },
	{ slug: 'esempio-aps', offer: null },
	{ slug: 'esempio-oratorio', offer: 'Grest 2026/27' }
];

for (const { slug, offer } of examples) {
	test(`${slug}: persone, soci e iscrizioni dal browser`, async ({ page }) => {
		const email = process.env.DEV_SEED_EMAIL;
		const password = process.env.DEV_SEED_PASSWORD;
		test.skip(!email || !password, 'servono DEV_SEED_EMAIL e DEV_SEED_PASSWORD');
		const base = `http://${slug}.localhost:4173`;

		await page.goto(`${base}/login`);
		await page.getByLabel('Email').fill(email!);
		await page.getByLabel('Password').fill(password!);
		await page.getByRole('button', { name: 'Accedi', exact: true }).click();
		await expect(page).toHaveURL(`${base}/`);

		await page.goto(`${base}/persone`);
		await expect(page.getByText('Ferri Sofia')).toBeVisible();
		await expect(page.getByText('Bassi Luca')).toBeVisible();

		await page.goto(`${base}/soci`);
		await expect(page.getByRole('row', { name: /Ferri Giulia/ })).toBeVisible();
		await expect(page.getByRole('row', { name: /Bassi Luca/ })).toBeVisible();

		if (offer) {
			await page.goto(`${base}/offerte`);
			await page.getByText(offer).first().click();
			await expect(page.getByText('Ferri Sofia').first()).toBeVisible();
		}
	});
}
