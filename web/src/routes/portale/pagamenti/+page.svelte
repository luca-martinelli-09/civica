<script lang="ts">
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import CreditCardIcon from '@lucide/svelte/icons/credit-card';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import ReceiptTextIcon from '@lucide/svelte/icons/receipt-text';
	import { resolve } from '$app/paths';
	import { ApiError } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FamilySwitch from '../family-switch.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PayDialog from '#lib/components/app/pay-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { date, today } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { cn } from '#lib/utils.js';
	import FamilyAvatar from '../family-avatar.svelte';
	import { shown } from '../family.svelte.js';
	import { dues, payRates } from '../rate.js';
	import type { PageProps } from './$types';

	/**
	 * I pagamenti: le quote in una tabella (da pagare, pagate, tutte), con la scelta di quelle da
	 * pagare online e il totale in fondo; sotto le ricevute per anno e il collegamento al 730.
	 */
	let { data }: PageProps = $props();

	const ids = $derived(new Set(shown(data.family).map((p) => p.id)));
	const mine = $derived(data.details.filter((d) => ids.has(d.person.id)));
	const open = $derived(dues(mine));
	const payable = $derived(open.filter((i) => i.person.can_pay));

	// si propongono le scadute e quelle del prossimo mese; le altre si aggiungono a mano
	let unpicked = $state<string[]>([]);
	let added = $state<string[]>([]);
	const soon = today(30);
	const picked = $derived(
		payable
			.filter((i) => (i.due_date <= soon ? !unpicked.includes(i.id) : added.includes(i.id)))
			.map((i) => i.id)
	);
	const total = $derived(
		payable.filter((i) => picked.includes(i.id)).reduce((s, i) => s + i.left, 0)
	);
	function toggle(id: string, due: string, on: boolean) {
		if (due <= soon) unpicked = on ? unpicked.filter((x) => x !== id) : [...unpicked, id];
		else added = on ? [...added, id] : added.filter((x) => x !== id);
	}

	let error = $state<string | null>(null);
	let payDialog: PayDialog;
	let busy = $state(false);
	async function pay() {
		busy = true;
		error = null;
		try {
			await payRates(payDialog, picked);
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			busy = false;
		}
	}

	// ricevute e incassi per anno, il più recente in alto
	const years = $derived.by(() => {
		// un incasso che copre le rate di più persone della famiglia compare una volta, coi loro nomi
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- locale al calcolo, non è stato
		const byId = new Map<string, (typeof mine)[number]['payments'][number] & { names: string[] }>();
		for (const d of mine)
			for (const p of d.payments) {
				const seen = byId.get(p.id);
				if (seen) seen.names = [...seen.names, d.person.first_name];
				else byId.set(p.id, { ...p, names: [d.person.first_name] });
			}
		const rows = [...byId.values()]
			.map((p) => ({ ...p, day: p.received_on ?? p.created_at.slice(0, 10) }))
			.sort((a, b) => b.day.localeCompare(a.day));
		const out: { year: string; rows: typeof rows }[] = [];
		for (const r of rows) {
			const year = r.day.slice(0, 4);
			if (out.at(-1)?.year === year) out.at(-1)!.rows.push(r);
			else out.push({ year, rows: [r] });
		}
		return out;
	});
	const many = $derived(ids.size > 1);

	// la tabella: ogni rata non annullata, con quanto resta e lo stato
	const rows = $derived(
		mine
			.flatMap((d) =>
				d.charges
					.filter((c) => !c.cancelled)
					.flatMap((c) =>
						c.installments
							.filter((i) => !i.cancelled && i.amount_cents > 0)
							.map((i) => ({
								id: i.id,
								description:
									c.installments.filter((x) => !x.cancelled).length > 1
										? m.portal_installment_of({
												what: c.description,
												n: i.seq,
												total: c.installments.filter((x) => !x.cancelled).length
											})
										: c.description,
								person: d.person,
								due_date: i.due_date,
								amount: i.amount_cents,
								left: i.amount_cents - i.paid_cents,
								overdue: i.paid_cents < i.amount_cents && i.due_date < today()
							}))
					)
			)
			.sort(
				// da pagare: prima la scadenza più vicina; pagate: prima le più recenti
				(a, b) =>
					(b.left > 0 ? 1 : 0) - (a.left > 0 ? 1 : 0) ||
					(a.left > 0 ? 1 : -1) * a.due_date.localeCompare(b.due_date)
			)
	);
	type Tab = 'open' | 'paid' | 'all';
	let tab = $state<Tab>('open');
	const counts = $derived({
		open: rows.filter((r) => r.left > 0).length,
		paid: rows.filter((r) => r.left <= 0).length,
		all: rows.length
	});
	const listed = $derived(
		rows.filter((r) => tab === 'all' || (tab === 'open' ? r.left > 0 : r.left <= 0))
	);
	const tabs: { key: Tab; label: () => string }[] = [
		{ key: 'open', label: m.portal_tab_open },
		{ key: 'paid', label: m.portal_tab_paid },
		{ key: 'all', label: m.portal_tab_all }
	];
	const COLS = 'md:grid-cols-[2rem_minmax(0,2fr)_minmax(0,1fr)_7.5rem_7rem_7.5rem]';
