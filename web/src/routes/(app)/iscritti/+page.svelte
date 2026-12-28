<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import Pagination from '#lib/components/app/pagination.svelte';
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
	import DocumentsPdf from '#lib/components/app/documents-pdf.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { untrack } from 'svelte';
	import { SvelteMap } from 'svelte/reactivity';
	import { batch } from '#lib/batch.js';
	import { downloadCsv } from '#lib/csv.js';
	import { reload } from '#lib/reload.js';
	import { today } from '#lib/format.js';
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
	import { allPages, filtering, type FilterField, clearFilters } from '#lib/filters.js';
	import { m } from '#lib/paraglide/messages.js';
	import { date as day } from '#lib/format.js';
	import { money } from '#lib/revenue.js';
	import { UserError, type Schemas } from '#lib/api.js';
	import { enrollmentStatus } from '../offerte/status.js';
	import { ALL_SEASONS } from './seasons.js';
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
			nullable: true,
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
		// come in Offerte: si parte dalla stagione aperta più recente, «Tutte» allarga
		{
			key: 'stagione',
			label: m.enrolled_season(),
			icon: CalendarRangeIcon,
			group: offerGroup,
			kind: 'select',
			nullable: true,
			fixed: true,
			default: [data.season],
			options: [
				{ value: ALL_SEASONS, label: m.offers_season_all() },
				...data.seasons.map((s) => ({ value: s.id, label: s.code }))
			]
		},
		...enrollmentFields({
			teachers: data.facets.teachers.map((t) => ({ value: t.person_id, label: t.name })),
			categories: data.facets.categories,
			cities: data.facets.cities,
			statusDefault: 'active'
		}),
		// le scelte e gli add-on solo dell'offerta scelta: di tutte sarebbero centinaia
		...(offer
			? optionFields(
					data.facets.options.filter((o) => o.offer_id === offer),
					data.facets.addons.filter((a) => a.offer_id === offer),
					false
				)
			: [])
	]);

	const list = $derived(data.enrollments);
	const q = $derived(page.url.searchParams);
	// lo stato predefinito («Attive») nasconde righe: il vuoto vero c'è solo con «Tutte» e senza filtri
	const filtered = $derived(
		(q.get('stato') ?? 'active') !== 'tutti' || filtering(q, fields, ['cerca'])
	);

	const channels = channelLabels();
	const missing = missingLabels();
	const fullName = (r: Row) => `${r.last_name} ${r.first_name}`;
	// la pagina dell'iscrizione sa che si arriva da qui: le briciole tornano a Iscritti
	const detailHref = (r: Row) => `${resolve('/(app)/iscrizioni/[id]', { id: r.id })}?da=iscritti`;
	const personHref = (r: Row) => resolve('/(app)/persone/[id]', { id: r.person_id });
	const offerHref = (r: Row) => resolve('/(app)/offerte/[id]', { id: r.offer_id });
	const paymentsHref = (r: Row) => `${personHref(r)}?sezione=pagamenti`;

	// in blocco: approva, ritira, insegnante, esporta (anche fra pagine diverse)
	let selected = $state<string[]>([]);
	const seen = new SvelteMap<string, Row>();
	$effect(() => {
		for (const r of list.items) seen.set(r.id, r);
	});
	// cambiando i filtri la selezione si azzera: «tutti» vuol dire tutti i filtrati
	const filterKey = $derived(data.filterKey);
	$effect.pre(() => {
		void filterKey;
		untrack(() => (selected = []));
	});
	async function selectAll() {
		const all = await allPages<Row>(`/enrollments?${data.query}`);
		for (const r of all) seen.set(r.id, r);
		selected = all.map((r) => r.id);
	}
	const keep = async (ids: string[]) => {
		selected = ids;
		await reload();
	};
	const run = (body: Omit<Schemas['EnrollmentBatch'], 'enrollment_ids'>) =>
		batch('/enrollments/batch', { ...body, enrollment_ids: selected }, keep).then(
			() => (selected = [])
		);
	let confirmation = $state<Confirmation | null>(null);
	const approveSelected = () =>
		(confirmation = {
			title: m.enrollments_approve(),
			detail: m.enrollments_selected({ count: selected.length }),
			action: m.enrollments_approve(),
			run: () => run({ action: 'approve' })
		});
	let withdrawing = $state(false);
	let reason = $state('');
	let assigning = $state(false);
	let teacher = $state<Schemas['PersonRow'] | null>(null);
	let from = $state(today());
	const assign = () =>
		teacher
			? run({ action: 'assign', staff_person_id: teacher.id, valid_from: from || null })
			: Promise.reject(new UserError(m.field_required()));
	function exportPicked() {
		downloadCsv('iscritti.csv', [
			[
				m.person_last_name(),
				m.person_first_name(),
				m.enrolled_offer(),
				m.enrolled_teacher(),
				m.enrolled_status(),
				m.pay_sum_open()
			],
			...selected.flatMap((id) => {
				const r = seen.get(id);
				return r
					? [
							[
								r.last_name,
								r.first_name,
								r.offer_name,
								r.teacher_name ?? '',
								enrollmentStatus[r.status]?.() ?? r.status,
								(r.due_cents / 100).toFixed(2).replace('.', ',')
							]
						]
					: [];
			})
		]);
	}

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

