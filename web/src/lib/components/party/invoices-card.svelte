<script lang="ts">
	import { untrack } from 'svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Separator } from '#lib/components/ui/separator/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** Fatture elettroniche e preventivi a un soggetto (persona o organizzazione): elenchi, esito
	 * dello SdI, un nuovo documento; il preventivo accettato diventa fattura. */
	let {
		party,
		entities: given
	}: {
		/** L'id del soggetto: lo stesso della persona o dell'organizzazione. */
		party: string;
		/** Le entità che emettono; senza, si leggono qui. */
		entities?: { id: string; name: string }[];
	} = $props();
	let loaded = $state<{ id: string; name: string }[]>([]);
	const entities = $derived(given ?? loaded);

	type Line = { description: string; quantity: number; euros: number | null; vat: string };
	const newLine = (): Line => ({ description: '', quantity: 1, euros: null, vat: '22' });
	// aliquote, oppure a zero la natura dell'operazione
	const vats = [
		['22', '22%'],
		['10', '10%'],
		['5', '5%'],
		['4', '4%'],
		['N4', m.invoice_vat_n4()],
		['N2.2', m.invoice_vat_n2()],
		['N1', m.invoice_vat_n1()]
	] as const;

	let invoices = $state<Schemas['Invoice'][]>([]);
	let estimates = $state<Schemas['Estimate'][]>([]);
	let entity = $state('');
	let lines = $state<Line[]>([newLine()]);
	/** Cosa si emette col modulo; `editing` è il preventivo aperto in modifica. */
	let kind = $state<'invoice' | 'estimate'>('invoice');
	let editing = $state<string | null>(null);
	let validUntil = $state('');
	let notes = $state('');
	const estimateStatus: Record<string, () => string> = {
		open: m.estimate_open,
		accepted: m.estimate_accepted,
		rejected: m.estimate_rejected,
		invoiced: m.estimate_invoiced
	};
	let error = $state<string | null>(null);
	let busy = $state(false);
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
	const failed = (e: unknown) =>
		e instanceof ApiError ? [e.message, e.detail].filter(Boolean).join(' · ') : m.error_internal();

	async function load() {
		if (!given)
			loaded = (await api<Schemas['Branding'][]>('/branding')).map((e) => ({
				id: e.legal_entity_id,
				name: e.name
			}));
		[invoices, estimates] = await Promise.all([
			api<Schemas['Invoice'][]>(`/parties/${party}/invoices`),
			api<Schemas['Estimate'][]>(`/parties/${party}/estimates`)
		]);
	}
	function reset() {
		lines = [newLine()];
		editing = null;
		validUntil = '';
		notes = '';
	}
	const toLines = () =>
		lines.map((l) => ({
			description: l.description,
			quantity: l.quantity,
			unit_cents: Math.round((l.euros ?? 0) * 100),
			vat_rate: l.vat.startsWith('N') ? 0 : Number(l.vat),
			vat_nature: l.vat.startsWith('N') ? l.vat : null
		}));
	function edit(e: Schemas['Estimate']) {
		kind = 'estimate';
		editing = e.id;
		entity = e.legal_entity_id;
		validUntil = e.valid_until ?? '';
		notes = e.notes ?? '';
		lines = e.lines.map((l) => ({
			description: l.description,
			quantity: l.quantity ?? 1,
			euros: l.unit_cents / 100,
			vat: l.vat_nature ?? String(l.vat_rate)
		}));
	}
	async function act(path: string, body?: Schemas['EstimateStatus']) {
		error = null;
		try {
			await api(path, { method: 'POST', body });
			await load();
		} catch (e) {
			error = failed(e);
		}
	}

	// l'entità predefinita appena le entità sono note
	$effect(() => {
		if (!entities.some((e) => e.id === entity)) entity = entities[0]?.id ?? '';
	});
	$effect(() => {
		void party;
		untrack(() => reset());
		kind = 'invoice';
		error = null;
		untrack(() => load()).catch((e) => (error = failed(e)));
	});

	async function issue(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		try {
			if (kind === 'invoice') {
				await api('/invoices', {
					method: 'POST',
					body: {
						legal_entity_id: entity,
						party_id: party,
						lines: toLines()
					} satisfies Schemas['InvoiceInput']
				});
			} else {
				await api(editing ? `/estimates/${editing}` : '/estimates', {
					method: editing ? 'PUT' : 'POST',
					body: {
						legal_entity_id: entity,
						party_id: party,
						lines: toLines(),
						valid_until: validUntil || null,
						notes: notes || null
					} satisfies Schemas['EstimateInput']
				});
			}
			reset();
			await load();
		} catch (e) {
			error = failed(e);
		} finally {
			busy = false;
		}
	}
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.orgs_invoices()}</h2></Card.Title>
		<Card.Description>{m.invoices_description()}</Card.Description>
	</Card.Header>
	<Card.Content>
		<div class="flex flex-col gap-4">
			{#if invoices.length === 0}
				<p class="text-sm text-muted-foreground">{m.invoices_empty()}</p>
			{:else}
				<ul class="flex flex-col divide-y rounded-md border text-sm">
					{#each invoices as i (i.id)}
						<li class="flex flex-wrap items-center gap-2 px-3 py-2">
							<span class="flex-1">
								{i.number} · {date(i.issued_on)}
								<span class="tabular-nums">· {money(i.total_cents)}</span>
							</span>
							<Button variant="ghost" size="sm" href="/api/invoices/{i.id}/xml" download>
								<FileDownIcon data-icon="inline-start" />
								XML
							</Button>
						</li>
					{/each}
				</ul>
			{/if}

			<h3 class="font-medium">{m.estimates_title()}</h3>
			{#if estimates.length === 0}
				<p class="text-sm text-muted-foreground">{m.estimates_empty()}</p>
			{:else}
				<ul class="flex flex-col divide-y rounded-md border text-sm">
					{#each estimates as e (e.id)}
						<li class="flex flex-wrap items-center gap-2 px-3 py-2">
							<span class="flex-1">
								{e.number} · {date(e.issued_on)}
								<span class="tabular-nums">· {money(e.total_cents)}</span>
								{#if e.invoice_number}
									<span class="text-muted-foreground"
										>· {m.estimate_became({ number: e.invoice_number })}</span
									>
								{/if}
							</span>
							<Badge variant={e.status === 'rejected' ? 'destructive' : 'outline'}>
								{estimateStatus[e.status]?.() ?? e.status}
							</Badge>
							<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- file dell'API -->
							<Button variant="ghost" size="sm" href="/api/estimates/{e.id}/pdf" target="_blank">
								<FileDownIcon data-icon="inline-start" />
								PDF
							</Button>
							{#if e.status === 'open'}
								<Button variant="ghost" size="sm" onclick={() => edit(e)}
									>{m.estimate_edit()}</Button
								>
								<Button
									variant="ghost"
									size="sm"
									onclick={() => act(`/estimates/${e.id}/status`, { status: 'accepted' })}
								>
									{m.estimate_accept()}
								</Button>
								<Button
									variant="ghost"
									size="sm"
									onclick={() => act(`/estimates/${e.id}/status`, { status: 'rejected' })}
								>
									{m.estimate_reject()}
								</Button>
							{:else if e.status === 'rejected'}
								<Button
									variant="ghost"
									size="sm"
									onclick={() => act(`/estimates/${e.id}/status`, { status: 'open' })}
								>
									{m.estimate_reopen()}
								</Button>
							{/if}
							{#if e.status === 'open' || e.status === 'accepted'}
								<Button
									variant="outline"
									size="sm"
									onclick={() => act(`/estimates/${e.id}/invoice`)}
								>
									{m.estimate_to_invoice()}
								</Button>
							{/if}
						</li>
					{/each}
				</ul>
			{/if}

			<Separator />
			<form class="flex flex-col gap-4" onsubmit={issue}>
				<div class="flex flex-wrap items-center justify-between gap-2">
					<h3 class="font-medium">
						{editing
							? m.estimate_editing()
							: kind === 'invoice'
								? m.invoice_new()
								: m.estimate_new()}
					</h3>
					{#if !editing}
						<Choice
							class="w-44"
							size="sm"
							aria-label={m.estimate_kind()}
							items={[
								{ value: 'invoice', label: m.estimate_kind_invoice() },
								{ value: 'estimate', label: m.estimate_kind_estimate() }
							]}
							bind:value={() => kind, (v) => (kind = v === 'estimate' ? 'estimate' : 'invoice')}
						/>
					{/if}
				</div>
				{#if entities.length > 1}
					<Field.Field>
						<Field.FieldLabel for="invoice-entity">{m.ms_entity()}</Field.FieldLabel>
						<Choice
							id="invoice-entity"
							items={entities.map((e) => ({ value: e.id, label: e.name }))}
							bind:value={entity}
						/>
					</Field.Field>
				{/if}
				{#each lines as line, n (n)}
					<div class="grid grid-cols-[1fr_auto] gap-2">
						<Input
							aria-label={m.invoice_description()}
							placeholder={m.invoice_description()}
							required
							bind:value={line.description}
						/>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.invoice_remove_line()}
							disabled={lines.length === 1}
							onclick={() => lines.splice(n, 1)}
						>
							<XIcon />
						</Button>
						<div class="col-span-2 grid grid-cols-3 gap-2">
							<Input
								type="number"
								min="1"
								aria-label={m.invoice_quantity()}
								required
								bind:value={line.quantity}
							/>
							<Input
								type="number"
								min="0.01"
								step="0.01"
								aria-label={m.invoice_price()}
								placeholder={m.invoice_price()}
								required
								bind:value={line.euros}
							/>
							<Choice
								aria-label={m.invoice_vat()}
								items={vats.map(([code, label]) => ({ value: code, label }))}
								bind:value={line.vat}
							/>
						</div>
					</div>
				{/each}
				<Button variant="ghost" size="sm" class="self-start" onclick={() => lines.push(newLine())}>
					<PlusIcon data-icon="inline-start" />
					{m.invoice_add_line()}
				</Button>
				{#if kind === 'estimate'}
					<Field.Field>
						<Field.FieldLabel for="estimate-until">{m.estimate_valid_until()}</Field.FieldLabel>
						<DatePicker id="estimate-until" bind:value={validUntil} />
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="estimate-notes">{m.estimate_notes()}</Field.FieldLabel>
						<Textarea id="estimate-notes" rows={2} bind:value={notes} />
					</Field.Field>
				{/if}
				{#if error}<ErrorAlert message={error} />{/if}
				<div class="flex gap-2">
					<Button type="submit" disabled={busy || !entity}>
						{kind === 'invoice' ? m.invoice_issue() : editing ? m.save() : m.estimate_create()}
					</Button>
					{#if editing}
						<Button variant="ghost" onclick={reset}>{m.estimate_cancel_edit()}</Button>
					{/if}
				</div>
			</form>
		</div>
	</Card.Content>
</Card.Root>
