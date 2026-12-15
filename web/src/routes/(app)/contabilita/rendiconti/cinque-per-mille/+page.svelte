<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import TrashIcon from '@lucide/svelte/icons/trash-2';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import SearchChoice from '#lib/components/app/search-choice.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money, toCents } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	/** Il rendiconto del 5 per mille: l'incasso, le spese che ha coperto e la relazione. */
	let { data }: PageProps = $props();

	type Expense = Schemas['FundExpense'];
	type Line = Schemas['FundLine'];
	const s = $derived(data.statement);
	const back = resolve('/(app)/contabilita/rendiconti');
	const here = resolve('/(app)/contabilita/rendiconti/cinque-per-mille');
	const key = (e: { source: string; source_id: string }) => `${e.source}:${e.source_id}`;
	// un rendiconto nuovo parte dall'ultimo incasso non ancora rendicontato; la somma arriva di
	// solito l'anno dopo l'anno finanziario
	// svelte-ignore state_referenced_locally
	const first = data.receipts[0];
	// svelte-ignore state_referenced_locally
	let form = $state({
		entity: s?.legal_entity_id ?? first?.legal_entity_id ?? data.entities[0]?.id ?? '',
		year: s?.year ?? (first ? Number(first.received_on.slice(0, 4)) : new Date().getFullYear()) - 1,
		on: s?.received_on ?? first?.received_on ?? '',
		euros: (s?.received_cents ?? first?.amount_cents ?? 0) / 100,
		representative: s?.representative ?? '',
		code: s?.representative_tax_code ?? '',
		aside: (s?.set_aside_cents ?? 0) / 100,
		presentation: s?.presentation ?? '',
		report: s?.report ?? '',
		items: (s?.items ?? []).map((e) => ({
			...e,
			line: e.line ?? '3',
			euros: e.amount_cents / 100
		}))
	});
	const available = $derived(
		[...(s?.items ?? []), ...(s?.candidates ?? [])].filter(
			(e) => !form.items.some((i) => key(i) === key(e))
		)
	);
	const find = (k: string) => available.find((e) => key(e) === k);
	let adding = $state('');
	function add(k: string) {
		const e = find(k);
		if (e) form.items.push({ ...e, line: '3', euros: e.movement_cents / 100, set_aside: false });
		adding = '';
	}
	const lineItems = $derived(
		(s?.set_aside_lines ?? []).map((l) => ({ value: l.code, label: `${l.code} ${l.label}` }))
	);
	async function save() {
		await api(
			data.path ?? `/legal-entities/${form.entity}/five-per-thousand-statements/${form.year}`,
			{
				method: 'PUT',
				body: {
					received_on: form.on,
					received_cents: toCents(form.euros),
					representative: form.representative,
					representative_tax_code: form.code,
					set_aside_cents: toCents(form.aside),
					presentation: form.presentation,
					report: form.report,
					items: form.items.map((i) => ({
						source: i.source,
						source_id: i.source_id,
						line: i.line,
						amount_cents: toCents(i.euros),
						set_aside: i.set_aside
					}))
				} satisfies Schemas['FivePerThousandInput']
			}
		);
		if (!s)
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve()
			await goto(`${here}?entita=${form.entity}&anno=${form.year}`, { replaceState: true });
	}
	let removing = $state(false);
	async function remove() {
		await api(data.path!, { method: 'DELETE' });
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve()
		await goto(back);
	}
</script>

