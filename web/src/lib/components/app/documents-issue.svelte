<script lang="ts">
	import { api, errorText, translateErrorCode, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DocumentsPdf from '#lib/components/app/documents-pdf.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * L'emissione in blocco nella barra della selezione: prima l'anteprima (quanti, che numeri, chi si
	 * salta e perché), poi la conferma, e alla fine i documenti emessi in un solo PDF.
	 */
	let {
		kind,
		ids,
		label,
		onissued
	}: {
		kind: Schemas['IssuanceKind'];
		ids: string[];
		label: string;
		/** Alla chiusura, se qualcosa è stato emesso. */
		onissued?: () => void;
	} = $props();

	const now = new Date().getFullYear();
	let open = $state(false);
	let year = $state(now - 1);
	let outcome = $state<Schemas['IssuanceOutcome'] | null>(null);
	let error = $state<string | null>(null);
	let busy = $state(false);
	let done = $state(false);
	// cambiando anno o chiudendo, l'anteprima di prima non scrive più
	let run = 0;

	async function send(preview: boolean) {
		const mine = ++run;
		busy = true;
		error = null;
		if (preview) outcome = null;
		try {
			const result = await api<Schemas['IssuanceOutcome']>('/document-issuances', {
				method: 'POST',
				body: { kind, ids, year, preview } satisfies Schemas['DocumentIssuanceInput']
			});
			if (mine !== run) return;
			outcome = result;
			done = !preview;
		} catch (e) {
			if (mine === run) error = errorText(e);
		} finally {
			if (mine === run) busy = false;
		}
	}
	function start() {
		open = true;
		done = false;
		void send(true);
	}
	function close() {
		// mentre si emette la finestra resta: l'esito va visto
		if (busy && outcome) return;
		open = false;
		run++;
		if (done && outcome?.issued.length) onissued?.();
	}

	const numbers = $derived(outcome?.issued.flatMap((i) => i.number ?? []) ?? []);
	const reasons = $derived(
		Object.entries(
			Object.groupBy(outcome?.skipped ?? [], (s) =>
				s.detail
					? `${translateErrorCode(s.reason).replace(/\.$/, '')}: ${s.detail}`
					: translateErrorCode(s.reason)
			)
		).map(([reason, rows]) => ({ reason, count: rows!.length }))
	);
</script>

<Button size="sm" variant="outline" disabled={ids.length === 0} onclick={start}>{label}</Button>

<Dialog.Root bind:open={() => open, (o) => !o && close()}>
	<Dialog.Content class="max-h-[90svh] overflow-y-auto sm:max-w-lg">
		<Dialog.Header>
			<Dialog.Title>{label}</Dialog.Title>
			<Dialog.Description>
				{{
					receipt: m.issuance_hint,
					invoice: m.invoice_issue_hint,
					tax_summary: m.issuance_tax_hint
				}[kind]()}
			</Dialog.Description>
		</Dialog.Header>
		{#if kind === 'tax_summary' && !done}
			<Field.Field class="w-40">
				<Field.FieldLabel for="issuance-year">{m.tax_summary_year()}</Field.FieldLabel>
				<Choice
					id="issuance-year"
					items={[now, now - 1, now - 2].map((y) => ({ value: String(y), label: String(y) }))}
					bind:value={
						() => String(year),
						(v) => {
							year = Number(v);
							void send(true);
						}
					}
				/>
			</Field.Field>
		{/if}
		{#if error}<ErrorAlert message={error} />{/if}
		{#if outcome}
			<div class="flex flex-col gap-3 text-sm" role="status">
				<p class="font-medium">
					{done
						? m.issuance_done({ count: outcome.issued.length })
						: m.issuance_todo({ count: outcome.issued.length })}
				</p>
				{#if numbers.length}
					<p class="max-h-24 overflow-y-auto text-muted-foreground tabular-nums">
						{m.issuance_numbers({ list: numbers.join(', ') })}
					</p>
				{/if}
				{#if reasons.length}
					<div class="flex flex-col gap-1">
						<p>{m.bundle_skipped({ count: outcome.skipped.length })}</p>
						<ul class="list-disc pl-5 text-muted-foreground">
							{#each reasons as r (r.reason)}<li>{r.reason} ({r.count})</li>{/each}
						</ul>
					</div>
				{/if}
			</div>
		{:else if busy}
			<p class="flex items-center gap-2 text-sm"><Spinner />{m.issuance_checking()}</p>
		{/if}
		<Dialog.Footer>
			<Button variant="ghost" disabled={busy && !!outcome} onclick={close}>{m.close()}</Button>
			{#if done && outcome?.issued.length}
				<DocumentsPdf items={outcome.issued.map((i) => i.document)} />
			{:else if !done}
				<Button disabled={busy || !outcome?.issued.length} onclick={() => send(false)}>
					{#if busy && outcome}<Spinner data-icon="inline-start" />{/if}
					{m.issuance_confirm({ count: outcome?.issued.length ?? 0 })}
				</Button>
			{/if}
		</Dialog.Footer>
	</Dialog.Content>
</Dialog.Root>
