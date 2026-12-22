<script lang="ts">
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { Button } from '#lib/components/ui/button/index.js';
	import type { Schemas } from '#lib/api.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Ore del mese per insegnante, dalle occorrenze registrate come svolte. */
	let { data }: PageProps = $props();

	const month = $derived(
		data.from.toLocaleDateString(getLocale(), { month: 'long', year: 'numeric' })
	);
	function shift(by: number) {
		const d = new Date(data.from.getFullYear(), data.from.getMonth() + by, 1);
		const url = resolve('/(app)/registro/ore');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		goto(`${url}?mese=${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}`);
	}
	const hours = (minutes: number) =>
		`${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, '0')}`;

	const columns = $derived<Column<Schemas['StaffHours']>[]>([
		{
			label: m.schedules_staff(),
			cell: name,
			primary: true,
			sort: 'nome',
			value: (h) => h.staff_name
		},
		{ label: m.hours_held(), cell: held, right: true, sort: 'svolte', value: (h) => h.held },
		{
			label: m.hours_hours(),
			cell: held_hours,
			right: true,
			sort: 'ore',
			value: (h) => h.held_minutes
		},
		{
			label: m.hours_not_held(),
			cell: notHeld,
			right: true,
			sort: 'non_svolte',
			value: (h) => h.not_held
		},
		{
			label: m.hours_to_record(),
			cell: toRecord,
			right: true,
			sort: 'da_registrare',
			value: (h) => h.to_record
		}
	]);
</script>

{#snippet name(h: Schemas['StaffHours'])}<span class="font-medium">{h.staff_name}</span>{/snippet}
{#snippet held(h: Schemas['StaffHours'])}{h.held}{/snippet}
{#snippet held_hours(h: Schemas['StaffHours'])}{hours(h.held_minutes)}{/snippet}
{#snippet notHeld(h: Schemas['StaffHours'])}{h.not_held}{/snippet}
{#snippet toRecord(h: Schemas['StaffHours'])}{h.to_record}{/snippet}

<svelte:head><title>{m.hours_title()} · {data.site.name}</title></svelte:head>

<PageHeader
	crumbs={[{ label: m.register_title(), href: resolve('/(app)/registro') }]}
	title={m.hours_title()}
	description={m.hours_description()}
/>

<div class="flex flex-col gap-4">
	<div class="flex items-center gap-2">
		<Button variant="outline" size="icon" aria-label={m.hours_previous()} onclick={() => shift(-1)}>
			<ChevronLeftIcon />
		</Button>
		<span class="min-w-40 text-center font-medium first-letter:uppercase">{month}</span>
		<Button variant="outline" size="icon" aria-label={m.hours_next()} onclick={() => shift(1)}>
			<ChevronRightIcon />
		</Button>
	</div>
	<DataTable
		rows={data.hours}
		key={(h) => h.staff_person_id}
		label={m.hours_title()}
		{columns}
		empty={{ title: m.hours_empty_title(), description: m.hours_empty() }}
	/>
</div>