</script>

<svelte:head><title>{m.portal_nav_payments()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.portal_nav_payments()} description={m.portal_payments_description()}>
	{#snippet toolbar()}<FamilySwitch family={data.family} />{/snippet}
</PageHeader>

<div class="flex flex-col gap-3">
	<div
		role="tablist"
		aria-label={m.portal_nav_payments()}
		class="flex self-start rounded-lg bg-card p-1 ring-1 ring-foreground/10 max-sm:self-stretch"
	>
		{#each tabs as t (t.key)}
			<button
				type="button"
				role="tab"
				aria-selected={tab === t.key}
				class={cn(
					'flex min-h-10 flex-1 items-center justify-center gap-2 rounded-md px-4 text-sm font-medium outline-none focus-visible:ring-[3px] focus-visible:ring-ring sm:flex-none',
					tab === t.key ? 'bg-primary text-primary-foreground' : 'hover:bg-muted'
				)}
				onclick={() => (tab = t.key)}
			>
				{t.label()}
				<span class="tabular-nums opacity-80">({counts[t.key]})</span>
			</button>
		{/each}
	</div>

	<section
		class="overflow-hidden rounded-xl bg-card ring-1 ring-foreground/10"
		aria-label={m.portal_to_pay()}
	>
		{#if listed.length === 0}
			<div class="p-5">
				<EmptyState title={tab === 'paid' ? m.portal_no_payments() : m.portal_nothing_due()} />
			</div>
		{:else}
			<div
				class={cn(
					'hidden items-center gap-4 border-b bg-muted/40 px-5 py-2.5 text-xs font-medium text-muted-foreground md:grid',
					COLS
				)}
				aria-hidden="true"
			>
				<span></span>
				<span>{m.portal_col_what()}</span>
				<span>{m.portal_col_who()}</span>
				<span>{m.portal_col_due()}</span>
				<span class="text-right">{m.portal_col_amount()}</span>
				<span>{m.portal_col_status()}</span>
			</div>
			<ul class="flex flex-col divide-y">
				{#each listed as r (r.id)}
					{@const can = r.left > 0 && r.person.can_pay}
					<li>
						<label
							class={cn(
								'grid grid-cols-[2rem_minmax(0,1fr)_auto] items-center gap-x-3 gap-y-1 px-5 py-3 md:gap-4',
								COLS,
								can && 'cursor-pointer hover:bg-muted/30',
								picked.includes(r.id) && 'bg-primary/5'
							)}
						>
							<span class="row-span-2 md:row-span-1">
								{#if can}
									<Checkbox
										checked={picked.includes(r.id)}
										onCheckedChange={(on) => toggle(r.id, r.due_date, on)}
									/>
								{/if}
							</span>
							<span class="flex min-w-0 items-center gap-3">
								<span
									class="hidden size-9 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground md:flex"
									aria-hidden="true"><ReceiptTextIcon class="size-4" /></span
								>
								<span class="line-clamp-2 font-medium md:truncate">{r.description}</span>
							</span>
							<span class="text-right font-medium tabular-nums md:order-last md:hidden">
								{money(r.left > 0 ? r.left : r.amount)}
							</span>
							<span class="flex min-w-0 items-center gap-2 text-sm max-md:col-start-2">
								<FamilyAvatar person={r.person} family={data.family} size={24} />
								<span class="truncate">{r.person.first_name}</span>
								<span class="text-muted-foreground md:hidden">· {date(r.due_date)}</span>
							</span>
							<span class="hidden text-sm tabular-nums md:block">{date(r.due_date)}</span>
							<span class="hidden text-right font-medium tabular-nums md:block">
								{money(r.left > 0 ? r.left : r.amount)}
							</span>
							<span class="max-md:col-start-3 max-md:row-start-2 max-md:justify-self-end">
								{#if r.left <= 0}
									<Chip tone="success">{m.portal_paid()}</Chip>
								{:else if r.overdue}
									<Chip tone="danger">{m.portal_status_overdue()}</Chip>
								{:else}
									<Chip tone="warning">{m.portal_stat_due()}</Chip>
								{/if}
							</span>
						</label>
					</li>
				{/each}
			</ul>
		{/if}
	</section>
	{#if error}<ErrorAlert message={error} />{/if}

	{#if payable.length && tab !== 'paid'}
		<div
			class="sticky bottom-[calc(4.75rem+env(safe-area-inset-bottom))] z-20 flex flex-wrap items-center gap-3 rounded-xl bg-card p-3 shadow-sm ring-1 ring-foreground/15 md:bottom-4 md:px-5"
		>
			<span class="flex min-w-0 flex-1 flex-col text-sm sm:flex-row sm:items-center sm:gap-4">
				<span class="text-muted-foreground">
					{picked.length ? m.portal_selected_count({ count: picked.length }) : m.portal_pick_hint()}
				</span>
				{#if picked.length}
					<span class="font-semibold">
						{m.portal_total_to_pay()}
						<span class="font-display text-lg tabular-nums">{money(total)}</span>
					</span>
				{/if}
			</span>
			<Button class="max-sm:w-full" disabled={busy || picked.length === 0} onclick={pay}>
				<CreditCardIcon data-icon="inline-start" />
				{m.portal_pay_now_short()}
			</Button>
		</div>
	{/if}
</div>

<PageSection title={m.portal_receipts()}>
	{#if years.length === 0}
		<EmptyState title={m.portal_no_payments()} />
	{/if}
	{#each years as y (y.year)}
		<div class="flex flex-col gap-1">
			<h3 class="type-label">{y.year}</h3>
			<ul class="flex flex-col divide-y">
				{#each y.rows as p (p.id)}
					<li class="flex flex-wrap items-center justify-between gap-2 py-2">
						<span class="flex flex-col">
							<span class="font-medium tabular-nums">{money(p.amount_cents)}</span>
							<span class="text-sm text-muted-foreground">
								{date(p.day)}{many ? ` · ${p.payer_name ?? p.names.join(', ')}` : ''}
								{#if p.status !== 'succeeded'}· {m.portal_not_paid()}{/if}
							</span>
						</span>
						<span class="flex flex-wrap gap-1">
							{#if p.receipt_id}
								<Button
									variant="outline"
									size="sm"
									href="/api/portal/documents/{p.receipt_id}/pdf"
									download
								>
									<FileDownIcon data-icon="inline-start" />
									{m.portal_receipt({ number: p.receipt_number ?? '' })}
								</Button>
							{/if}
							{#if p.credit_note_id}
								<Button
									variant="ghost"
									size="sm"
									href="/api/portal/documents/{p.credit_note_id}/pdf"
									download
								>
									<FileDownIcon data-icon="inline-start" />
									{m.credit_note_number({ number: p.credit_note_number ?? '' })}
								</Button>
							{/if}
						</span>
					</li>
				{/each}
			</ul>
		</div>
	{/each}
</PageSection>

<a
	href={resolve('/portale/730')}
	class="flex min-h-16 items-center gap-3 rounded-xl bg-card px-5 py-4 ring-1 ring-foreground/10 outline-none hover:bg-muted/50 focus-visible:ring-[3px] focus-visible:ring-ring"
>
	<ReceiptTextIcon class="size-6 text-muted-foreground" aria-hidden="true" />
	<span class="flex flex-1 flex-col">
		<span class="font-medium">{m.tax_summary_title()}</span>
		<span class="text-sm text-muted-foreground">{m.portal_tax_link_hint()}</span>
	</span>
	<ChevronRightIcon class="text-muted-foreground" aria-hidden="true" />
</a>

<PayDialog bind:this={payDialog} />
