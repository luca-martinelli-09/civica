<script lang="ts">
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { payMethods } from '#lib/booking.js';
	import { m } from '#lib/paraglide/messages.js';
	import { reload } from '#lib/reload.js';
	import BankDialog from './bank-dialog.svelte';
	import { input } from './input.js';
	import PaypalDialog from './paypal-dialog.svelte';
	import type { PageProps } from './$types';

	/**
	 * Con che cosa si paga, per entità: carta (Stripe), PayPal, bonifico e contanti, ognuno con il
	 * suo interruttore e il suo collegamento. Un provider nuovo è un'altra riga di questo elenco.
	 */
	let { data }: PageProps = $props();

	type Entity = Schemas['EntityPaymentMethods'];
	type Method = Schemas['MethodState'];

	let bankDialog: BankDialog;
	let paypalDialog: PaypalDialog;
	let confirmation = $state<Confirmation | null>(null);
	let failed = $state<{ entity: string; message: string } | null>(null);
	let busy = $state(false);

	async function run(e: Entity, work: () => Promise<unknown>) {
		busy = true;
		failed = null;
		try {
			await work();
		} catch (err) {
			failed = {
				entity: e.legal_entity_id,
				message:
					err instanceof ApiError
						? [err.message, err.detail].filter(Boolean).join(' · ')
						: m.error_internal()
			};
		} finally {
			// anche se non riesce: l'interruttore torna allo stato vero
			await reload();
			busy = false;
		}
	}

	function toggle(e: Entity, code: string, on: boolean) {
		// il bonifico si accende insieme al suo IBAN
		if (code === 'bank_transfer' && on && !e.iban) return bankDialog.edit(e, true);
		return run(e, () =>
			api(`/legal-entities/${e.legal_entity_id}/payment-methods`, {
				method: 'PUT',
				body: input(e, code, on)
			})
		);
	}
	const connectStripe = (e: Entity) =>
		run(e, async () => {
			const link = await api<Schemas['StripeLink']>(
				`/legal-entities/${e.legal_entity_id}/stripe-onboarding`,
				{ method: 'POST' }
			);
			location.assign(link.url);
		});

	/** Cosa manca o com'è collegato, in una frase. */
	function detail(e: Entity, x: Method) {
		if (x.code === 'card') {
			if (e.stripe_charges_enabled) return m.pm_card_ready();
			if (e.test_payments) return m.pm_card_test();
			if (!e.stripe_available) return m.pm_card_platform();
			return e.stripe_charges_enabled === false ? m.pm_card_incomplete() : m.pm_card_connect();
		}
		if (x.code === 'paypal')
			return !e.paypal
				? m.pm_paypal_connect()
				: e.paypal.environment === 'sandbox'
					? m.pm_paypal_sandbox()
					: m.pm_paypal_ready();
		if (x.code === 'bank_transfer') return e.iban ? `IBAN ${e.iban}` : m.pm_bank_missing();
		return m.pm_cash_hint();
	}
</script>

<svelte:head><title>{m.pm_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.pm_title()} description={m.pm_description()} />

{#if data.entities.length === 0}
	<EmptyState title={m.rem_no_entities()} />
{/if}
{#each data.entities as e (e.legal_entity_id)}
	<PageSection title={e.name}>
		<ul class="-my-2 flex flex-col divide-y">
			{#each e.methods as x (x.code)}
				{@const id = `pm-${e.legal_entity_id}-${x.code}`}
				<li class="flex flex-wrap items-center gap-x-4 gap-y-2 py-4">
					<Switch
						{id}
						aria-describedby="{id}-detail"
						disabled={busy}
						bind:checked={() => x.enabled, (on) => void toggle(e, x.code, on)}
					/>
					<div class="flex min-w-0 flex-1 basis-48 flex-col gap-0.5">
						<span class="flex flex-wrap items-center gap-2">
							<label for={id} class="font-medium">{payMethods[x.code]?.() ?? x.code}</label>
							{#if x.enabled && x.ready}<Chip tone="success">{m.pm_active()}</Chip>
							{:else if x.enabled}<Chip tone="warning">{m.pm_to_connect()}</Chip>
							{:else}<Chip tone="muted">{m.pm_off()}</Chip>{/if}
						</span>
						<span id="{id}-detail" class="text-sm break-words text-muted-foreground"
							>{detail(e, x)}</span
						>
					</div>
					<div class="flex flex-wrap gap-2">
						{#if x.code === 'card' && e.stripe_available && !e.stripe_charges_enabled}
							<Button variant="outline" size="sm" disabled={busy} onclick={() => connectStripe(e)}>
								{e.stripe_charges_enabled === false
									? m.org_stripe_resume()
									: m.org_stripe_connect()}
							</Button>
						{:else if x.code === 'paypal'}
							<Button variant="outline" size="sm" onclick={() => paypalDialog.edit(e)}>
								{e.paypal ? m.pm_paypal_keys() : m.pm_paypal_connect_button()}
							</Button>
							{#if e.paypal}
								<Button
									variant="ghost"
									size="sm"
									onclick={() =>
										(confirmation = {
											title: m.pm_paypal_disconnect_confirm(),
											detail: e.name,
											run: () =>
												api(`/legal-entities/${e.legal_entity_id}/paypal`, { method: 'DELETE' })
										})}>{m.pm_paypal_disconnect()}</Button
								>
							{/if}
						{:else if x.code === 'bank_transfer'}
							<Button variant="outline" size="sm" onclick={() => bankDialog.edit(e)}>
								{m.edit()}
							</Button>
						{/if}
					</div>
				</li>
			{/each}
		</ul>
		{#if e.instructions}
			<p class="text-sm whitespace-pre-line text-muted-foreground">
				<span class="font-medium text-foreground">{m.org_payment_instructions()}:</span>
				{e.instructions}
			</p>
		{/if}
		{#if failed?.entity === e.legal_entity_id}<ErrorAlert message={failed.message} />{/if}
	</PageSection>
{/each}

<BankDialog bind:this={bankDialog} />
<PaypalDialog bind:this={paypalDialog} />
<ConfirmDialog bind:confirmation />
