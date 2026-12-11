<script lang="ts">
	import Pagination from '#lib/components/app/pagination.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import CalendarRangeIcon from '@lucide/svelte/icons/calendar-range';
	import LayersIcon from '@lucide/svelte/icons/layers';
	import ShapesIcon from '@lucide/svelte/icons/shapes';
	import TicketIcon from '@lucide/svelte/icons/ticket';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import {
		channelLabels,
		enrollmentFields,
		optionFields,
		lessonText,
		missingLabels,
		statusVariant
	} from '#lib/components/enrollments/enrollments.js';
	import { cleared, filtering, type FilterField } from '#lib/filters.js';
	import { m } from '#lib/paraglide/messages.js';
	import { date as day } from '#lib/format.js';
	import { money } from '#lib/revenue.js';
	import type { Schemas } from '#lib/api.js';
	import { enrollmentStatus } from '../offerte/status.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	type Row = Schemas['EnrollmentRow'];

	const offerGroup = m.enrolled_group_offer();
	const offer = $derived(page.url.searchParams.get('offerta'));
	const fields = $derived<FilterField[]>([
		{
			key: 'offerta',
			label: m.enrolled_offer(),
			icon: TicketIcon,
			group: offerGroup,
			kind: 'select',
			options: data.offers.map((o) => ({ value: o.id, label: o.name }))
		},
		{
			key: 'tipo',
			label: m.offers_type(),
			icon: ShapesIcon,
			group: offerGroup,
			kind: 'select',
			options: data.types.map((t) => ({ value: t.id, label: t.name }))
		},
		{
			key: 'sezione',
			label: m.offers_unit(),
			icon: LayersIcon,
			group: offerGroup,
			kind: 'select',
			options: data.units.map((u) => ({ value: u.id, label: u.name }))
		},
		{
			key: 'stagione',
			label: m.enrolled_season(),
			icon: CalendarRangeIcon,
			group: offerGroup,
			kind: 'select',
			options: data.seasons.map((s) => ({ value: s.id, label: s.code }))
		},
		...enrollmentFields({
			teachers: data.facets.teachers.map((t) => ({ value: t.person_id, label: t.name })),
			categories: data.facets.categories,
			cities: data.facets.cities,
			statusDefault: 'active'
		}),
		// le opzioni dell'offerta scelta, o di tutte con il nome dell'offerta accanto
		...optionFields(
			data.facets.options.filter((o) => !offer || o.offer_id === offer),
			data.facets.addons.filter((a) => !offer || a.offer_id === offer),
			!offer
		)
	]);

	const list = $derived(data.enrollments);
	const q = $derived(page.url.searchParams);
	// lo stato predefinito («Attive») nasconde righe: il vuoto vero c'è solo con «Tutte» e senza filtri
	const filtered = $derived(
		(q.get('stato') ?? 'active') !== 'tutti' || filtering(q, fields, ['cerca'])
	);
	function clearFilters() {
		const next = cleared(q, fields, ['cerca', 'pagina']);
		next.set('stato', 'tutti');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${next}`, { reset: false });
	}

	const channels = channelLabels();
	const missing = missingLabels();
	const fullName = (r: Row) => `${r.last_name} ${r.first_name}`;
	// la pagina dell'iscrizione sa che si arriva da qui: le briciole tornano a Iscritti
	const detailHref = (r: Row) => `${resolve('/(app)/iscrizioni/[id]', { id: r.id })}?da=iscritti`;
	const personHref = (r: Row) => resolve('/(app)/persone/[id]', { id: r.person_id });
	const offerHref = (r: Row) => resolve('/(app)/offerte/[id]', { id: r.offer_id });
	const paymentsHref = (r: Row) => `${personHref(r)}?sezione=pagamenti`;

	// ordine fatto dall'API (elenco a pagine): le colonne hanno solo il nome
	const columns: Column<Row>[] = [
		{ label: m.enrolled_col_person(), cell: personCell, primary: true, sort: 'nome' },
		{ label: m.enrolled_offer(), cell: offerCell, sort: 'offerta' },
		{
			label: m.enrolled_teacher(),
			cell: teacherCell,
			from: 'lg',
			has: (r) => !!r.teacher_name
		},
		{ label: m.enrolled_status(), cell: statusCell },
		{ label: m.enrolled_col_since(), cell: sinceCell, from: 'xl', sort: 'dal' },
		{ label: m.pay_sum_open(), cell: openCell, right: true, end: true, sort: 'residuo' }
	];
</script>

<svelte:head><title>{m.nav_enrolled()} · {m.app_name()}</title></svelte:head>

{#snippet personCell(r: Row)}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
	<a class="font-semibold underline-offset-4 hover:underline" href={detailHref(r)}>{fullName(r)}</a>
{/snippet}
{#snippet offerCell(r: Row)}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
	<a class="underline-offset-4 hover:underline" href={offerHref(r)}>{r.offer_name}</a>
{/snippet}
{#snippet teacherCell(r: Row)}
	{#if r.teacher_name}
		<span class="flex flex-col">
			<span>{r.teacher_name}</span>
			{#if lessonText(r)}<span class="text-xs text-muted-foreground">{lessonText(r)}</span>{/if}
		</span>
	{:else}
		<span class="text-muted-foreground">—</span>
	{/if}
{/snippet}
{#snippet statusCell(r: Row)}
	<Badge variant={statusVariant(r.status)}>{enrollmentStatus[r.status]?.() ?? r.status}</Badge>
{/snippet}
{#snippet sinceCell(r: Row)}{day(r.created_at)}{/snippet}
{#snippet openCell(r: Row)}
	{#if r.open_cents > 0}
		<span class={r.overdue ? 'text-destructive' : ''}>{money(r.open_cents)}</span>
	{:else if r.due_cents > 0}
		<span class="text-muted-foreground">{m.enrolled_paid_in_full()}</span>
	{:else}
		<span class="text-muted-foreground">—</span>
	{/if}
{/snippet}
{#snippet entry(label: string, value: string, tone = '')}
	<div class="flex gap-2">
		<dt class="text-muted-foreground">{label}</dt>
		<dd class={tone}>{value}</dd>
	</div>
{/snippet}
{#snippet details(r: Row)}
	<dl class="grid gap-x-6 gap-y-1 text-sm sm:grid-cols-2 lg:grid-cols-3">
		{@render entry(m.pay_sum_total(), money(r.due_cents), 'tabular-nums')}
		{@render entry(m.pay_sum_paid(), money(r.paid_cents), 'tabular-nums')}
		{@render entry(
			m.pay_sum_open(),
			r.overdue ? `${money(r.open_cents)} · ${m.pay_status_overdue()}` : money(r.open_cents),
			r.overdue ? 'text-destructive tabular-nums' : 'tabular-nums'
		)}
		{#if r.teacher_name}{@render entry(m.enrolled_teacher(), r.teacher_name)}{/if}
		{#if lessonText(r)}{@render entry(m.enrolled_lessons(), lessonText(r))}{/if}
		{@render entry(m.enrolled_col_since(), day(r.created_at))}
		{@render entry(m.enrolled_channel(), channels[r.channel] ?? r.channel)}
		{#if r.participant_category}{@render entry(m.enrolled_category(), r.participant_category)}{/if}
		{#if r.choices.length}{@render entry(m.enrolled_choices(), r.choices.join(', '))}{/if}
		{#if r.missing.length}
			{@render entry(
				m.enrolled_missing(),
				r.missing.map((k) => missing[k] ?? k).join(' · '),
				'text-destructive'
			)}
		{/if}
	</dl>
	<p class="mt-2">
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
		<a class="text-sm underline underline-offset-4" href={detailHref(r)}
			>{m.enrolled_open_detail()}</a
		>
	</p>
{/snippet}
{#snippet menu(r: Row)}
	<RowMenu
		name={fullName(r)}
		actions={[
			{ label: m.enrolled_open_detail(), href: detailHref(r) },
			{ label: m.enrolled_open_person(), href: personHref(r) },
			{ label: m.enrolled_open_offer(), href: offerHref(r) },
			{ label: m.enrolled_payments(), href: paymentsHref(r) }
		]}
	/>
{/snippet}
{#snippet toOffers()}
	<Button size="sm" variant="outline" href={resolve('/(app)/offerte')}>
		{m.enrolled_go_offers()}
	</Button>
{/snippet}

<PageHeader title={m.nav_enrolled()} count={list.total} description={m.enrolled_description()} />

<FilterBar {fields} search="cerca" searchLabel={m.enrolled_search()} />

<DataTable
	rows={list.items}
	key={(r) => r.id}
	href={detailHref}
	label={m.nav_enrolled()}
	{columns}
	{menu}
	{details}
	{filtered}
	defaultSort="nome"
	onclear={clearFilters}
	empty={{
		title: m.enrolled_empty(),
		description: m.enrolled_empty_description(),
		action: toOffers
	}}
/>

<Pagination total={list.total} perPage={list.per_page} />