{#snippet label(l: Line)}{l.code} {l.label}{/snippet}
{#snippet cents(l: Line)}{money(l.cents)}{/snippet}
{#snippet model(title: string, rows: Line[], total: number)}
	<DataTable
		{rows}
		key={(l) => l.code}
		label={title}
		showTotals
		columns={[
			{ label: title, cell: label, primary: true, total: m.st_total() },
			{ label: m.ledger_amount(), cell: cents, right: true, end: true, total: money(total) }
		] satisfies Column<Line>[]}
	/>
{/snippet}

<svelte:head
	><title>{s ? m.st_five_year({ year: s.year }) : m.st_new_five()} · {m.app_name()}</title
	></svelte:head
>

{#snippet remove_()}
	<Button variant="ghost" onclick={() => (removing = true)}>{m.delete()}</Button>
{/snippet}

<FormPage
	title={s ? m.st_five_year({ year: s.year }) : m.st_new_five()}
	description={m.st_official_form()}
	crumbs={[{ label: m.nav_statements(), href: back }]}
	cancelHref={s ? undefined : back}
	value={form}
	onsubmit={save}
	extra={s ? remove_ : undefined}
>
	{#snippet header()}
		{#if s}
			<Button variant="outline" href="/api{data.path}?format=xlsx" download>{m.st_excel()}</Button>
			<Button variant="outline" href="/api{data.path}?format=pdf" download>
				<FileDownIcon data-icon="inline-start" />{m.st_pdf()}
			</Button>
		{/if}
	{/snippet}

	{#if s}
		<Alert.Root>
			<Alert.Description>
				{m.st_due({ date: date(s.due_on) })}
				{#if s.set_aside_cents}{m.st_set_aside_due({ date: date(s.set_aside_due_on) })}{/if}
				{#if s.must_transmit}{m.st_must_transmit()}{/if}
			</Alert.Description>
		</Alert.Root>
	{/if}

	<FormSection title={m.st_receipt_data()}>
		{#if !s && data.entities.length > 1}
			<Field.Field class="md:col-span-2">
				<Field.FieldLabel for="fv-entity">{m.ms_entity()}</Field.FieldLabel>
				<Choice
					id="fv-entity"
					items={data.entities.map((e) => ({ value: e.id, label: e.name }))}
					bind:value={form.entity}
				/>
			</Field.Field>
		{/if}
		<Field.Field>
			<Field.FieldLabel for="fv-year">{m.st_tax_year()}</Field.FieldLabel>
			<Input
				id="fv-year"
				type="number"
				min="2006"
				max="2100"
				required
				disabled={!!s}
				bind:value={form.year}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="fv-on">{m.st_received_on()}</Field.FieldLabel>
			<DatePicker id="fv-on" required bind:value={form.on} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="fv-euros">{m.st_received_amount()}</Field.FieldLabel>
			<Input id="fv-euros" type="number" min="0.01" step="0.01" required bind:value={form.euros} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="fv-aside">{m.st_set_aside()}</Field.FieldLabel>
			<Input id="fv-aside" type="number" min="0" step="0.01" bind:value={form.aside} />
			<Field.FieldDescription>{m.st_set_aside_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="fv-rep">{m.st_representative()}</Field.FieldLabel>
			<Input id="fv-rep" maxlength={200} bind:value={form.representative} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="fv-code">{m.st_representative_code()}</Field.FieldLabel>
			<Input id="fv-code" maxlength={16} bind:value={form.code} />
		</Field.Field>
	</FormSection>

	<FormSection title={m.st_expenses()} description={m.st_expenses_hint()} columns={1}>
		{#if s}
			{#each form.items as item, i (key(item))}
				<div class="grid gap-3 border-b pb-4 md:grid-cols-[1fr_9rem_auto]">
					<div class="text-sm md:col-span-2">
						<span class="font-medium">{item.counterpart || item.description}</span>
						<span class="block text-xs text-muted-foreground"
							>{[
								date(item.day),
								item.counterpart ? item.description : null,
								money(item.movement_cents)
							]
								.filter(Boolean)
								.join(' · ')}</span
						>
					</div>
					<Button
						variant="ghost"
						size="icon-sm"
						class="max-md:order-last"
						aria-label={m.pay_actions({ name: item.description })}
						title={m.delete()}
						onclick={() => form.items.splice(i, 1)}><TrashIcon /></Button
					>
					<Choice aria-label={m.st_line()} items={lineItems} bind:value={item.line} />
					<Input
						type="number"
						min="0.01"
						step="0.01"
						max={item.movement_cents / 100}
						required
						aria-label={m.st_imputed()}
						bind:value={item.euros}
					/>
					<span></span>
					{#if toCents(form.aside)}
						<Field.Field orientation="horizontal" class="md:col-span-3">
							<Checkbox id="fv-aside-{i}" bind:checked={item.set_aside} />
							<Field.FieldLabel for="fv-aside-{i}">{m.st_from_set_aside()}</Field.FieldLabel>
						</Field.Field>
					{/if}
				</div>
			{:else}
				<p class="text-sm text-muted-foreground">{m.st_no_expenses()}</p>
			{/each}
			<Field.Field>
				<Field.FieldLabel for="fv-add">{m.st_add_expense()}</Field.FieldLabel>
				<SearchChoice
					id="fv-add"
					items={available.map((e: Expense) => ({
						value: key(e),
						label: e.counterpart || e.description,
						hint: [date(e.day), e.counterpart ? e.description : null, money(e.movement_cents)]
							.filter(Boolean)
							.join(' · ')
					}))}
					bind:value={adding}
					onchange={add}
				/>
			</Field.Field>
		{:else}
			<p class="text-sm text-muted-foreground">{m.st_expenses_after_save()}</p>
		{/if}
	</FormSection>

	<FormSection title={m.st_report()} columns={1}>
		<Field.Field>
			<Field.FieldLabel for="fv-who">{m.st_presentation()}</Field.FieldLabel>
			<Textarea id="fv-who" rows={5} maxlength={10000} bind:value={form.presentation} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="fv-report">{m.st_activities_done()}</Field.FieldLabel>
			<Textarea id="fv-report" rows={8} maxlength={20000} bind:value={form.report} />
		</Field.Field>
	</FormSection>

	{#if s}
		<PageSection bare title={m.st_fr_lines()}>
			{@render model(m.st_model_a(), s.lines, s.total_cents)}
			<p class="text-right text-sm">
				{m.st_remaining()}
				<span class="ml-2 font-semibold tabular-nums">{money(s.remaining_cents)}</span>
			</p>
			{#if s.set_aside_cents}
				{@render model(m.st_model_b(), s.set_aside_lines, s.set_aside_total_cents)}
			{/if}
		</PageSection>
	{/if}
</FormPage>

<FormDialog
	bind:open={removing}
	destructive
	submitLabel={m.delete()}
	title={m.row_delete_title({ name: s ? m.st_five_year({ year: s.year }) : '' })}
	description={m.st_delete_five_hint()}
	onsubmit={remove}
/>
