<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { cleared, type FilterField } from '#lib/filters.js';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { money } from '#lib/revenue.js';
	import type { Schemas } from '#lib/api.js';
	import { enrollmentStatus } from '../offerte/status.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	type Row = Schemas['EnrollmentRow'];

	const statusField: FilterField = {
		key: 'stato',
		label: m.enrolled_status(),
		kind: 'select',
		default: ['active'],
		options: [
			{ value: 'active', label: m.enrolled_seg_active() },
			{ value: 'pending', label: m.enrolled_seg_pending() },
			{ value: 'waitlist', label: m.enrolled_seg_waitlist() },
			{ value: 'ended', label: m.enrolled_seg_ended() }
		]
	};
	const fields = $derived<FilterField[]>([
		{
			key: 'offerta',
			label: m.enrolled_offer(),
			kind: 'select',
			options: data.offers.map((o) => ({ value: o.id, label: o.name }))
		},
		{
			key: 'stagione',
			label: m.enrolled_season(),
			kind: 'select',
			options: data.seasons.map((s) => ({ value: s.id, label: s.code }))
		},
		{
			key: 'pagamento',
			label: m.enrolled_payment(),
			kind: 'select',
			options: [
				{ value: 'open', label: m.enrolled_pay_open() },
				{ value: 'overdue', label: m.enrolled_pay_overdue() }
			]
		}
	]);

	const list = $derived(data.enrollments);
	const q = $derived(page.url.searchParams);
	// il filtro predefinito («Attive») nasconde righe: il vuoto vero c'è solo con «Tutte» e senza filtri
	const filtered = $derived(
		(q.get('stato') ?? 'active') !== 'tutti' ||
			!!q.get('cerca') ||
			fields.some((f) => !!q.get(f.key))
	);
	function clearFilters() {
		const next = cleared(q, fields, ['cerca', 'pagina']);
		next.set('stato', 'tutti');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${next}`, { reset: false });
	}

	const variant = (s: string) =>
		s === 'active'
			? 'secondary'
			: s === 'waitlisted' || s.startsWith('pending')
				? 'default'
				: 'outline';
	const day = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
	const fullName = (r: Row) => `${r.last_name} ${r.first_name}`;
	const personHref = (r: Row) => resolve('/(app)/persone/[id]', { id: r.person_id });
	const offerHref = (r: Row) => resolve('/(app)/offerte/[id]', { id: r.offer_id });
	const paymentsHref = (r: Row) => `${personHref(r)}?sezione=pagamenti`;

	const columns: Column<Row>[] = [
		{ label: m.enrolled_col_person(), cell: personCell, primary: true },
		{ label: m.enrolled_offer(), cell: offerCell },
		{ label: m.enrolled_status(), cell: statusCell },
		{ label: m.enrolled_col_since(), cell: sinceCell, from: 'lg' },
		{ label: m.pay_sum_open(), cell: openCell, right: true, end: true }
	];

	const current = $derived(Math.max(1, Number(q.get('pagina')) || 1));
	const pages = $derived(Math.max(1, Math.ceil(list.total / list.per_page)));
	const from = $derived(list.total === 0 ? 0 : (current - 1) * list.per_page + 1);
	const to = $derived(Math.min(list.total, current * list.per_page));
	function go(n: number) {
		const next = new URLSearchParams(page.url.search); // eslint-disable-line svelte/prefer-svelte-reactivity
		if (n > 1) next.set('pagina', String(n));
		else next.delete('pagina');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${next}`, { reset: false, replace: true });
	}
</script>

<svelte:head><title>{m.nav_enrolled()} · {m.app_name()}</title></svelte:head>

{#snippet personCell(r: Row)}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
	<a class="font-semibold underline-offset-4 hover:underline" href={personHref(r)}>{fullName(r)}</a>
{/snippet}
{#snippet offerCell(r: Row)}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
	<a class="underline-offset-4 hover:underline" href={offerHref(r)}>{r.offer_name}</a>
{/snippet}
{#snippet statusCell(r: Row)}
	<Badge variant={variant(r.status)}>{enrollmentStatus[r.status]?.() ?? r.status}</Badge>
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
{#snippet details(r: Row)}
	<dl class="grid gap-x-6 gap-y-1 text-sm sm:grid-cols-2 lg:grid-cols-3">
		<div class="flex gap-2">
			<dt class="text-muted-foreground">{m.pay_sum_total()}</dt>
			<dd class="tabular-nums">{money(r.due_cents)}</dd>
		</div>
		<div class="flex gap-2">
			<dt class="text-muted-foreground">{m.pay_sum_paid()}</dt>
			<dd class="tabular-nums">{money(r.paid_cents)}</dd>
		</div>
		<div class="flex flex-wrap gap-2">
			<dt class="text-muted-foreground">{m.pay_sum_open()}</dt>
			<dd class="tabular-nums">{money(r.open_cents)}</dd>
			{#if r.overdue}<Badge variant="destructive">{m.pay_status_overdue()}</Badge>{/if}
		</div>
		<div class="flex gap-2">
			<dt class="text-muted-foreground">{m.enrolled_col_since()}</dt>
			<dd>{day(r.created_at)}</dd>
		</div>
		<div class="flex gap-2">
			<dt class="text-muted-foreground">{m.enrolled_channel()}</dt>
			<dd>{r.channel}</dd>
		</div>
		{#if r.participant_category}
			<div class="flex gap-2">
				<dt class="text-muted-foreground">{m.enrolled_category()}</dt>
				<dd>{r.participant_category}</dd>
			</div>
		{/if}
		{#if r.choices.length}
			<div class="flex gap-2 sm:col-span-2 lg:col-span-3">
				<dt class="text-muted-foreground">{m.enrolled_choices()}</dt>
				<dd>{r.choices.join(', ')}</dd>
			</div>
		{/if}
	</dl>
	<p class="mt-2">
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
		<a class="text-sm underline underline-offset-4" href={paymentsHref(r)}
			>{m.enrolled_payments()}</a
		>
	</p>
{/snippet}
{#snippet menu(r: Row)}
	<RowMenu
		name={fullName(r)}
		actions={[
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

<FilterBar {fields} quick={statusField} search="cerca" searchLabel={m.enrolled_search()} />

<DataTable
	rows={list.items}
	key={(r) => r.id}
	label={m.nav_enrolled()}
	{columns}
	{menu}
	{details}
	{filtered}
	onclear={clearFilters}
	empty={{
		title: m.enrolled_empty(),
		description: m.enrolled_empty_description(),
		action: toOffers
	}}
/>

{#if list.total > 0}
	<nav class="flex items-center justify-between gap-3 text-sm" aria-label={m.table_pages()}>
		<p class="text-muted-foreground" aria-live="polite">
			{m.table_range({ from, to, total: list.total })}
		</p>
		<div class="flex items-center gap-2">
			<Button
				variant="outline"
				size="icon-sm"
				aria-label={m.table_previous()}
				disabled={current <= 1}
				onclick={() => go(current - 1)}
			>
				<ChevronLeftIcon />
			</Button>
			<span>{m.table_page({ page: current, pages })}</span>
			<Button
				variant="outline"
				size="icon-sm"
				aria-label={m.table_next()}
				disabled={current >= pages}
				onclick={() => go(current + 1)}
			>
				<ChevronRightIcon />
			</Button>
		</div>
	</nav>
{/if}
