<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { page } from '$app/state';
	import { api, type Schemas } from '#lib/api.js';
	import AuthCard from '#lib/components/auth/auth-card.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	let pending = $state(false);

	/** Dove si torna, come il `success_url`/`cancel_url` di un provider vero: solo un percorso di
	 * questo sito, mai un altro indirizzo. */
	const back = $derived.by(() => {
		const b = page.url.searchParams.get('back');
		return b && b.startsWith('/') && !b.startsWith('//') && !b.includes('\\') ? b : null;
	});
	const backTo = (outcome: 'ok' | 'annullato') =>
		`${back}${back!.includes('?') ? '&' : '?'}pagamento=${outcome}`;

	/** Manda l'esito come farebbe il provider: un evento con il suo identificativo. */
	async function outcome(type: 'payment.succeeded' | 'payment.failed') {
		pending = true;
		try {
			await api('/webhooks/fake', {
				method: 'POST',
				body: {
					event_id: `evt_${crypto.randomUUID()}`,
					provider_ref: data.reference,
					type,
					fee_cents:
						type === 'payment.succeeded' ? Math.round(data.checkout.amount_cents * 0.015) + 25 : 0,
					created_at: new Date().toISOString()
				} satisfies Schemas['FakeEvent']
			});
			if (back) location.assign(backTo(type === 'payment.succeeded' ? 'ok' : 'annullato'));
			else await invalidateAll();
		} finally {
			pending = false;
		}
	}
</script>

<AuthCard title={m.fake_checkout_title()} description={m.fake_checkout_description()}>
	<div class="flex flex-col gap-4">
		<p class="text-2xl font-semibold tabular-nums">{money(data.checkout.amount_cents)}</p>
		<p class="text-sm text-muted-foreground">
			{m.fake_checkout_payee({ name: data.checkout.issuer })}
		</p>
		{#if data.checkout.status === 'pending'}
			<div class="flex flex-wrap gap-2">
				<Button disabled={pending} onclick={() => outcome('payment.succeeded')}>
					{m.fake_checkout_pay()}
				</Button>
				<Button variant="outline" disabled={pending} onclick={() => outcome('payment.failed')}>
					{m.fake_checkout_decline()}
				</Button>
				{#if back}
					<Button variant="ghost" disabled={pending} href={backTo('annullato')}>
						{m.fake_checkout_back()}
					</Button>
				{/if}
			</div>
		{:else}
			<Alert.Root variant={data.checkout.status === 'succeeded' ? 'default' : 'destructive'}>
				<Alert.Title>
					{data.checkout.status === 'succeeded'
						? m.fake_checkout_done()
						: data.checkout.status === 'cancelled'
							? m.fake_checkout_expired()
							: m.fake_checkout_failed()}
				</Alert.Title>
			</Alert.Root>
			{#if back}
				<Button
					variant="outline"
					href={backTo(data.checkout.status === 'succeeded' ? 'ok' : 'annullato')}
				>
					{m.fake_checkout_back()}
				</Button>
			{/if}
		{/if}
	</div>
</AuthCard>
