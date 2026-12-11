<script lang="ts">
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import type { Schemas } from '#lib/api.js';
	import ExternalLinkIcon from '@lucide/svelte/icons/external-link';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { cleared, filtering, type FilterField } from '#lib/filters.js';
	import { longDate as day } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { stateLabel } from './practice.js';
	import type { PageProps } from './$types';

	/** Pratiche: servizi a terzi, sponsor, patrocini, contributi pubblici (questi in trasparenza). */
	let { data }: PageProps = $props();

	// ricerca e stato nell'indirizzo; si filtrano le pratiche già caricate
	const stateField = $derived<FilterField>({
		key: 'stato',
		label: m.practice_state(),
		kind: 'select',
		options: [...new Set(data.practices.map((p) => p.state))].map((value) => ({
			value,
			label: stateLabel(value)
		}))
	});
	const q = $derived(page.url.searchParams);
	const listed = $derived(
		data.practices.filter((p) => {
			const [state, search] = [q.get('stato'), q.get('cerca')?.trim().toLowerCase()];
			return (
				(!state || p.state === state) &&
				(!search ||
					[p.title, p.type_name, p.party_name].some((v) => v?.toLowerCase().includes(search)))
			);
		})
	);
	function clearFilters() {
		const next = cleared(q, [stateField], ['cerca']);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${next}`, { reset: false });
	}

	const columns = $derived<Column<Schemas['Practice']>[]>([
		{ label: m.practice_subject(), cell: subject, primary: true },
		{ label: m.practice_counterpart(), cell: party, has: (p) => !!p.party_name },
		{ label: m.practice_state(), cell: stateCell, end: true },
		{ label: m.practice_amount(), cell: amount, right: true, has: (p) => p.amount_cents != null },
		{ label: m.practice_received(), cell: received, has: (p) => !!p.received_on }
	]);
</script>

{#snippet subject(p: Schemas['Practice'])}
	<span class="block font-medium">{p.title}</span>
	<span class="text-muted-foreground">
		{p.type_name}{p.due_on ? ` · ${m.practice_due({ date: day(p.due_on) })}` : ''}
	</span>
{/snippet}

{#snippet party(p: Schemas['Practice'])}{p.party_name ?? '—'}{/snippet}

{#snippet stateCell(p: Schemas['Practice'])}
	<span class="flex flex-wrap gap-1">
		<Badge variant="secondary">{stateLabel(p.state)}</Badge>
		{#if p.public_grant && p.received_on}
			<Badge variant="outline">
				{p.published ? m.practice_published() : m.practice_not_published()}
			</Badge>
		{/if}
	</span>
{/snippet}

{#snippet amount(p: Schemas['Practice'])}{p.amount_cents == null
		? '—'
		: money(p.amount_cents)}{/snippet}

{#snippet received(p: Schemas['Practice'])}
	{p.received_on && p.received_cents != null
		? `${money(p.received_cents)} · ${day(p.received_on)}`
		: '—'}
{/snippet}

{#snippet rowMenu(p: Schemas['Practice'])}
	<RowMenu
		name={p.title}
		actions={[{ label: m.edit(), href: resolve('/(app)/pratiche/[id]/modifica', { id: p.id }) }]}
	/>
{/snippet}

{#snippet addEmpty()}
	<Button variant="outline" href={resolve('/(app)/pratiche/nuova')}>
		<PlusIcon data-icon="inline-start" />
		{m.practice_new()}
	</Button>
{/snippet}

{#snippet add()}
	<Button href={resolve('/(app)/pratiche/nuova')}>
		<PlusIcon data-icon="inline-start" />
		{m.practice_new()}
	</Button>
{/snippet}

<svelte:head><title>{m.practice_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.practice_title()} count={listed.length} description={m.practice_description()}>
	<Button variant="outline" href={resolve('/trasparenza')} target="_blank">
		<ExternalLinkIcon data-icon="inline-start" />
		{m.practice_transparency()}
	</Button>
	{@render add()}
</PageHeader>

<div class="flex flex-col gap-4">
	<FilterBar fields={[stateField]} />
	<DataTable
		rows={listed}
		key={(p) => p.id}
		label={m.practice_title()}
		{columns}
		menu={rowMenu}
		name={(p) => p.title}
		empty={{ title: m.practice_empty_title(), description: m.practice_none(), action: addEmpty }}
		filtered={filtering(q, [stateField], ['cerca'])}
		onclear={clearFilters}
	/>
</div>
