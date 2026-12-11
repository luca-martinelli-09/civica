<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import { cleared, filtering, type FilterField } from '#lib/filters.js';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import CalendarClockIcon from '@lucide/svelte/icons/calendar-clock';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import EuroIcon from '@lucide/svelte/icons/euro';
	import SirenIcon from '@lucide/svelte/icons/siren';
	import { api } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const late = $derived(data.due.filter((d) => d.days_late > 0));
	const total = $derived(late.reduce((s, d) => s + d.left_cents, 0));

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
	const shown = $derived.by(() => {
		const p = (k: string) => params.get(k) ?? '';
		const [state, from, to, min, max, esc] = [
			'stato',
			'dal',
			'al',
			'importo_da',
			'importo_a',
			'segnalata'
		].map(p);
		const text = p('cerca').toLowerCase();
		return data.due.filter(
			(d) =>
				(state !== 'late' || d.days_late > 0) &&
				(state !== 'upcoming' || d.days_late <= 0) &&
				(!from || d.due_date >= from) &&
				(!to || d.due_date <= to) &&
				(!min || d.left_cents >= Number(min) * 100) &&
				(!max || d.left_cents <= Number(max) * 100) &&
				(!esc || d.escalated === (esc === '1')) &&
				(!text || `${d.person_name} ${d.description}`.toLowerCase().includes(text))
		);
	});
	function clearFilters() {
		const next = cleared(params, filterFields, ['cerca', 'stato']);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${next}`, { reset: false });
	}

	type Policy = {
		reminders?: { days_before: number }[];
		notices?: { days_after: number }[];
		escalate_after_days?: number | null;
		late_fee?: { after_days: number; amount_cents?: number; percent?: number } | null;
	};
	const policy = $derived((data.policy ?? {}) as Policy);
	const list = (xs: number[] | undefined) => (xs ?? []).join(', ');
	const parse = (s: string) =>
		s
			.split(/[\s,;]+/)
			.filter(Boolean)
			.map(Number)
			.filter((n) => Number.isInteger(n));

	let open = $state(false);
	// segnalazione al responsabile e mora: nascoste finché non servono
	let advanced = $state(false);
	let form = $state({
		reminders: '',
		notices: '',
		escalate: '',
		feeAfter: '',
		feeValue: '',
		feeUnit: 'eur'
	});
	function edit() {
		form = {
			reminders: list(policy.reminders?.map((r) => r.days_before)),
			notices: list(policy.notices?.map((n) => n.days_after)),
			escalate: policy.escalate_after_days?.toString() ?? '',
			feeAfter: policy.late_fee?.after_days.toString() ?? '',
			feeValue:
				policy.late_fee?.percent != null
					? String(policy.late_fee.percent)
					: policy.late_fee?.amount_cents != null
						? String(policy.late_fee.amount_cents / 100)
						: '',
			feeUnit: policy.late_fee?.percent != null ? 'pct' : 'eur'
		};
		advanced = !!(form.escalate || form.feeAfter);
		open = true;
	}
	const save = () =>
		api(`/legal-entities/${data.entity}/dunning-policy`, {
			method: 'PUT',
			body: {
				policy: {
					reminders: parse(form.reminders).map((d) => ({ days_before: d })),
					notices: parse(form.notices).map((d) => ({ days_after: d })),
					escalate_after_days: form.escalate ? Number(form.escalate) : null,
					late_fee:
						form.feeAfter && form.feeValue
							? form.feeUnit === 'pct'
								? { after_days: Number(form.feeAfter), percent: Number(form.feeValue) }
								: {
										after_days: Number(form.feeAfter),
										amount_cents: Math.round(Number(form.feeValue) * 100)
									}
							: null
				}
			}
		});
</script>

{#snippet personCell(d: (typeof data.due)[number])}
	<!-- eslint-disable svelte/no-navigation-without-resolve -- la scheda viene da resolve(), più la sezione -->
	<a
		class="font-medium hover:underline"
		href={`${resolve('/(app)/persone/[id]', { id: d.person_id })}?sezione=pagamenti`}
	>
		{d.person_name}
	</a>
{/snippet}
{#snippet itemCell(d: (typeof data.due)[number])}{d.description}{/snippet}
{#snippet dateCell(d: (typeof data.due)[number])}
	{date(d.due_date)}
	{#if d.days_late > 0}
		<Badge variant={d.escalated ? 'default' : 'outline'}>
			{m.due_late({ days: d.days_late })}
		</Badge>
	{/if}
{/snippet}
{#snippet leftCell(d: (typeof data.due)[number])}{money(d.left_cents)}{/snippet}

<svelte:head><title>{m.due_title()} · {m.app_name()}</title></svelte:head>

<PageHeader
	title={m.due_title()}
	count={data.due.length}
	description={late.length
		? m.due_summary({ count: late.length, amount: money(total) })
		: m.due_none()}
/>

<FilterBar fields={filterFields} quick={statusField} searchLabel={m.due_search()} />

<DataTable
	rows={shown}
	key={(d) => d.id}
	label={m.due_title()}
	name={(d) => d.person_name}
	columns={[
		{
			label: m.members_name(),
			cell: personCell,
			primary: true,
			sort: 'persona',
			value: (d) => d.person_name
		},
		{ label: m.due_item(), cell: itemCell, sort: 'voce', value: (d) => d.description },
		{ label: m.due_date(), cell: dateCell, sort: 'scadenza', value: (d) => d.due_date },
		{
			label: m.due_left(),
			cell: leftCell,
			right: true,
			end: true,
			sort: 'importo',
			value: (d) => d.left_cents
		}
	] satisfies Column<(typeof data.due)[number]>[]}
	empty={{ title: m.due_empty_title(), description: m.due_empty() }}
	filtered={filtering(params, filterFields, ['cerca', 'stato'])}
	onclear={clearFilters}
	defaultSort="scadenza"
/>

<PageSection title={m.due_policy()}>
	{#snippet description()}
		{#if data.policy}
			{m.due_policy_summary({
				reminders: list(policy.reminders?.map((r) => r.days_before)) || '—',
				notices: list(policy.notices?.map((n) => n.days_after)) || '—'
			})}
			{#if policy.escalate_after_days}
				{m.due_policy_escalate({ days: policy.escalate_after_days })}
			{/if}
			{#if policy.late_fee}
				{m.due_policy_late_fee({
					amount:
						policy.late_fee.percent != null
							? `${policy.late_fee.percent}%`
							: money(policy.late_fee.amount_cents ?? 0),
					days: policy.late_fee.after_days
				})}
			{/if}
		{:else}
			{m.due_policy_none()}
		{/if}
	{/snippet}
	{#snippet action()}
		<Button variant="outline" onclick={edit} disabled={!data.entity}>{m.due_policy_edit()}</Button>
	{/snippet}
</PageSection>

<FormDialog bind:open title={m.due_policy()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="policy-reminders">{m.due_reminders()}</Field.FieldLabel>
			<Input id="policy-reminders" placeholder="7, 1" bind:value={form.reminders} />
			<Field.FieldDescription>{m.due_reminders_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="policy-notices">{m.due_notices()}</Field.FieldLabel>
			<Input id="policy-notices" placeholder="7, 30" bind:value={form.notices} />
			<Field.FieldDescription>{m.due_notices_hint()}</Field.FieldDescription>
		</Field.Field>
		<SwitchField id="policy-advanced" label={m.due_advanced()} bind:checked={advanced} />
		<Field.Field hidden={!advanced}>
			<Field.FieldLabel for="policy-escalate">{m.due_escalate()}</Field.FieldLabel>
			<Input id="policy-escalate" type="number" min="1" bind:value={form.escalate} />
			<Field.FieldDescription>{m.due_escalate_hint()}</Field.FieldDescription>
		</Field.Field>
		<div class="grid grid-cols-3 gap-3" hidden={!advanced}>
			<Field.Field>
				<Field.FieldLabel for="policy-fee-after">{m.due_late_fee_after()}</Field.FieldLabel>
				<Input id="policy-fee-after" type="number" min="1" bind:value={form.feeAfter} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="policy-fee-amount">{m.due_late_fee_amount()}</Field.FieldLabel>
				<Input
					id="policy-fee-amount"
					type="number"
					min="0.01"
					step="0.01"
					required={!!form.feeAfter}
					bind:value={form.feeValue}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="policy-fee-unit">{m.due_late_fee_unit()}</Field.FieldLabel>
				<Choice
					id="policy-fee-unit"
					items={[
						{ value: 'eur', label: '€' },
						{ value: 'pct', label: m.due_late_fee_percent() }
					]}
					bind:value={form.feeUnit}
				/>
			</Field.Field>
		</div>
	</Field.FieldGroup>
</FormDialog>
