<script lang="ts">
	import { untrack } from 'svelte';
	import FileTextIcon from '@lucide/svelte/icons/file-text';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** Fatture e preventivi intestati a una persona o a un'organizzazione: solo lo storico, si
	 * creano e si gestiscono in Contabilità. */
	let { party }: { party: string } = $props();

	type Doc = {
		id: string;
		kind: 'invoice' | 'estimate';
		number: string;
		issued_on: string;
		total_cents: number;
		status: string | null;
		pdf: string;
	};
	let docs = $state<Doc[]>([]);
	let error = $state<string | null>(null);

	const estimateStatus: Record<string, () => string> = {
		open: m.estimate_open,
		accepted: m.estimate_accepted,
		rejected: m.estimate_rejected,
		invoiced: m.estimate_invoiced
	};
	const date = (iso: string) => new Date(`${iso}T00:00`).toLocaleDateString(getLocale());

	async function load() {
		error = null;
		try {
			const [invoices, estimates] = await Promise.all([
				api<Schemas['Invoice'][]>(`/parties/${party}/invoices`),
				api<Schemas['Estimate'][]>(`/parties/${party}/estimates`)
			]);
			docs = [
				...invoices.map((i): Doc => ({
					id: i.id,
					kind: 'invoice',
					number: i.number,
					issued_on: i.issued_on,
					total_cents: i.total_cents,
					status: null,
					pdf: `/api/fiscal-documents/${i.id}/pdf`
				})),
				...estimates.map((e): Doc => ({
					id: e.id,
					kind: 'estimate',
					number: e.number,
					issued_on: e.issued_on,
					total_cents: e.total_cents,
					status: e.status,
					pdf: `/api/estimates/${e.id}/pdf`
				}))
			].sort((a, b) => b.issued_on.localeCompare(a.issued_on));
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	$effect(() => {
		void party;
		untrack(load);
	});
</script>

<section class="flex flex-col gap-2" aria-labelledby="docs-history-title">
	<h2 id="docs-history-title" class="text-lg font-semibold">{m.docs_history_title()}</h2>
	<p class="text-sm text-muted-foreground">{m.docs_history_description()}</p>
	{#if error}<ErrorAlert message={error} />{/if}
	{#if docs.length === 0}
		<p class="text-sm text-muted-foreground">{m.docs_history_empty()}</p>
	{:else}
		<div class="overflow-hidden rounded-xl border bg-card">
			<Table.Root>
				<Table.Header>
					<Table.Row>
						<Table.Head>{m.docs_history_kind()}</Table.Head>
						<Table.Head class="hidden sm:table-cell">{m.pay_col_date()}</Table.Head>
						<Table.Head class="text-right">{m.pay_col_amount()}</Table.Head>
						<Table.Head class="hidden sm:table-cell">{m.pay_col_status()}</Table.Head>
						<Table.Head class="w-10"><span class="sr-only">PDF</span></Table.Head>
					</Table.Row>
				</Table.Header>
				<Table.Body>
					{#each docs as d (d.id)}
						<Table.Row>
							<Table.Cell class="whitespace-normal">
								<span class="font-medium">
									{d.kind === 'invoice' ? m.docs_history_invoice() : m.docs_history_estimate()}
									{d.number}
								</span>
								<span class="block text-xs text-muted-foreground sm:hidden"
									>{date(d.issued_on)}</span
								>
							</Table.Cell>
							<Table.Cell class="hidden tabular-nums sm:table-cell">{date(d.issued_on)}</Table.Cell>
							<Table.Cell class="text-right tabular-nums">{money(d.total_cents)}</Table.Cell>
							<Table.Cell class="hidden sm:table-cell">
								<Badge variant="outline">
									{d.status ? (estimateStatus[d.status]?.() ?? d.status) : m.docs_history_issued()}
								</Badge>
							</Table.Cell>
							<Table.Cell>
								<Button
									variant="ghost"
									size="icon-sm"
									href={d.pdf}
									target="_blank"
									aria-label={m.docs_history_open_pdf({ number: d.number })}
								>
									<FileTextIcon />
								</Button>
							</Table.Cell>
						</Table.Row>
					{/each}
				</Table.Body>
			</Table.Root>
		</div>
	{/if}
</section>
