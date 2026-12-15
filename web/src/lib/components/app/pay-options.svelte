<script lang="ts">
	import CopyIcon from '@lucide/svelte/icons/copy';
	import CreditCardIcon from '@lucide/svelte/icons/credit-card';
	import WalletIcon from '@lucide/svelte/icons/wallet';
	import type { Schemas } from '#lib/api.js';
	import { isOnline } from '#lib/booking.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { toast } from '#lib/toast.svelte.js';

	/**
	 * Come si paga un dovuto: un pulsante per ogni pagamento online attivo, i dati del bonifico da
	 * copiare, i contanti e le istruzioni dell'ente. Mostra solo i metodi che arrivano dall'API.
	 */
	let {
		options: o,
		onpay,
		busy = false
	}: {
		options: Schemas['PaymentOptions'];
		/** Senza, i pulsanti dei pagamenti online non ci sono. */
		onpay?: (method: string) => void;
		busy?: boolean;
	} = $props();

	const online = $derived(onpay ? o.methods.filter(isOnline) : []);
	const payWith: Record<string, () => string> = {
		paypal: m.pay_with_paypal,
		card_test: m.pay_with_card_test
	};
	const iban = $derived((o.iban ?? '').replace(/(.{4})(?=.)/g, '$1 '));

	async function copy(text: string) {
		await navigator.clipboard.writeText(text);
		toast(m.bookable_link_copied());
	}
</script>

{#snippet line(label: string, value: string, raw?: string)}
	<div class="flex items-center justify-between gap-2 py-1.5">
		<div class="min-w-0">
			<dt class="text-xs text-muted-foreground">{label}</dt>
			<dd class="break-words">{value}</dd>
		</div>
		{#if raw}
			<Button
				variant="ghost"
				size="icon"
				aria-label={m.pay_copy({ what: label })}
				onclick={() => copy(raw)}
			>
				<CopyIcon />
			</Button>
		{/if}
	</div>
{/snippet}

<div class="flex flex-col gap-4 text-sm">
	{#if online.length}
		<div class="flex flex-col gap-2">
			{#each online as x (x)}
				<Button
					size="lg"
					class="w-full"
					variant={x === online[0] ? 'default' : 'outline'}
					disabled={busy}
					onclick={() => onpay!(x)}
				>
					{#if x === 'paypal'}<WalletIcon data-icon="inline-start" />
					{:else}<CreditCardIcon data-icon="inline-start" />{/if}
					{(payWith[x] ?? m.pay_with_card)()}
				</Button>
			{/each}
		</div>
	{/if}
	{#if o.iban}
		<section class="rounded-lg border p-4">
			<h3 class="font-medium">{m.pay_bank_title()}</h3>
			<dl class="mt-1 flex flex-col divide-y">
				{@render line(m.pay_bank_iban(), iban, o.iban)}
				{@render line(m.pay_bank_holder(), o.holder)}
				{@render line(m.pay_bank_reference(), o.reference, o.reference)}
				{@render line(m.pay_bank_amount(), money(o.amount_cents))}
			</dl>
			<p class="mt-2 text-muted-foreground">{m.pay_bank_hint()}</p>
		</section>
	{/if}
	{#if o.methods.includes('cash')}
		<section class="rounded-lg border p-4">
			<h3 class="font-medium">{m.pay_cash_title()}</h3>
			<p class="mt-1 text-muted-foreground">{m.pay_cash_hint()}</p>
		</section>
	{/if}
	{#if o.instructions}
		<p class="whitespace-pre-line text-muted-foreground">{o.instructions}</p>
	{:else if o.methods.length === 0}
		<p class="text-muted-foreground">{m.pay_none({ name: o.holder })}</p>
	{/if}
</div>
