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
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { cleared, filtering, type FilterField } from '#lib/filters.js';
	import { longDate as day } from '#lib/format.js';
	import { number } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import Records from './records.svelte';
	import { classes, classLabel, rateLabel, type Rate } from './staff.js';
	import type { PageProps } from './$types';

	/** Collaboratori: incarichi, lettere, compensi dal registro e bonifici. */
	let { data }: PageProps = $props();

	let error = $state<string | null>(null);
	const failed = (e: unknown) =>
		e instanceof ApiError ? [e.message, e.detail].filter(Boolean).join(' · ') : m.error_internal();
	async function letter(e: Schemas['Engagement']) {
		error = null;
		try {
			await api(`/engagements/${e.id}/letter`, { method: 'POST' });
			await invalidateAll();
		} catch (err) {
			error = failed(err);
		}
	}

	// compenso
	let payOpen = $state(false);
	let paying = $state<Schemas['Engagement'] | null>(null);
	let period = $state({ from: '', to: '', euros: null as number | null });
	let preview = $state<Schemas['CompensationPreview'] | null>(null);
	let previewError = $state<string | null>(null);
	function startPay(e: Schemas['Engagement']) {
		const now = new Date();
		const first = new Date(now.getFullYear(), now.getMonth() - 1, 1);
		const last = new Date(now.getFullYear(), now.getMonth(), 0);
		paying = e;
		period = {
			from: first.toLocaleDateString('sv'),
			to: last.toLocaleDateString('sv'),
			euros: null
		};
		preview = null;
		previewError = null;
		payOpen = true;
	}
	$effect(() => {
		if (!paying || !period.from || !period.to) return;
		previewError = null;
		api<Schemas['CompensationPreview']>(
			`/engagements/${paying.id}/compensation-preview?${new URLSearchParams({ from: period.from, to: period.to })}`
		)
			.then((p) => (preview = p))
			.catch((e) => ((preview = null), (previewError = failed(e))));
	});
	const compensate = () =>
		api(`/engagements/${paying!.id}/compensations`, {
			method: 'POST',
			body: {
				period_start: period.from,
				period_end: period.to,
				amount_cents: period.euros != null ? Math.round(period.euros * 100) : null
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
			sort: 'persona',
			value: (e) => e.person_name
		},
		{ label: m.staff_role(), cell: roleCell, sort: 'ruolo', value: (e) => e.role_label },
		{
			label: m.staff_period(),
			cell: periodCell,
			from: 'lg',
			sort: 'dal',
			value: (e) => e.valid_from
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
			options: [...new Map(data.engagements.map((e) => [e.section_id, e.section_name]))].map(
				([value, label]) => ({ value, label })
			)
		}
	]);
	const today = new Date().toLocaleDateString('sv');
	const letterState = (e: Engagement) =>
		e.letter_acknowledged_at ? 'letta' : e.letter_document_id ? 'inviata' : 'da-emettere';
	const param = (k: string) => page.url.searchParams.get(k) ?? '';
	const engagements = $derived(
		data.engagements.filter(
			(e) =>
				(!param('cerca') ||
					`${e.person_name} ${e.role_label}`
						.toLowerCase()
						.includes(param('cerca').toLowerCase())) &&
				(!param('ruolo') || e.role === param('ruolo')) &&
				(!param('lettera') || letterState(e) === param('lettera')) &&
				(!param('inquadramento') || e.classification === param('inquadramento')) &&
				(!param('unita') || e.section_id === param('unita')) &&
				(!param('rapporto') ||
					(param('rapporto') === 'conclusi') === (!!e.valid_to && e.valid_to < today))
		)
	);
	function clearFilters() {
		const q = cleared(page.url.searchParams, fields, ['cerca']);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${q}`, { reset: false });
	}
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
			...(e.letter_document_id || e.letter_acknowledged_at
				? []
				: [{ label: m.staff_letter_issue(), onselect: () => letter(e) }])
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
	count={data.engagements.length}
	description={m.staff_description()}
>
	<Button href={resolve('/(app)/staff/nuovo')}>
		<PlusIcon data-icon="inline-start" />
		{m.staff_new()}
	</Button>
</PageHeader>

{#if error}<ErrorAlert message={error} />{/if}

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
	<PageSection bare title={m.staff_engagements()} count={engagements.length}>
		<FilterBar {fields} />
		<DataTable
			rows={engagements}
			key={(e) => e.id}
			label={m.staff_engagements()}
			{columns}
			{menu}
			empty={{
				title: m.staff_none_title(),
				action: create
			}}
			filtered={filtering(page.url.searchParams, fields, ['cerca'])}
			onclear={clearFilters}
			defaultSort="persona"
		/>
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
							date: new Date().toLocaleDateString('sv')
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
