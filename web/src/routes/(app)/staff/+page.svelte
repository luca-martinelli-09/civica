<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import BriefcaseIcon from '@lucide/svelte/icons/briefcase';
	import Building2Icon from '@lucide/svelte/icons/building-2';
	import LinkIcon from '@lucide/svelte/icons/link';
	import MailIcon from '@lucide/svelte/icons/mail';
	import ScaleIcon from '@lucide/svelte/icons/scale';
	import { untrack } from 'svelte';
	import { SvelteMap } from 'svelte/reactivity';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import Pagination from '#lib/components/app/pagination.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { allPages, filtering, type FilterField, clearFilters } from '#lib/filters.js';
	import { date as day, today as todayIso } from '#lib/format.js';
	import { number } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money, toCents } from '#lib/revenue.js';
	import Records from './records.svelte';
	import BulkPayDialog from './bulk-pay-dialog.svelte';
	import IssueDialog from './issue-dialog.svelte';
	import ReadDialog from './read-dialog.svelte';
	import {
		classes,
		classLabel,
		engagementsQuery,
		failed,
		isIssued,
		lastMonth,
		rateLabel,
		type Rate
	} from './staff.js';
	import type { PageProps } from './$types';

	/** Collaboratori: incarichi, lettere, compensi dal registro e bonifici. */
	let { data }: PageProps = $props();

	// azioni in blocco sugli incarichi spuntati, anche di altre pagine: le righe viste restano note
	let picked = $state<string[]>([]);
	const seen = new SvelteMap<string, Engagement>();
	const query = $derived(engagementsQuery(page.url));
	let last = { query: '', url: '', ids: [] as string[] };
	$effect(() => {
		const rows = data.engagements.items;
		const now = { query, url: page.url.href, ids: rows.map((e) => e.id) };
		for (const e of rows) seen.set(e.id, e);
		untrack(() => {
			// filtri cambiati: la selezione riparte; stessa pagina ricaricata: chi è sparito ne esce
			if (now.query !== last.query) picked = [];
			else if (now.url === last.url) {
				const gone = last.ids.filter((id) => !now.ids.includes(id));
				if (picked.some((id) => gone.includes(id)))
					picked = picked.filter((id) => !gone.includes(id));
			}
		});
		last = now;
	});
	/** «Seleziona tutti i N»: gli incarichi dei filtri in tutte le pagine. */
	async function pickAll() {
		const all = await allPages<Engagement>(query);
		for (const e of all) seen.set(e.id, e);
		picked = all.map((e) => e.id);
	}
	const pickedEngagements = () => picked.flatMap((id) => seen.get(id) ?? []);
	/** Dopo un'azione restano spuntati solo gli incarichi non riusciti. */
	const unpick = (handled: string[], failed: string[]) =>
		(picked = picked.filter((id) => !handled.includes(id) || failed.includes(id)));

	let issueOpen = $state(false);
	let issuing = $state<Engagement[]>([]);
	function startIssue(list: Engagement[]) {
		issuing = list;
		issueOpen = true;
	}
	let readOpen = $state(false);
	let reading = $state<Engagement | null>(null);
	function read(e: Engagement) {
		reading = e;
		readOpen = true;
	}
	let bulkPayOpen = $state(false);
	let bulkPaying = $state<Engagement[]>([]);

	// compenso
	let payOpen = $state(false);
	let paying = $state<Schemas['Engagement'] | null>(null);
	let period = $state({ from: '', to: '', euros: null as number | null });
	let preview = $state<Schemas['CompensationPreview'] | null>(null);
	let previewError = $state<string | null>(null);
	function startPay(e: Schemas['Engagement']) {
		paying = e;
		period = { ...lastMonth(), euros: null };
		preview = null;
		previewError = null;
		payOpen = true;
	}
	$effect(() => {
		if (!paying || !period.from || !period.to) return;
		previewError = null;
		// cambiando periodo, l'anteprima del periodo di prima non scrive più
		let stale = false;
		api<Schemas['CompensationPreview']>(
			`/engagements/${paying.id}/compensation-preview?${new URLSearchParams({ from: period.from, to: period.to })}`
		)
			.then((p) => !stale && (preview = p))
			.catch((e) => !stale && ((preview = null), (previewError = failed(e))));
		return () => (stale = true);
	});
	const compensate = () =>
		api(`/engagements/${paying!.id}/compensations`, {
			method: 'POST',
			body: {
				period_start: period.from,
				period_end: period.to,
				amount_cents: period.euros != null ? toCents(period.euros) : null
			} satisfies Schemas['CompensationInput']
		});

	// distinta
	let batchOpen = $state(false);
	let batch = $state({ entity: '', date: '' });
	let made = $state<Schemas['Payout'] | null>(null);
	const prepare = async () => {
		made = await api<Schemas['Payout']>('/payout-batches', {
			method: 'POST',
			body: {
				legal_entity_id: batch.entity,
				execution_date: batch.date
			} satisfies Schemas['PayoutInput']
		});
	};
	type Engagement = Schemas['Engagement'];
	const columns: Column<Engagement>[] = [
		{
			label: m.gov_person(),
			cell: personCell,
			primary: true,
			sort: 'persona'
		},
		{ label: m.staff_role(), cell: roleCell, sort: 'ruolo' },
		{
			label: m.staff_period(),
			cell: periodCell,
			from: 'lg',
			sort: 'dal'
		},
		{ label: m.staff_rate(), cell: rateCell, end: true },
		{ label: m.staff_letter(), cell: letterCell }
	];
	type Unpaid = Schemas['Compensation'];
	const unpaidColumns: Column<Unpaid>[] = [
		{
			label: m.gov_person(),
			cell: unpaidPerson,
			primary: true,
			sort: 'persona',
			value: (c) => c.person_name
		},
		{ label: m.staff_period(), cell: unpaidPeriod },
		{
			label: m.pay_sum_total(),
			cell: unpaidAmount,
			right: true,
			end: true,
			sort: 'importo',
			value: (c) => c.amount_cents
		}
	];
	type Batch = Schemas['PayoutBatch'];
	const batchColumns: Column<Batch>[] = [
		{ label: m.staff_execution(), cell: batchDate, primary: true },
		{ label: m.staff_batches(), cell: batchTransfers },
		{ label: m.pay_sum_total(), cell: batchTotal, right: true },
		{ label: 'XML', cell: batchXml }
	];
	const fields = $derived<FilterField[]>([
		{
			key: 'rapporto',
			label: m.members_relation(),
			icon: LinkIcon,
			kind: 'select',
			options: [
				{ value: 'in-corso', label: m.staff_relation_current() },
				{ value: 'conclusi', label: m.staff_relation_ended() }
			]
		},
		{
			key: 'ruolo',
			label: m.staff_role(),
			icon: BriefcaseIcon,
			kind: 'select',
			options: data.roles.map((r) => ({ value: r.code, label: r.label }))
		},
		{
			key: 'lettera',
			label: m.staff_letter(),
			icon: MailIcon,
			kind: 'select',
			options: [
				{ value: 'letta', label: m.staff_letter_read() },
				{ value: 'inviata', label: m.staff_letter_sent() },
				{ value: 'da-emettere', label: m.staff_letter_todo() }
			]
		},
		{
			key: 'inquadramento',
			label: m.staff_classification(),
			icon: ScaleIcon,
			kind: 'select',
			options: classes.map(([value, label]) => ({ value, label: label() }))
		},
		{
			key: 'unita',
			label: m.offers_unit(),
			icon: Building2Icon,
			kind: 'select',
			options: data.engagements.sections.map((s) => ({ value: s.id, label: s.name }))
		}
	]);
	const reasons: Record<string, () => string> = {
		no_iban: m.staff_no_iban,
		not_verified: m.staff_not_verified
	};