<svelte:head><title>{m.nav_enrolled()} · {data.site.name}</title></svelte:head>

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
	detailsLabel={m.pay_details()}
	{filtered}
	defaultSort="nome"
	onclear={() =>
		clearFilters(fields, ['cerca', 'pagina'], { stato: 'tutti', stagione: ALL_SEASONS })}
	empty={{
		title: m.enrolled_empty(),
		description: m.enrolled_empty_description(),
		action: toOffers
	}}
	bind:selected
	paged
/>

<SelectionBar
	count={selected.length}
	label={m.enrollments_selected({ count: selected.length })}
	onclear={() => (selected = [])}
	total={list.total}
	onall={selectAll}
>
	<Button size="sm" onclick={approveSelected}>{m.enrollments_approve()}</Button>
	<Button
		size="sm"
		variant="outline"
		onclick={() => ((teacher = null), (from = today()), (assigning = true))}
		>{m.enrolled_bulk_teacher()}</Button
	>
	<Button size="sm" variant="outline" onclick={() => ((reason = ''), (withdrawing = true))}
		>{m.enrollments_withdraw()}</Button
	>
	<DocumentsPdf items={selected.map((id) => ({ kind: 'enrollment', id }))} />
	<Button size="sm" variant="outline" onclick={exportPicked}>{m.bulk_export()}</Button>
</SelectionBar>

<FormDialog
	bind:open={withdrawing}
	title={m.enrollments_withdraw()}
	description={m.enrollments_selected({ count: selected.length })}
	destructive
	onsubmit={() => run({ action: 'withdraw', reason })}
>
	<Field.Field>
		<Field.FieldLabel for="enrolled-reason">{m.enrollments_reason()}</Field.FieldLabel>
		<Input id="enrolled-reason" required bind:value={reason} />
	</Field.Field>
</FormDialog>

<FormDialog
	bind:open={assigning}
	title={m.enrolled_bulk_teacher()}
	description={m.enrollments_selected({ count: selected.length })}
	onsubmit={assign}
>
	<Field.FieldGroup>
		<PersonPicker id="enrolled-teacher" label={m.enrolled_teacher()} bind:person={teacher} />
		<Field.Field>
			<Field.FieldLabel for="enrolled-from">{m.groups_from()}</Field.FieldLabel>
			<DatePicker id="enrolled-from" bind:value={from} />
			<Field.FieldDescription>{m.enrolled_bulk_teacher_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<Pagination total={list.total} perPage={list.per_page} />

<ConfirmDialog bind:confirmation />
