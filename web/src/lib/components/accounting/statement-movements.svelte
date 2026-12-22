<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import Pagination from '#lib/components/app/pagination.svelte';
	import SearchChoice from '#lib/components/app/search-choice.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { PAGE_SIZES } from '#lib/filters.js';
	import { date } from '#lib/format.js';
	import { sources } from '#lib/movements.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { assignLine, lineItems } from '#lib/statements.js';

	/** I movimenti di una voce del rendiconto (o senza voce), da spostare in un'altra in blocco. */
	let {
		movements,
		lines,
		tags,
		label,
		empty
	}: {
		movements: Schemas['StatementMovement'][];
		lines: Schemas['ReportLine'][];
		tags: Schemas['Tag'][];
		label: string;
		empty: string;
	} = $props();

	type Row = Schemas['StatementMovement'];
	const key = (r: Row) => `${r.source}:${r.source_id}`;
	const perPage = $derived(Number(page.url.searchParams.get('righe')) || PAGE_SIZES[0]);
	const at = $derived(Math.max(1, Number(page.url.searchParams.get('pagina')) || 1));
	const rows = $derived(
		movements.toSorted((a, b) => b.day.localeCompare(a.day)).slice((at - 1) * perPage, at * perPage)
	);
	const origins: Record<Row['origin'], () => string> = {
		tag: m.st_origin_tag,
		proposed: m.st_origin_proposed,
		missing: m.st_origin_missing,
		conflict: m.st_origin_conflict
	};

	let selected = $state<string[]>([]);
	let line = $state('');
	let confirmation = $state<Confirmation | null>(null);
	function assign() {
		const to = lines.find((l) => l.code === line);
		if (!to) return;
		confirmation = {
			title: m.st_assign(),
			detail: `${m.st_selected({ count: selected.length })} · ${lineItems([to])[0]?.label ?? ''}`,
			action: m.st_assign(),
			run: async () => {
				await assignLine(
					movements
						.filter((r) => selected.includes(key(r)))
						.map(({ source, source_id }) => ({ source, source_id })),
					to,
					tags
				);
				selected = [];
				line = '';
			}
		};
	}
	const href = (r: Row) =>
		resolve('/(app)/contabilita/movimento/[source]/[id]', { source: r.source, id: r.source_id });
</script>

{#snippet who(r: Row)}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
	<a class="font-medium underline-offset-4 hover:underline" href={href(r)}
		>{r.counterpart || r.description || sources[r.source]?.()}</a
	>
	<span class="block text-xs text-muted-foreground"
		>{[r.counterpart ? r.description : null, sources[r.source]?.(), r.nature]
			.filter(Boolean)
			.join(' · ')}</span
	>
{/snippet}
{#snippet day(r: Row)}{date(r.day)}{/snippet}
{#snippet origin(r: Row)}
	<Chip tone={r.origin === 'tag' ? 'muted' : r.origin === 'proposed' ? 'accent' : 'warning'}
		>{origins[r.origin]()}</Chip
	>
{/snippet}
{#snippet amount(r: Row)}
	<span class={r.amount_cents < 0 ? 'text-destructive' : ''}>{money(r.amount_cents)}</span>
{/snippet}

<DataTable
	{rows}
	{key}
	{label}
	{href}
	paged
	bind:selected
	name={(r) => r.counterpart ?? r.description}
	columns={[
		{ label: m.ledger_date(), cell: day },
		{ label: m.money_col_subject(), cell: who, primary: true },
		{ label: m.st_origin(), cell: origin },
		{ label: m.ledger_amount(), cell: amount, right: true, end: true }
	] satisfies Column<Row>[]}
	empty={{ title: empty }}
/>
<Pagination total={movements.length} {perPage} />
<SelectionBar
	count={selected.length}
	label={m.st_selected({ count: selected.length })}
	onclear={() => (selected = [])}
	total={movements.length}
	onall={() => {
		selected = movements.map(key);
	}}
>
	<SearchChoice
		class="w-72 max-w-full"
		aria-label={m.st_line()}
		placeholder={m.st_pick_line()}
		items={lineItems(lines)}
		bind:value={line}
	/>
	<Button size="sm" disabled={!line} onclick={assign}>{m.st_assign()}</Button>
</SelectionBar>

<ConfirmDialog bind:confirmation />
