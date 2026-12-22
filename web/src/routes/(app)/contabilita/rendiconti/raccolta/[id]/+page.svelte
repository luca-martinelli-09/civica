<script lang="ts">
	import { resolve } from '$app/paths';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money, toCents } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	/** Il rendiconto di una raccolta pubblica occasionale: cifre dalla prima nota, testi a mano. */
	let { data }: PageProps = $props();

	type Movement = Schemas['FundraisingMovement'];
	type Line = Schemas['FundLine'];
	const s = $derived(data.statement);
	const key = (mv: { source: string; source_id: string }) => `${mv.source}:${mv.source_id}`;
	// svelte-ignore state_referenced_locally
	let form = $state({
		occasion: s.occasion,
		event: s.event_name,
		from: s.from ?? '',
		to: s.to ?? '',
		inKind: s.in_kind_cents / 100,
		report: s.report,
		purpose: s.purpose,
		lines: Object.fromEntries(s.movements.map((mv) => [key(mv), mv.line]))
	});
	// le voci restano quelle proposte finché non si cambiano
	const save = () =>
		api(data.path, {
			method: 'PUT',
			body: {
				occasion: form.occasion,
				event_name: form.event,
				from: form.from || null,
				to: form.to || null,
				in_kind_cents: toCents(form.inKind),
				report: form.report,
				purpose: form.purpose,
				items: s.movements
					.filter((mv) => !mv.proposed || form.lines[key(mv)] !== mv.line)
					.map((mv) => ({
						source: mv.source,
						source_id: mv.source_id,
						line: form.lines[key(mv)]
					}))
			} satisfies Schemas['FundraisingInput']
		});
	const choices = (mv: Movement) =>
		s.lines
			.filter((l) => l.code[0] === mv.line[0] && l.code !== 'a2')
			.map((l) => ({ value: l.code, label: l.label }));
	const side = (prefix: string) => s.lines.filter((l) => l.code[0] === prefix);
</script>

{#snippet day(mv: Movement)}{date(mv.day)}{/snippet}
{#snippet what(mv: Movement)}
	<span class="font-medium">{mv.counterpart || mv.description}</span>
	{#if mv.counterpart && mv.description}<span class="block text-xs text-muted-foreground"
			>{mv.description}</span
		>{/if}
{/snippet}
{#snippet line(mv: Movement)}
	<Choice size="sm" aria-label={m.st_line()} items={choices(mv)} bind:value={form.lines[key(mv)]} />
{/snippet}
{#snippet amount(mv: Movement)}{money(mv.amount_cents)}{/snippet}
{#snippet label(l: Line)}{l.label}{/snippet}
{#snippet cents(l: Line)}{money(l.cents)}{/snippet}
{#snippet side_(title: string, rows: Line[], total: number)}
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

<svelte:head><title>{s.name} · {data.site.name}</title></svelte:head>

<FormPage
	title={s.name}
	crumbs={[{ label: m.nav_statements(), href: resolve('/(app)/contabilita/rendiconti') }]}
	value={form}
	onsubmit={save}
>
	{#snippet header()}
		<Button variant="outline" href="/api{data.path}?format=xlsx" download>{m.st_excel()}</Button>
		<Button variant="outline" href="/api{data.path}?format=pdf" download>
			<FileDownIcon data-icon="inline-start" />{m.st_pdf()}
		</Button>
	{/snippet}
	<FormSection title={m.st_fr_data()}>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="fr-occasion">{m.st_occasion()}</Field.FieldLabel>
			<Input id="fr-occasion" maxlength={1000} bind:value={form.occasion} />
		</Field.Field>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="fr-event">{m.st_event_name()}</Field.FieldLabel>
			<Input id="fr-event" maxlength={200} bind:value={form.event} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="fr-from">{m.st_from()}</Field.FieldLabel>
			<DatePicker id="fr-from" bind:value={form.from} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="fr-to">{m.st_to()}</Field.FieldLabel>
			<DatePicker id="fr-to" min={form.from} bind:value={form.to} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="fr-kind">{m.st_in_kind()}</Field.FieldLabel>
			<Input id="fr-kind" type="number" min="0" step="0.01" bind:value={form.inKind} />
		</Field.Field>
	</FormSection>

	<PageSection bare title={m.st_fr_movements()} count={s.movements.length}>
		<DataTable
			rows={s.movements.toSorted((a, b) => b.day.localeCompare(a.day))}
			{key}
			label={m.st_fr_movements()}
			columns={[
				{ label: m.ledger_date(), cell: day },
				{ label: m.money_col_subject(), cell: what, primary: true },
				{ label: m.st_line(), cell: line },
				{ label: m.ledger_amount(), cell: amount, right: true, end: true }
			] satisfies Column<Movement>[]}
			empty={{ title: m.st_fr_no_movements() }}
		/>
	</PageSection>

	<FormSection title={m.st_report()} description={m.st_fr_report_hint()} columns={1}>
		<Field.Field>
			<Field.FieldLabel for="fr-report">{m.st_report()}</Field.FieldLabel>
			<Textarea id="fr-report" rows={8} maxlength={20000} bind:value={form.report} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="fr-purpose">{m.st_purpose()}</Field.FieldLabel>
			<Textarea id="fr-purpose" rows={3} maxlength={4000} bind:value={form.purpose} />
		</Field.Field>
	</FormSection>

	<PageSection bare title={m.st_fr_lines()}>
		{@render side_(m.st_incoming(), side('a'), s.in_cents)}
		{@render side_(m.st_outgoing(), side('b'), s.out_cents)}
		<p class="text-right text-sm">
			{m.st_fr_result()}
			<span class="ml-2 font-semibold tabular-nums">{money(s.result_cents)}</span>
		</p>
	</PageSection>
</FormPage>
