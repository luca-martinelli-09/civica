<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import Pagination from '#lib/components/app/pagination.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import { filtering, type FilterField, clearFilters } from '#lib/filters.js';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import CalendarClockIcon from '@lucide/svelte/icons/calendar-clock';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import EuroIcon from '@lucide/svelte/icons/euro';
	import SirenIcon from '@lucide/svelte/icons/siren';
	import { api, type Schemas } from '#lib/api.js';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { batch } from '#lib/batch.js';
	import { reload } from '#lib/reload.js';
	import { methodLabel } from '#lib/movements.js';
	import { today } from '#lib/format.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { policyText } from '#lib/reminders.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	type Due = Schemas['DueInstallment'];

	const params = $derived(page.url.searchParams);
	const filterFields: FilterField[] = [
		{
			key: 'entro',
			label: m.lc_due_within(),
			icon: CalendarClockIcon,
			kind: 'select',
			fixed: true,
			default: ['30'],
			options: [30, 60, 90, 180, 365].map((d) => ({
				value: String(d),
				label: m.lc_due_days({ days: d })
			}))
		},
		{
			key: 'scadenza',
			label: m.due_date(),
			icon: CalendarIcon,
			kind: 'date-range',
			params: ['dal', 'al']
		},
		{ key: 'importo', label: m.due_left(), icon: EuroIcon, kind: 'amount-range' },
		{ key: 'segnalata', label: m.lc_due_escalated(), icon: SirenIcon, kind: 'bool' }
	];
	const statusField: FilterField = {
		key: 'stato',
		label: m.pay_col_status(),
		kind: 'select',
		options: [
			{ value: 'late', label: m.due_filter_late() },
			{ value: 'upcoming', label: m.due_filter_upcoming() }
		]
	};
	// filtri e ordine li applica l'API, su tutte le pagine

	// in blocco: avviso subito o pagate, un incasso per rata col residuo
	let selected = $state<string[]>([]);
	let error = $state<string | null>(null);
	const keep = async (ids: string[]) => {
		selected = ids;
		await reload();
	};
	const run = (body: Omit<Schemas['InstallmentBatch'], 'installment_ids'>) =>
		batch('/installments/batch', { ...body, installment_ids: selected }, keep).then(async () => {
			selected = [];
			await reload();
		});
	// prima dell'avviso, quante email partono e chi si salta: l'anteprima non manda nulla
	let reminding = $state(false);
	let preview = $state<Schemas['ReminderBatchPreview'] | null>(null);
	async function remindSelected() {
		error = null;
		try {
			preview = await api<Schemas['ReminderBatchPreview']>('/installments/batch/reminder-preview', {
				method: 'POST',
				body: { installment_ids: selected }
			});
			reminding = true;
		} catch (e) {
			error = e instanceof Error ? e.message : m.error_internal();
		}
	}
	// il totale delle rate scelte in questa pagina, per la conferma dell'incasso
	const selectedTotal = $derived(
		data.due.items.filter((d) => selected.includes(d.id)).reduce((t, d) => t + d.left_cents, 0)
	);
	let paying = $state(false);
	let method = $state('cash');
	let paidOn = $state(today());
	let withReceipt = $state(true);
	const methods = ['cash', 'bank_transfer', 'pos', 'check', 'other'].map((value) => ({
		value,
		label: methodLabel(value)
	}));
</script>

