<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import Building2Icon from '@lucide/svelte/icons/building-2';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import { api, type Schemas } from '#lib/api.js';
	import StatementMovements from '#lib/components/accounting/statement-movements.svelte';
	import TagDialog from '#lib/components/accounting/tag-dialog.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import DescList from '#lib/components/app/desc-list.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import type { FilterField } from '#lib/filters.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money, toCents } from '#lib/revenue.js';
	import { lineName, sectionLabel } from '#lib/statements.js';
	import type { PageProps } from './$types';

	/** Il rendiconto per cassa (modello D) di un esercizio, col precedente a confronto. */
	let { data }: PageProps = $props();

	const s = $derived(data.statement);
	type Line = { code: string; label: string; amounts: Schemas['Amounts']; href?: string };
	type Tag = Schemas['Tag'];
	const back = resolve('/(app)/contabilita/rendiconti');
	const lineHref = (l: Line) =>
		`${resolve('/(app)/contabilita/rendiconti/cassa/[voce]', { voce: l.code })}?entita=${data.entity}&anno=${s.year}`;

	const filterFields = $derived<FilterField[]>([
		...(data.entities.length > 1
			? [
					{
						key: 'entita',
						label: m.ms_entity(),
						icon: Building2Icon,
						kind: 'select' as const,
						fixed: true,
						default: [data.entity],
						options: data.entities.map((e) => ({ value: e.id, label: e.name }))
					}
				]
			: []),
		{
			key: 'anno',
			label: m.st_year(),
			icon: CalendarIcon,
			kind: 'select',
			fixed: true,
			default: [String(s.year)],
			options: data.years.map((y) => ({ value: String(y), label: String(y) }))
		}
	]);

	const summary = $derived<Line[]>(
		(
			[
				[m.st_total_out(), s.outgoing_total],
				[m.st_total_in(), s.incoming_total],
				[m.st_before_taxes(), s.result_before_taxes],
				[m.st_taxes(), s.taxes, 'out.T1'],
				[m.st_before_investments(), s.result_before_investments],
				[m.st_investment_taxes(), s.investment_taxes, 'out.T2'],
				[m.st_investment_result(), s.investment_result],
				[m.st_overall(), s.result]
			] as [string, Schemas['Amounts'], string?][]
		).map(([label, amounts, code]) => ({ label, amounts, code: code ?? '' }))
	);
	const balances = $derived<Line[]>([
		{ code: '', label: m.st_cash_balance(), amounts: s.cash },
		{ code: '', label: m.st_bank_balance(), amounts: s.bank }
	]);

	let notesOpen = $state(false);
	let notes = $state({ costs: 0, otherCosts: 0, income: 0, otherIncome: 0, note: '' });
	function editNotes() {
		const n = s.notes;
		notes = {
			costs: (n.figurative_costs_general_cents ?? 0) / 100,
			otherCosts: (n.figurative_costs_other_cents ?? 0) / 100,
			income: (n.figurative_income_general_cents ?? 0) / 100,
			otherIncome: (n.figurative_income_other_cents ?? 0) / 100,
			note: n.secondary_note ?? ''
		};
		notesOpen = true;
	}
	const saveNotes = () =>
		api(data.path, {
			method: 'PUT',
			body: {
				figurative_costs_general_cents: toCents(notes.costs),
				figurative_costs_other_cents: toCents(notes.otherCosts),
				figurative_income_general_cents: toCents(notes.income),
				figurative_income_other_cents: toCents(notes.otherIncome),
				secondary_note: notes.note
			} satisfies Schemas['CashStatementNotes']
		});

	let tagOpen = $state(false);
	let tag = $state<Tag | null>(null);
	const tagLine = (t: Tag) => {
		const l = data.lines.find((l) => l.code === t.report_line);
		return l ? lineName(l) : (t.report_line ?? '');
	};
	const figures = $derived([
		['costs', m.st_fig_costs_general()],
		['income', m.st_fig_income_general()],
		['otherCosts', m.st_fig_costs_other()],
		['otherIncome', m.st_fig_income_other()]
	] as const);
</script>

