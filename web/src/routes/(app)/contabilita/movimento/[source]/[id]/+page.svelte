<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import EntryDialog from '#lib/components/accounting/entry-dialog.svelte';
	import MovementDeleteDialog from '#lib/components/accounting/movement-delete-dialog.svelte';
	import MovementEditDialog from '#lib/components/accounting/movement-edit-dialog.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import PaymentActions from '#lib/components/accounting/payment-actions.svelte';
	import PaymentMenu from '#lib/components/accounting/payment-menu.svelte';
	import { editable, elsewhere, methodLabel, paymentState } from '#lib/movements.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { cn } from '#lib/utils.js';
	import type { PageProps } from './$types';

	/** Il dettaglio di un movimento: da dove viene, come è classificato, cosa si può correggere. */
	let { data }: PageProps = $props();

	const mv = $derived(data.movements[0]);
	const back = resolve('/(app)/contabilita');
	const sources: Record<string, () => string> = {
		payment: m.ledger_source_payment,
		payment_fee: m.ledger_source_fee,
		refund: m.ledger_source_refund,
		compensation: m.ledger_source_compensation,
		expense_claim: m.ledger_source_claim,
		expense: m.ledger_source_expense,
		cash_entry: m.ledger_source_entry,
		cash_transfer: m.ledger_source_transfer
	};
	const active = $derived(data.accounts.accounts.filter((a) => a.active));
	let entryOpen = $state(false);
	let editOpen = $state(false);
	let removeOpen = $state(false);
	let actions = $state<PaymentActions>();
	const personHref = $derived(
		mv.person_id
			? `${resolve('/(app)/persone/[id]', { id: mv.person_id })}?sezione=pagamenti`
			: null
	);
</script>

<svelte:head><title>{sources[mv.source]?.() ?? mv.source} · {data.site.name}</title></svelte:head>

<PageHeader
	crumbs={[{ label: m.ledger_title(), href: back }]}
	title={mv.counterpart ?? mv.description}
	description={sources[mv.source]?.()}
>
	{#if mv.source === 'expense'}
		<Button
			variant="outline"
			href={`${resolve('/(app)/contabilita/spesa')}?modifica=${mv.source_id}`}
			>{m.ledger_edit()}</Button
		>
	{:else if mv.source === 'cash_entry'}
		<Button variant="outline" onclick={() => (entryOpen = true)}>{m.ledger_edit()}</Button>
	{:else if editable.has(mv.source)}
		<Button variant="outline" onclick={() => (editOpen = true)}>{m.ledger_edit()}</Button>
	{/if}
	{#if editable.has(mv.source) && !data.payment}
		<RowMenu
			name={mv.counterpart ?? mv.description}
			actions={[{ label: m.ledger_delete(), onselect: () => (removeOpen = true) }]}
		/>
	{/if}
	{#if data.payment && actions}
		<PaymentMenu payment={data.payment} {actions} label={mv.counterpart ?? mv.description}>
			<DropdownMenu.Item variant="destructive" onSelect={() => (removeOpen = true)}
				>{m.ledger_delete()}</DropdownMenu.Item
			>
		</PaymentMenu>
	{/if}
</PageHeader>

{#if elsewhere[mv.source]}
	<Alert.Root>
		<Alert.Description>{elsewhere[mv.source]()}</Alert.Description>
	</Alert.Root>
{/if}

<PageSection title={m.ledger_detail()}>
	<p
		class={cn(
			'text-3xl font-semibold tabular-nums',
			mv.transfer && 'text-muted-foreground',
			!mv.transfer && mv.amount_cents < 0 && 'text-destructive'
		)}
	>
		{money(data.movements.reduce((s, x) => s + x.amount_cents, 0))}
	</p>
	<dl class="grid gap-x-6 gap-y-3 text-sm sm:grid-cols-2 lg:grid-cols-3">
		<div>
			<dt class="text-muted-foreground">{m.ledger_date()}</dt>
			<dd>{date(mv.day)}</dd>
		</div>
		{#each data.movements as x (x.cash_account_id + String(x.amount_cents))}
			<div>
				<dt class="text-muted-foreground">{m.ledger_account()}</dt>
				<dd>
					{x.cash_account_name ?? m.ledger_no_account()}
					{#if data.movements.length > 1}<span class="tabular-nums">· {money(x.amount_cents)}</span
						>{/if}
				</dd>
			</div>
		{/each}
		{#if mv.counterpart}
			<div>
				<dt class="text-muted-foreground">{m.ledger_counterpart()}</dt>
				<dd>
					<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
					{#if personHref}<a class="underline-offset-4 hover:underline" href={personHref}
							>{mv.counterpart}</a
						>{:else}{mv.counterpart}{/if}
				</dd>
			</div>
		{/if}
		{#if data.payment}
			{@const p = data.payment}
			{@const state = paymentState(p)}
			<div>
				<dt class="text-muted-foreground">{m.pay_col_status()}</dt>
				<dd><Badge variant={state.variant}>{state.label}</Badge></dd>
			</div>
			<div>
				<dt class="text-muted-foreground">{m.pay_col_method()}</dt>
				<dd>{methodLabel(p.method)}</dd>
			</div>
			{#if p.receipt_id}
				<div>
					<dt class="text-muted-foreground">{m.pay_col_receipt()}</dt>
					<dd>
						<Button
							variant="link"
							class="h-auto p-0"
							href="/api/fiscal-documents/{p.receipt_id}/pdf"
							download>{p.receipt_number}</Button
						>
						{#if p.credit_note_number}· {m.credit_note_number({
								number: p.credit_note_number
							})}{/if}
					</dd>
				</div>
			{/if}
		{/if}
		<div class="sm:col-span-2 lg:col-span-3">
			<dt class="text-muted-foreground">{m.ledger_description_label()}</dt>
			<dd>{mv.description || '—'}</dd>
		</div>
		{#if mv.nature || mv.sections}
			<div>
				<dt class="text-muted-foreground">{m.revenue_nature()}</dt>
				<dd>{[mv.nature, mv.sections].filter(Boolean).join(' · ')}</dd>
			</div>
		{/if}
		<div>
			<dt class="text-muted-foreground">{m.ledger_classification()}</dt>
			<dd class="flex flex-wrap gap-1">
				{#if mv.cost_center_name}<Badge variant="secondary">{mv.cost_center_name}</Badge>{/if}
				{#each mv.tags as t (t)}<Badge variant="outline">{t}</Badge
					>{:else}{#if !mv.cost_center_name}—{/if}{/each}
			</dd>
		</div>
		{#if mv.report_lines}
			<div>
				<dt class="text-muted-foreground">{m.ledger_report_line()}</dt>
				<dd>{mv.report_lines}</dd>
			</div>
		{/if}
		{#if data.expense?.has_attachment}
			<div>
				<dt class="text-muted-foreground">{m.ledger_receipt()}</dt>
				<dd>
					<Button
						variant="link"
						class="h-auto p-0"
						href={`/api/expenses/${mv.source_id}/attachment`}
						download>{m.ledger_receipt_download()}</Button
					>
				</dd>
			</div>
		{/if}
	</dl>
</PageSection>

<EntryDialog bind:open={entryOpen} accounts={active} editing={mv} />
<MovementEditDialog bind:open={editOpen} movement={mv} accounts={active} />
<MovementDeleteDialog bind:open={removeOpen} movement={mv} ondone={() => goto(back)} />
<PaymentActions bind:this={actions} />
