<script lang="ts">
	import { onMount } from 'svelte';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import { Skeleton } from '#lib/components/ui/skeleton/index.js';
	import { number } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** Righe e documenti collegati di una fattura, nota di credito, bozza o preventivo: si caricano
	 * quando la riga dell'elenco si apre. */
	let { kind, id }: { kind: 'fiscal_document' | 'invoice_draft' | 'estimate'; id: string } =
		$props();

	let doc = $state<Schemas['BillingDocumentLines'] | null>(null);
	let error = $state<string | null>(null);
	onMount(async () => {
		try {
			doc = await api<Schemas['BillingDocumentLines']>(`/billing-documents/${kind}/${id}/lines`);
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	});

	const refName: Record<string, () => string> = {
		invoice: m.docs_history_invoice,
		credit_note: m.invoice_credit_note,
		estimate: m.docs_history_estimate
	};
	const pdf = (r: Schemas['DocumentRef']) =>
		r.kind === 'estimate' ? `/api/estimates/${r.id}/pdf` : `/api/fiscal-documents/${r.id}/pdf`;
</script>

{#if error}
	<ErrorAlert message={error} />
{:else if doc === null}
	<Skeleton class="h-16 w-full" />
{:else}
	<div class="flex flex-col gap-2">
		<Table.Root class="text-sm">
			<Table.Header>
				<Table.Row>
					<Table.Head>{m.invoice_description()}</Table.Head>
					<Table.Head class="hidden text-right sm:table-cell">{m.invoice_quantity()}</Table.Head>
					<Table.Head class="hidden text-right sm:table-cell">{m.doc_lines_unit()}</Table.Head>
					<Table.Head class="hidden sm:table-cell">{m.invoice_vat()}</Table.Head>
					<Table.Head class="text-right">{m.pay_col_amount()}</Table.Head>
				</Table.Row>
			</Table.Header>
			<Table.Body>
				{#each doc.lines as l, i (i)}
					<Table.Row>
						<Table.Cell class="whitespace-normal"
							>{l.description}
							<!-- sul telefono quantità, prezzo e IVA stanno sotto la descrizione -->
							<span class="block text-xs text-muted-foreground tabular-nums sm:hidden"
								>{number(l.quantity ?? 1)} × {money(l.unit_cents)} · {l.vat_nature ??
									`${number(l.vat_rate)}%`}</span
							></Table.Cell
						>
						<Table.Cell class="hidden text-right tabular-nums sm:table-cell"
							>{number(l.quantity ?? 1)}</Table.Cell
						>
						<Table.Cell class="hidden text-right tabular-nums sm:table-cell"
							>{money(l.unit_cents)}</Table.Cell
						>
						<Table.Cell class="hidden sm:table-cell"
							>{l.vat_nature ?? `${number(l.vat_rate)}%`}</Table.Cell
						>
						<Table.Cell class="text-right tabular-nums"
							>{money((l.quantity ?? 1) * l.unit_cents)}</Table.Cell
						>
					</Table.Row>
				{/each}
			</Table.Body>
		</Table.Root>
		{#if doc.references.length}
			<p class="text-sm text-muted-foreground">
				{m.doc_lines_refs()}:
				{#each doc.references as r, i (r.id)}
					{#if i},
					{/if}<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- il PDF è dell'API, non una pagina -->
					<a class="underline underline-offset-4" href={pdf(r)} target="_blank" rel="noopener"
						>{refName[r.kind]?.() ?? r.kind} {r.number}</a
					>
				{/each}
			</p>
		{/if}
	</div>
{/if}
