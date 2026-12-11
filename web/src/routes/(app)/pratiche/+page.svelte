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
	import CalendarClockIcon from '@lucide/svelte/icons/calendar-clock';
	import CircleDotIcon from '@lucide/svelte/icons/circle-dot';
	import EuroIcon from '@lucide/svelte/icons/euro';
	import LandmarkIcon from '@lucide/svelte/icons/landmark';
	import ShapesIcon from '@lucide/svelte/icons/shapes';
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
	const fields = $derived<FilterField[]>([
		{
			key: 'stato',
			label: m.practice_state(),
			icon: CircleDotIcon,
			kind: 'select',
			options: [...new Set(data.practices.map((p) => p.state))].map((value) => ({
				value,
				label: stateLabel(value)
			}))
		},
		{
			key: 'tipo',
			label: m.practice_type(),
			icon: ShapesIcon,
			kind: 'select',
			options: [...new Map(data.practices.map((p) => [p.practice_type_id, p.type_name]))].map(
				([value, label]) => ({ value, label })
			)
		},
		{ key: 'contributo', label: m.practice_public_grant(), icon: LandmarkIcon, kind: 'bool' },
		{
			key: 'scadenza',
			label: m.practice_due_on(),
			icon: CalendarClockIcon,
			kind: 'date-range',
			params: ['scadenza_dal', 'scadenza_al']
		},
		{
			key: 'importo',
			label: m.practice_amount(),
			icon: EuroIcon,
			kind: 'amount-range',
			params: ['importo_da', 'importo_a']
		}
	]);
	const q = $derived(page.url.searchParams);
	const between = (v: string | number | null | undefined, from: string, to: string) =>
		(!q.get(from) ||
			(v != null && v >= (typeof v === 'number' ? Number(q.get(from)) * 100 : q.get(from)!))) &&
		(!q.get(to) ||
			(v != null && v <= (typeof v === 'number' ? Number(q.get(to)) * 100 : q.get(to)!)));
	const listed = $derived(
		data.practices.filter((p) => {
			const [state, search] = [q.get('stato'), q.get('cerca')?.trim().toLowerCase()];
			return (
				(!state || p.state === state) &&
				(!q.get('tipo') || p.practice_type_id === q.get('tipo')) &&
				(!q.get('contributo') || (q.get('contributo') === '1') === p.public_grant) &&
				between(p.due_on, 'scadenza_dal', 'scadenza_al') &&
				between(p.amount_cents, 'importo_da', 'importo_a') &&
				(!search ||
					[p.title, p.type_name, p.party_name].some((v) => v?.toLowerCase().includes(search)))
			);
		})
	);
	function clearFilters() {
		const next = cleared(q, fields, ['cerca']);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${next}`, { reset: false });
	}

	const columns = $derived<Column<Schemas['Practice']>[]>([
		{
			label: m.practice_subject(),
			cell: subject,
			primary: true,
			sort: 'oggetto',
			value: (p) => p.title
		},
		{
			label: m.practice_counterpart(),
			cell: party,
			has: (p) => !!p.party_name,
			sort: 'controparte',
			value: (p) => p.party_name
		},
		{
			label: m.practice_state(),
			cell: stateCell,
			end: true,
			sort: 'stato',
			value: (p) => stateLabel(p.state)
		},
		{
			label: m.practice_amount(),
			cell: amount,
			right: true,
			has: (p) => p.amount_cents != null,
			sort: 'importo',
			value: (p) => p.amount_cents
		},
		{
			label: m.practice_received(),
			cell: received,
			has: (p) => !!p.received_on,
			sort: 'incasso',
			value: (p) => p.received_on
		}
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
	<FilterBar {fields} />
	<DataTable
		rows={listed}
		key={(p) => p.id}
		label={m.practice_title()}
		{columns}
		menu={rowMenu}
		name={(p) => p.title}
		empty={{ title: m.practice_empty_title(), description: m.practice_none(), action: addEmpty }}
		filtered={filtering(q, fields, ['cerca'])}
		onclear={clearFilters}
	/>
</div>
