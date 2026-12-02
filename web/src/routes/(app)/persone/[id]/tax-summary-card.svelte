<script lang="ts">
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Card from '#lib/components/ui/card/index.js';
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

	$effect(() => {
		const y = year;
		error = null;
		api<Schemas['DeductionSummary'][]>(`/persons/${person}/tax-summary?year=${y}`)
			.then((r) => (rows = r))
			.catch((e) => (error = e instanceof ApiError ? e.message : m.error_internal()));
	});
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.tax_summary_title()}</h2></Card.Title>
		<Card.Description>{m.tax_summary_description()}</Card.Description>
	</Card.Header>
	<Card.Content class="flex flex-col gap-3">
		<Field.Field class="w-40">
			<Field.FieldLabel for="tax-year">{m.tax_summary_year()}</Field.FieldLabel>
			<Choice
				id="tax-year"
				items={[now, now - 1, now - 2].map((y) => ({ value: String(y), label: String(y) }))}
				bind:value={() => String(year), (v) => (year = Number(v))}
			/>
		</Field.Field>
		{#if error}<ErrorAlert message={error} />{/if}
		{#if rows && rows.length === 0}
			<p class="text-sm text-muted-foreground">{m.tax_summary_empty()}</p>
		{:else if rows}
			<ul class="flex flex-col gap-3 text-sm">
				{#each rows as r (`${r.rule}-${r.receipts.join()}`)}
					<li class="flex flex-col gap-0.5">
						<div class="flex justify-between gap-2">
							<span class="font-medium">{r.beneficiary}</span>
							<span class="tabular-nums">{money(r.deductible_cents)}</span>
						</div>
						<span class="text-xs text-muted-foreground">
							{r.rule_name} · {r.legal_ref}
							{#if r.cap_cents && r.paid_cents > r.cap_cents}
								· {m.tax_summary_capped({ paid: money(r.paid_cents), cap: money(r.cap_cents) })}
							{/if}
						</span>
						<span class="text-xs text-muted-foreground">
							{m.tax_summary_receipts({ list: r.receipts.join(', ') })}
						</span>
					</li>
				{/each}
			</ul>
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
	</Card.Content>
</Card.Root>
