<script lang="ts">
	import type { Snippet } from 'svelte';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import type { Schemas } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type PaymentActions from './payment-actions.svelte';

	/** Il menu ⋯ di un incasso: le stesse voci nella scheda, in prima nota e nel dettaglio. */
	let {
		payment: p,
		actions,
		label,
		children
	}: {
		payment: Schemas['PersonPayment'];
		actions: PaymentActions;
		/** Il nome della riga, per il pulsante. */
		label: string;
		/** Voci in più in cima (apri il dettaglio, la scheda, assegna il conto). */
		children?: Snippet;
	} = $props();
</script>

<DropdownMenu.Root>
	<DropdownMenu.Trigger>
		{#snippet child({ props })}
			<Button {...props} variant="ghost" size="icon-sm" aria-label={m.pay_actions({ name: label })}>
				<EllipsisIcon />
			</Button>
		{/snippet}
	</DropdownMenu.Trigger>
	<DropdownMenu.Content align="end">
		{#if children}
			{@render children()}
			<DropdownMenu.Separator />
		{/if}
		{#if p.receipt_id}
			<DropdownMenu.Item>
				{#snippet child({ props })}
					<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- PDF dell'API -->
					<a {...props} href="/api/fiscal-documents/{p.receipt_id}/pdf" download>
						<FileDownIcon />{m.pay_receipt_download({ number: p.receipt_number ?? '' })}
					</a>
				{/snippet}
			</DropdownMenu.Item>
		{:else if p.status === 'succeeded' && p.method !== 'credit' && !p.void_reason}
			<DropdownMenu.Item onSelect={() => actions.issueReceipt(p)}
				>{m.receipts_issue()}</DropdownMenu.Item
			>
		{/if}
		{#if p.credit_note_id}
			<DropdownMenu.Item>
				{#snippet child({ props })}
					<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- PDF dell'API -->
					<a {...props} href="/api/fiscal-documents/{p.credit_note_id}/pdf" download>
						<FileDownIcon />{m.credit_note_number({ number: p.credit_note_number ?? '' })}
					</a>
				{/snippet}
			</DropdownMenu.Item>
		{/if}
		{#if p.available_cents > 0}
			<DropdownMenu.Item onSelect={() => actions.start('refund', p)}>
				{m.refund_action({ amount: money(p.available_cents) })}
			</DropdownMenu.Item>
		{/if}
		{#if p.receipt_id && p.reversed_cents === 0}
			<DropdownMenu.Item onSelect={() => actions.start('reissue', p)}>
				{m.reissue_action()}
			</DropdownMenu.Item>
		{/if}
		{#if (p.receipt_id && p.reversed_cents < p.amount_cents) || p.can_void}
			<DropdownMenu.Separator />
		{/if}
		{#if p.receipt_id && p.reversed_cents < p.amount_cents}
			<DropdownMenu.Item variant="destructive" onSelect={() => actions.start('reverse', p)}>
				{m.credit_note_action()}
			</DropdownMenu.Item>
		{/if}
		{#if p.can_void}
			<DropdownMenu.Item variant="destructive" onSelect={() => actions.start('void', p)}>
				{m.void_action()}
			</DropdownMenu.Item>
		{/if}
		{#if !p.can_void && !p.void_reason && p.status === 'succeeded'}
			<DropdownMenu.Item disabled>
				<span class="text-xs whitespace-normal">{m.money_void_blocked()}</span>
			</DropdownMenu.Item>
		{/if}
	</DropdownMenu.Content>
</DropdownMenu.Root>