{#snippet labelCell(l: Line)}
	{#if l.code}
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
		<a class="underline-offset-4 hover:underline" href={lineHref(l)}>{l.label}</a>
	{:else}<span class="font-medium">{l.label}</span>{/if}
{/snippet}
{#snippet now(l: Line)}{money(l.amounts.cents)}{/snippet}
{#snippet before(l: Line)}<span class="text-muted-foreground"
		>{money(l.amounts.previous_cents)}</span
	>{/snippet}

{#snippet amounts(title: string, rows: Line[], total?: Schemas['Amounts'])}
	<div class="flex min-w-0 flex-col gap-2">
		<!-- a schede, sul telefono, manca l'intestazione che dice uscite o entrate -->
		<h3 class="text-sm font-medium text-muted-foreground md:hidden">{title}</h3>
		<DataTable
			{rows}
			key={(l) => l.code || l.label}
			label={title}
			muted={(l) => !!l.code && !l.amounts.cents && !l.amounts.previous_cents}
			showTotals={!!total}
			columns={[
				{ label: title, cell: labelCell, primary: true, total: total ? m.st_total() : undefined },
				{
					label: s.year_label,
					cell: now,
					right: true,
					end: true,
					total: total && money(total.cents)
				},
				{
					label: s.previous_label,
					cell: before,
					right: true,
					total: total && money(total.previous_cents)
				}
			] satisfies Column<Line>[]}
		/>
	</div>
{/snippet}

{#snippet section(x: Schemas['StatementSection'])}
	<PageSection bare title={sectionLabel[x.code]?.() ?? x.title}>
		<div class="grid items-start gap-4 xl:grid-cols-2">
			{@render amounts(m.st_outgoing(), x.outgoing, x.outgoing_total)}
			{@render amounts(m.st_incoming(), x.incoming, x.incoming_total)}
		</div>
		<p class="text-right text-sm">
			{m.st_result()}
			<span class="ml-2 font-semibold tabular-nums">{money(x.result.cents)}</span>
			<span class="ml-2 text-muted-foreground tabular-nums">{money(x.result.previous_cents)}</span>
		</p>
	</PageSection>
{/snippet}

{#snippet tagName(t: Tag)}<span class="font-medium">{t.name}</span>{/snippet}
{#snippet tagLineCell(t: Tag)}
	{#if t.report_line}{tagLine(t)}{:else}<span class="text-muted-foreground">{m.st_no_line()}</span
		>{/if}
{/snippet}
{#snippet tagMenu(t: Tag)}
	<RowMenu
		name={t.name}
		actions={[{ label: m.edit(), onselect: () => ((tag = t), (tagOpen = true)) }]}
		remove={{ run: () => api(`/tags/${t.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}

<svelte:head><title>{m.st_cash_year({ year: s.year_label })} · {data.site.name}</title></svelte:head
>

<PageHeader
	title={m.st_cash_year({ year: s.year_label })}
	crumbs={[{ label: m.nav_statements(), href: back }]}
>
	<Button variant="outline" href="/api{data.path}?format=xlsx" download>{m.st_excel()}</Button>
	<Button href="/api{data.path}?format=pdf" download>
		<FileDownIcon data-icon="inline-start" />{m.st_pdf()}
	</Button>
</PageHeader>

<FilterBar fields={filterFields} search={false} />

{#if s.difference_cents}
	<Alert.Root>
		<Alert.Description>{m.st_difference({ amount: money(s.difference_cents) })}</Alert.Description>
	</Alert.Root>
{/if}

{#if data.missing.length || page.url.searchParams.has('pagina')}
	<PageSection bare title={m.st_to_classify()} count={s.unclassified_count}>
		{#snippet description()}{m.st_to_classify_hint()}{/snippet}
		<StatementMovements
			movements={data.missing}
			lines={data.lines}
			tags={data.tags}
			label={m.st_to_classify()}
			empty={m.st_all_classified()}
		/>
	</PageSection>
{/if}

{#each s.sections as x (x.code)}{@render section(x)}{/each}
{@render section(s.investments)}

<PageSection bare title={m.st_summary()}>
	{@render amounts(m.st_summary(), summary)}
</PageSection>
<PageSection bare title={m.st_cash_bank()}>
	{@render amounts(m.st_cash_bank(), balances)}
</PageSection>

<PageSection title={m.st_notes()}>
	{#snippet description()}{m.st_notes_hint()}{/snippet}
	{#snippet action()}<Button size="sm" variant="outline" onclick={editNotes}>{m.edit()}</Button
		>{/snippet}
	<DescList
		items={[
			{
				label: m.st_fig_costs_general(),
				value: money(s.notes.figurative_costs_general_cents ?? 0)
			},
			{ label: m.st_fig_costs_other(), value: money(s.notes.figurative_costs_other_cents ?? 0) },
			{
				label: m.st_fig_income_general(),
				value: money(s.notes.figurative_income_general_cents ?? 0)
			},
			{ label: m.st_fig_income_other(), value: money(s.notes.figurative_income_other_cents ?? 0) },
			{ label: m.st_secondary_note(), value: s.notes.secondary_note }
		]}
	/>
</PageSection>

<PageSection bare title={m.st_tag_lines()}>
	{#snippet description()}{m.st_tag_lines_hint()}{/snippet}
	{#snippet action()}
		<Button size="sm" variant="outline" onclick={() => ((tag = null), (tagOpen = true))}
			>{m.ledger_new_tag()}</Button
		>
	{/snippet}
	<DataTable
		rows={data.tags}
		key={(t) => t.id}
		label={m.st_tag_lines()}
		menu={tagMenu}
		columns={[
			{ label: m.ledger_tag(), cell: tagName, primary: true },
			{ label: m.st_line(), cell: tagLineCell }
		] satisfies Column<Tag>[]}
		empty={{ title: m.ledger_no_tag() }}
	/>
</PageSection>

<TagDialog bind:open={tagOpen} editing={tag} />

<FormDialog
	bind:open={notesOpen}
	title={m.st_notes()}
	description={m.st_notes_hint()}
	onsubmit={saveNotes}
>
	<div class="grid gap-4 sm:grid-cols-2">
		{#each figures as [field, label] (field)}
			<Field.Field>
				<Field.FieldLabel for="fig-{field}">{label} (€)</Field.FieldLabel>
				<Input id="fig-{field}" type="number" min="0" step="0.01" bind:value={notes[field]} />
			</Field.Field>
		{/each}
		<Field.Field class="sm:col-span-2">
			<Field.FieldLabel for="fig-note">{m.st_secondary_note()}</Field.FieldLabel>
			<Textarea id="fig-note" rows={4} maxlength={4000} bind:value={notes.note} />
			<Field.FieldDescription>{m.st_secondary_note_hint()}</Field.FieldDescription>
		</Field.Field>
	</div>
</FormDialog>
