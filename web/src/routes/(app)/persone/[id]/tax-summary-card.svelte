<script lang="ts">
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import { Skeleton } from '#lib/components/ui/skeleton/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** Detrazioni di chi paga, per anno: quanto dicono le ricevute non stornate, entro i tetti. */
	let { person }: { person: string } = $props();

	const now = new Date().getFullYear();
	let year = $state(now - 1);
	let rows = $state<Schemas['DeductionSummary'][] | null>(null);
	let error = $state<string | null>(null);
	// il PDF è un documento emesso dal modello «Riepilogo per il 730», con il QR della verifica
	let issued = $state<{ year: number; id: string } | null>(null);
	let issuing = $state(false);
	async function issue() {
		error = null;
		issuing = true;
		try {
			const { id } = await api<Schemas['Saved']>(`/persons/${person}/tax-summary/document`, {
				method: 'POST',
				body: { year } satisfies Schemas['TaxDocumentInput']
			});
			issued = { year, id };
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			issuing = false;
		}
	}

	type R = Schemas['DeductionSummary'];
	const columns: Column<R>[] = [
		{ label: m.tax_summary_col_beneficiary(), cell: beneficiaryCell, primary: true },
		{ label: m.tax_summary_col_rule(), cell: ruleCell },
		{ label: m.tax_summary_col_receipts(), cell: receiptsCell, from: 'lg' },
		{ label: m.prices_deductible(), cell: deductibleCell, right: true, end: true }
	];

	$effect(() => {
		const y = year;
		error = null;
		// cambiando anno, la risposta dell'anno di prima non scrive più
		let stale = false;
		api<Schemas['DeductionSummary'][]>(`/persons/${person}/tax-summary?year=${y}`)
			.then((r) => !stale && (rows = r))
			.catch((e) => !stale && (error = e instanceof ApiError ? e.message : m.error_internal()));
		return () => (stale = true);
	});
</script>

{#snippet beneficiaryCell(r: R)}<span class="font-medium">{r.beneficiary}</span>{/snippet}
{#snippet ruleCell(r: R)}
	{r.rule_name} · {r.legal_ref}
	{#if r.cap_cents && r.paid_cents > r.cap_cents}
		· {m.tax_summary_capped({ paid: money(r.paid_cents), cap: money(r.cap_cents) })}
	{/if}
{/snippet}
{#snippet receiptsCell(r: R)}{r.receipts.join(', ')}{/snippet}
{#snippet deductibleCell(r: R)}{money(r.deductible_cents)}{/snippet}

<PageSection bare title={m.tax_summary_title()}>
	{#snippet description()}{m.tax_summary_description()}{/snippet}
	<Field.Field class="w-40">
		<Field.FieldLabel for="tax-year">{m.tax_summary_year()}</Field.FieldLabel>
		<Choice
			id="tax-year"
			items={[now, now - 1, now - 2].map((y) => ({ value: String(y), label: String(y) }))}
			bind:value={() => String(year), (v) => (year = Number(v))}
		/>
	</Field.Field>
	{#if error}<ErrorAlert message={error} />{/if}
	{#if rows === null}
		{#if !error}<Skeleton class="h-16 w-full" />{/if}
	{:else}
		<DataTable
			{rows}
			key={(r) => `${r.rule}-${r.receipts.join()}`}
			name={(r) => r.beneficiary}
			label={m.tax_summary_title()}
			{columns}
			empty={{ title: m.tax_summary_empty() }}
		/>
		{#if rows.length > 0}
			<div class="flex flex-wrap gap-2">
				<Button size="sm" variant="outline" disabled={issuing} onclick={issue}>
					{#if issuing}<Spinner data-icon="inline-start" />{/if}
					{m.tax_summary_issue()}
				</Button>
				{#if issued?.year === year}
					<Button
						size="sm"
						variant="ghost"
						href={`/api/issued-documents/${issued.id}/pdf`}
						download
					>
						<FileDownIcon data-icon="inline-start" />
						{m.tax_summary_download()}
					</Button>
				{/if}
			</div>
		{/if}
	{/if}
</PageSection>
