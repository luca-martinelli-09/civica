<script lang="ts">
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import ReceiptTextIcon from '@lucide/svelte/icons/receipt-text';
	import { resolve } from '$app/paths';
	import { ApiError } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { date, today } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { shown } from '../famiglia.svelte.js';
	import { checkout, dues } from '../rate.js';
	import type { PageProps } from './$types';

	/** Da pagare (con il pagamento online), ricevute per anno e il collegamento alle detrazioni. */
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
	let busy = $state(false);
	async function pay() {
		busy = true;
		error = null;
		try {
			await checkout(picked);
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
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
</script>

<svelte:head><title>{m.portal_nav_payments()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.portal_nav_payments()} description={m.portal_payments_description()} />

<PageSection title={m.portal_to_pay()} count={open.length}>
	{#snippet description()}{open.length && payable.length ? m.portal_pick_hint() : ''}{/snippet}
	{#if open.length === 0}
		<EmptyState title={m.portal_nothing_due()} />
	{:else}
		<ul class="-my-2 flex flex-col divide-y">
			{#each open as i (i.id)}
				<li>
					<label class="flex min-h-14 items-center gap-3 py-2">
						{#if i.person.can_pay}
							<Checkbox
								checked={picked.includes(i.id)}
								onCheckedChange={(on) => toggle(i.id, i.due_date, on)}
							/>
						{/if}
						<span class="flex min-w-0 flex-1 flex-col">
							<span class="font-medium">{i.description}</span>
							<span class="flex flex-wrap items-center gap-x-2 text-sm text-muted-foreground">
								{#if many}<span>{i.person.first_name}</span>{/if}
								{#if i.overdue}
									<Chip tone="danger">{m.portal_overdue({ date: date(i.due_date) })}</Chip>
								{:else}
									<span>{m.portal_due({ date: date(i.due_date) })}</span>
								{/if}
							</span>
						</span>
						<span class="font-medium tabular-nums">{money(i.left)}</span>
					</label>
				</li>
			{/each}
		</ul>
		{#if error}<ErrorAlert message={error} />{/if}
		{#if payable.length}
			<div
				class="sticky bottom-[calc(5rem+env(safe-area-inset-bottom))] -mx-2 rounded-lg bg-card p-2 md:static md:mx-0 md:flex md:justify-end md:p-0"
			>
				<Button class="w-full md:w-auto" disabled={busy || picked.length === 0} onclick={pay}>
					{picked.length ? m.portal_pay_now({ amount: money(total) }) : m.portal_pay_pick()}
				</Button>
			</div>
		{/if}
	{/if}
</PageSection>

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