{#snippet personCell(d: Due)}
	<!-- eslint-disable svelte/no-navigation-without-resolve -- la scheda viene da resolve(), più la sezione -->
	<a
		class="font-medium hover:underline"
		href={`${resolve('/(app)/persone/[id]', { id: d.person_id })}?sezione=pagamenti`}
	>
		{d.person_name}
	</a>
{/snippet}
{#snippet itemCell(d: Due)}{d.description}{/snippet}
{#snippet dateCell(d: Due)}
	{date(d.due_date)}
	{#if d.days_late > 0}
		<Badge variant={d.escalated ? 'default' : 'outline'}>
			{m.due_late({ days: d.days_late })}
		</Badge>
	{/if}
{/snippet}
{#snippet leftCell(d: Due)}{money(d.left_cents)}{/snippet}

<svelte:head><title>{m.due_title()} · {data.site.name}</title></svelte:head>

<PageHeader
	title={m.due_title()}
	count={data.due.total}
	description={data.due.late_count
		? m.due_summary({ count: data.due.late_count, amount: money(data.due.late_cents) })
		: m.due_none()}
/>

<FilterBar fields={filterFields} quick={statusField} searchLabel={m.due_search()} />

{#if error}<ErrorAlert message={error} />{/if}

<DataTable
	rows={data.due.items}
	key={(d) => d.id}
	label={m.due_title()}
	name={(d) => d.person_name}
	columns={[
		{
			label: m.members_name(),
			cell: personCell,
			primary: true,
			sort: 'persona'
		},
		{ label: m.due_item(), cell: itemCell, sort: 'voce' },
		{ label: m.due_date(), cell: dateCell, sort: 'scadenza' },
		{
			label: m.due_left(),
			cell: leftCell,
			right: true,
			end: true,
			sort: 'importo'
		}
	] satisfies Column<Due>[]}
	empty={{ title: m.due_empty_title(), description: m.due_empty() }}
	filtered={filtering(params, filterFields, ['cerca', 'stato'])}
	onclear={() => clearFilters(filterFields, ['cerca', 'stato'])}
	defaultSort="scadenza"
	bind:selected
/>
<SelectionBar
	count={selected.length}
	label={m.due_selected({ count: selected.length })}
	onclear={() => (selected = [])}
>
	<Button size="sm" onclick={remindSelected}>{m.due_bulk_remind()}</Button>
	<Button
		size="sm"
		variant="outline"
		onclick={() => ((method = 'cash'), (paidOn = today()), (paying = true))}
		>{m.due_bulk_pay()}</Button
	>
</SelectionBar>

<FormDialog
	bind:open={reminding}
	title={m.due_bulk_remind()}
	description={preview
		? [
				m.due_remind_confirm({
					emails: preview.emails,
					installments: preview.installments,
					people: preview.people
				}),
				preview.skipped.length ? m.due_remind_skipped({ count: preview.skipped.length }) : ''
			]
				.filter(Boolean)
				.join(' ')
		: ''}
	submitLabel={m.due_remind_send()}
	disabled={!preview?.emails}
	onsubmit={() => run({ action: 'remind', method: '', issue_receipt: false })}
/>

<FormDialog
	bind:open={paying}
	title={m.due_bulk_pay()}
	description={`${m.due_bulk_pay_hint({ count: selected.length })} ${m.due_bulk_pay_total({ amount: money(selectedTotal) })}`}
	onsubmit={() =>
		run({ action: 'pay', method, received_on: paidOn || null, issue_receipt: withReceipt })}
>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="due-method">{m.payments_method()}</Field.FieldLabel>
				<Choice id="due-method" items={methods} bind:value={method} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="due-day">{m.pay_col_date()}</Field.FieldLabel>
				<DatePicker id="due-day" bind:value={paidOn} />
			</Field.Field>
		</div>
		<Field.Field orientation="horizontal">
			<Switch id="due-receipt" bind:checked={withReceipt} />
			<Field.FieldLabel for="due-receipt">{m.payments_bulk_receipts()}</Field.FieldLabel>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
<Pagination total={data.due.total} perPage={data.due.per_page} />

<PageSection title={m.due_policy()}>
	{#snippet description()}{policyText(data.policy) || m.due_policy_none()}{/snippet}
	{#snippet action()}
		<Button variant="outline" href={resolve('/(app)/impostazioni/promemoria')}>
			{m.due_policy_edit()}
		</Button>
	{/snippet}
</PageSection>