</script>

{#snippet personCell(e: Engagement)}
	<!-- eslint-disable svelte/no-navigation-without-resolve -- la sezione è una query sul percorso risolto -->
	<a
		class="font-semibold underline-offset-4 hover:underline"
		href={`${resolve('/(app)/persone/[id]', { id: e.person_id })}?sezione=collaborazioni`}
		>{e.person_name}</a
	>
	<!-- eslint-enable svelte/no-navigation-without-resolve -->
{/snippet}
{#snippet roleCell(e: Engagement)}
	<span class="flex flex-col">
		<span>{e.role_label}</span>
		<span class="text-xs text-muted-foreground"
			>{classLabel(e.classification)} · {e.section_name}</span
		>
	</span>
{/snippet}
{#snippet periodCell(e: Engagement)}
	{day(e.valid_from)}{e.valid_to ? ` – ${day(e.valid_to)}` : ''}
{/snippet}
{#snippet rateCell(e: Engagement)}{rateLabel(e.rate as Rate)}{/snippet}
{#snippet letterCell(e: Engagement)}
	{#if e.letter_document_id}
		<button
			type="button"
			class="cursor-pointer rounded-4xl outline-none focus-visible:ring-[3px] focus-visible:ring-ring"
			title={m.staff_letter_view()}
			onclick={() => read(e)}
		>
			{@render letterBadge(e)}
		</button>
	{:else}
		{@render letterBadge(e)}
	{/if}
{/snippet}
{#snippet letterBadge(e: Engagement)}
	{#if e.letter_acknowledged_at}
		<Badge variant="secondary">{m.staff_letter_read()}</Badge>
	{:else if e.letter_document_id}
		<Badge variant="outline">{m.staff_letter_sent()}</Badge>
	{:else}
		<Badge variant="outline">{m.staff_letter_todo()}</Badge>
	{/if}
{/snippet}
{#snippet menu(e: Engagement)}
	<RowMenu
		name={e.person_name}
		actions={[
			{ label: m.staff_compensate(), onselect: () => startPay(e) },
			...(e.letter_document_id ? [{ label: m.staff_letter_view(), onselect: () => read(e) }] : []),
			{
				label: isIssued(e) ? m.staff_letter_again() : m.staff_letter_issue(),
				onselect: () => startIssue([e])
			}
		]}
	/>
{/snippet}
{#snippet create()}
	<Button size="sm" variant="outline" href={resolve('/(app)/staff/nuovo')}>
		<PlusIcon data-icon="inline-start" />
		{m.staff_new()}
	</Button>
{/snippet}

<svelte:head><title>{m.staff_title()} · {m.app_name()}</title></svelte:head>

<PageHeader
	title={m.staff_title()}
	count={data.engagements.total}
	description={m.staff_description()}
>
	<Button href={resolve('/(app)/staff/nuovo')}>
		<PlusIcon data-icon="inline-start" />
		{m.staff_new()}
	</Button>
</PageHeader>

{#snippet unpaidPerson(c: Unpaid)}<span class="font-medium">{c.person_name}</span>{/snippet}
{#snippet unpaidPeriod(c: Unpaid)}{day(c.period_start)} – {day(c.period_end)}{/snippet}
{#snippet unpaidAmount(c: Unpaid)}<span class="tabular-nums">{money(c.amount_cents)}</span
	>{/snippet}
{#snippet batchDate(b: Batch)}{day(b.execution_date)}{/snippet}
{#snippet batchTransfers(b: Batch)}{m.staff_transfers({ count: b.transfers })}{/snippet}
{#snippet batchTotal(b: Batch)}<span class="tabular-nums">{money(b.total_cents)}</span>{/snippet}
{#snippet batchXml(b: Batch)}
	<Button size="sm" variant="ghost" href={`/api/payout-batches/${b.id}/xml`} download>
		<FileDownIcon data-icon="inline-start" />
		XML
	</Button>
{/snippet}

<div class="flex flex-col gap-4">
	<PageSection bare title={m.staff_engagements()} count={data.engagements.total}>
		<FilterBar {fields} />
		<DataTable
			rows={data.engagements.items}
			key={(e) => e.id}
			label={m.staff_engagements()}
			{columns}
			{menu}
			name={(e) => e.person_name}
			bind:selected={picked}
			empty={{
				title: m.staff_none_title(),
				action: create
			}}
			filtered={filtering(page.url.searchParams, fields, ['cerca'])}
			onclear={() => clearFilters(fields, ['cerca'])}
			paged
		/>
		<Pagination total={data.engagements.total} perPage={data.engagements.per_page} />
		<SelectionBar
			count={picked.length}
			label={m.staff_selected({ count: picked.length })}
			onclear={() => (picked = [])}
			total={data.engagements.total}
			onall={pickAll}
		>
			<Button size="sm" onclick={() => ((bulkPaying = pickedEngagements()), (bulkPayOpen = true))}>
				{m.staff_compensate()}
			</Button>
			<Button size="sm" variant="outline" onclick={() => startIssue(pickedEngagements())}>
				{m.staff_letters_issue()}
			</Button>
		</SelectionBar>
	</PageSection>

	<PageSection bare title={m.staff_unpaid()}>
		{#snippet action()}
			{#if data.batches}
				<Button
					size="sm"
					variant="outline"
					disabled={!data.unpaid.length}
					onclick={() => (
						(batch = {
							entity: data.structure.legal_entities[0]?.id ?? '',
							date: todayIso()
						}),
						(made = null),
						(batchOpen = true)
					)}
				>
					{m.staff_prepare_batch()}
				</Button>
			{/if}
		{/snippet}
		{#if made}
			<div class="flex flex-col gap-2 text-sm" role="status">
				<span
					>{m.staff_batch_done({
						count: made.included.length,
						total: money(made.total_cents)
					})}</span
				>
				{#each made.excluded as x (x.person_name + x.amount_cents)}
					<ErrorAlert
						message={`${x.person_name} · ${money(x.amount_cents)} · ${reasons[x.reason ?? '']?.()}`}
					/>
				{/each}
			</div>
		{/if}
		<DataTable
			rows={data.unpaid}
			key={(c) => c.id}
			name={(c) => c.person_name}
			label={m.staff_unpaid()}
			columns={unpaidColumns}
			sortParam="ordine_compensi"
			empty={{ title: m.staff_nothing_unpaid() }}
		/>
		{#if data.batches?.length}
			<h3 class="text-sm font-semibold">{m.staff_batches()}</h3>
			<DataTable
				rows={data.batches}
				key={(b) => b.id}
				label={m.staff_batches()}
				columns={batchColumns}
			/>
		{/if}
	</PageSection>
</div>

<Records
	year={data.year}
	thresholds={data.thresholds}
	claims={data.claims}
	policies={data.policies}
	coverage={data.coverage}
	entities={data.structure.legal_entities}
/>

<IssueDialog bind:open={issueOpen} bind:engagements={issuing} ondone={unpick} />
<ReadDialog bind:open={readOpen} engagement={reading} />
<BulkPayDialog bind:open={bulkPayOpen} bind:engagements={bulkPaying} ondone={unpick} />

<FormDialog
	bind:open={payOpen}
	title={m.staff_compensate()}
	description={paying?.person_name}
	onsubmit={compensate}
>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="cp-from">{m.gov_from()}</Field.FieldLabel>
				<DatePicker id="cp-from" required bind:value={period.from} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="cp-to">{m.staff_until()}</Field.FieldLabel>
				<DatePicker id="cp-to" required bind:value={period.to} />
			</Field.Field>
		</div>
		{#if previewError}<ErrorAlert message={previewError} />{/if}
		{#if preview}
			<p class="text-sm" role="status">
				{m.staff_preview({
					lessons: preview.lessons,
					hours: number(preview.minutes / 60, 1),
					amount: money(preview.amount_cents)
				})}
			</p>
		{/if}
		<Field.Field>
			<Field.FieldLabel for="cp-amount">{m.staff_amount_override()}</Field.FieldLabel>
			<Input id="cp-amount" type="number" min="0" step="0.01" bind:value={period.euros} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={batchOpen}
	title={m.staff_prepare_batch()}
	description={m.staff_batch_hint()}
	onsubmit={prepare}
>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="pb-entity">{m.gov_entity()}</Field.FieldLabel>
				<Choice
					id="pb-entity"
					items={data.structure.legal_entities.map((e) => ({ value: e.id, label: e.name }))}
					bind:value={batch.entity}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="pb-date">{m.staff_execution()}</Field.FieldLabel>
				<DatePicker id="pb-date" required bind:value={batch.date} />
			</Field.Field>
		</div>
	</Field.FieldGroup>
</FormDialog>
