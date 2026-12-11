<script lang="ts">
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import ExportLink from '#lib/components/app/export-link.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import type { Schemas } from '#lib/api.js';
	import { bookingStatus, spaceKinds } from '#lib/booking.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { cleared, filtering, type FilterField } from '#lib/filters.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { answersText } from '#lib/participation.js';
	import type { PageProps } from './$types';

	/** Tutte le prenotazioni di spazi ed eventi in un periodo, coi filtri; quelle nuove allo sportello. */
	let { data }: PageProps = $props();

	const formOf = (id: string) => data.spaces.find((s) => s.id === id)?.form;
	const time = (iso: string) =>
		new Date(iso).toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });
	const dayOf = (iso: string) =>
		new Date(iso).toLocaleDateString(getLocale(), {
			weekday: 'long',
			day: 'numeric',
			month: 'long'
		});

	const CLOSED = ['cancelled', 'rejected'];
	const kinds = $derived([...new Set(data.bookings.map((b) => b.space_kind))]);
	const tags = $derived(
		[...new Set(data.bookings.flatMap((b) => [...b.tags, ...b.space_tags]))].sort()
	);
	// il periodo va nell'indirizzo e si ricarica; gli altri filtri agiscono sulle righe già caricate
	const filterFields = $derived<FilterField[]>([
		{
			key: 'periodo',
			label: m.ledger_period(),
			kind: 'date-range',
			params: ['dal', 'al'],
			fixed: true,
			default: [data.from, data.to]
		},
		{
			key: 'spazio',
			label: m.booking_space(),
			kind: 'select',
			options: data.spaces.map((s) => ({ value: s.id, label: s.name }))
		},
		{
			key: 'tipo',
			label: m.space_kind(),
			kind: 'select',
			options: kinds.map((k) => ({ value: k, label: spaceKinds[k]?.() ?? k }))
		},
		{
			key: 'tag',
			label: m.space_tags(),
			kind: 'select',
			options: tags.map((t) => ({ value: t, label: t }))
		}
	]);
	const statusField: FilterField = {
		key: 'stato',
		label: m.bookings_filter_status(),
		kind: 'select',
		default: ['active'],
		options: [
			{ value: 'active', label: m.bookings_filter_active() },
			{ value: 'closed', label: m.bookings_filter_closed() }
		]
	};
	const q = $derived(page.url.searchParams);
	const where = $derived(q.get('spazio') ?? '');
	const listed = $derived(
		data.bookings.filter((b) => {
			const [kind, tag] = [q.get('tipo'), q.get('tag')];
			const show = (q.get('stato') ?? 'active').replace('tutti', '');
			return (
				(!where || b.space_id === where) &&
				(!kind || b.space_kind === kind) &&
				(!tag || [...b.tags, ...b.space_tags].includes(tag)) &&
				(!show || (show === 'closed') === CLOSED.includes(b.status))
			);
		})
	);
	function clearFilters() {
		const next = cleared(q, filterFields, ['stato']);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${next}`, { reset: false });
	}

	const columns = $derived<Column<Schemas['Booking']>[]>([
		{ label: m.person_bookings_when(), cell: when, primary: true },
		{ label: m.booking_space(), cell: space },
		{ label: m.gov_person(), cell: who },
		{ label: m.space_status(), cell: status, end: true }
	]);
</script>

{#snippet when(b: Schemas['Booking'])}
	<span class="block font-medium first-letter:uppercase">{dayOf(b.starts_at)}</span>
	<span class="text-muted-foreground tabular-nums">{time(b.starts_at)}–{time(b.ends_at)}</span>
{/snippet}

{#snippet space(b: Schemas['Booking'])}{b.space_name}{/snippet}

{#snippet who(b: Schemas['Booking'])}
	<span class="flex flex-col">
		<!-- eslint-disable svelte/no-navigation-without-resolve -- la scheda viene da resolve(), più la sezione -->
		<a
			class="font-medium underline-offset-2 hover:underline"
			href={`${resolve('/(app)/persone/[id]', { id: b.person_id })}?sezione=prenotazioni`}
		>
			{b.person_name}
		</a>
		<!-- eslint-enable svelte/no-navigation-without-resolve -->
		{#if b.amount_cents && !CLOSED.includes(b.status)}
			<span class="text-sm text-muted-foreground">
				{money(b.amount_cents)} · {b.paid ? m.booking_share_paid() : m.booking_share_due()}
			</span>
		{/if}
		{#if b.tags.length}
			<span class="flex flex-wrap gap-1">
				{#each b.tags as t (t)}<Badge variant="outline">{t}</Badge>{/each}
			</span>
		{/if}
		{#if b.tickets.length}
			<span class="text-xs text-muted-foreground">
				{b.tickets.map((t) => `${t.quantity} × ${t.label}`).join(', ')}
			</span>
		{/if}
		{#if answersText(formOf(b.space_id), b.answers)}
			<span class="text-xs text-muted-foreground">{answersText(formOf(b.space_id), b.answers)}</span
			>
		{/if}
		{#each b.attendees as a, i (i)}
			<span class="text-xs text-muted-foreground">
				{a.first_name}
				{a.last_name}{answersText(formOf(b.space_id), a.answers)
					? ` · ${answersText(formOf(b.space_id), a.answers)}`
					: ''}
			</span>
		{/each}
		{#each b.participants as p (p.person_id)}
			<span class="text-xs text-muted-foreground">
				{p.name}{p.share_cents ? ` · ${money(p.share_cents)}` : ''} ·
				{p.paid ? m.booking_share_paid() : m.booking_share_due()}
			</span>
		{/each}
	</span>
{/snippet}

{#snippet status(b: Schemas['Booking'])}
	<span class="flex flex-wrap gap-1">
		{#if b.checked_in_at}
			<Badge variant="secondary">{m.booking_entry_at({ time: time(b.checked_in_at) })}</Badge>
		{/if}
		<Badge variant={b.status === 'confirmed' ? 'secondary' : 'outline'}>
			{bookingStatus[b.status]?.() ?? b.status}
		</Badge>
	</span>
{/snippet}

{#snippet rowMenu(b: Schemas['Booking'])}
	<RowMenu
		name={`${b.person_name} · ${b.space_name}`}
		actions={[
			{ label: m.booking_manage(), href: resolve('/(app)/prenotazioni/[id]', { id: b.id }) }
		]}
	/>
{/snippet}

{#snippet add()}
	<Button size="sm" href={`${resolve('/(app)/prenotazioni/nuova')}?giorno=${data.from}`}>
		<PlusIcon data-icon="inline-start" />
		{m.bookings_new()}
	</Button>
{/snippet}

<svelte:head><title>{m.bookings_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.bookings_title()} count={listed.length} description={m.bookings_description()}>
	{@render add()}
</PageHeader>

<div class="flex flex-col gap-4">
	<FilterBar fields={filterFields} quick={statusField} search={false}>
		{#snippet actions()}
			{#if data.spaces.length}
				<ExportLink
					list="bookings"
					params={{ space_id: where || data.spaces[0].id, from: data.from, to: data.to }}
				/>
			{/if}
		{/snippet}
	</FilterBar>

	<DataTable
		rows={listed}
		key={(b) => b.id}
		label={m.bookings_title()}
		{columns}
		menu={rowMenu}
		muted={(b) => CLOSED.includes(b.status)}
		name={(b) => b.person_name}
		empty={{
			title: m.bookings_empty_title(),
			description: m.bookings_none_period(),
			action: add
		}}
		filtered={filtering(q, filterFields, ['stato'])}
		onclear={clearFilters}
	/>
</div>
