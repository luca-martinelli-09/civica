<script lang="ts">
	import { toCents } from '#lib/revenue.js';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { api, errorText, ApiError, type Schemas } from '#lib/api.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import * as Card from '#lib/components/ui/card/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import PayeeCard from '../(app)/persone/[id]/payee-card.svelte';

	/** I miei incarichi: la lettera da leggere e confermare, e il conto per i compensi. */
	let { person }: { person: string } = $props();
	let items = $state<Schemas['Engagement'][]>([]);
	const load = async () => {
		items = await api<Schemas['Engagement'][]>('/portal/engagements');
	};
	let loadError = $state<string | null>(null);
	$effect(() => {
		loadError = null;
		load().catch((e) => {
			// senza il permesso la card non c'è; un altro errore si dice
			if (e instanceof ApiError && e.status === 403) items = [];
			else loadError = errorText(e);
		});
	});
	// rimborso spese e dichiarazione dei compensi presso altri enti (lavoro sportivo)
	let claimOpen = $state(false);
	let claim = $state({ kind: 'documented', description: '', euros: 0, on: '' });
	const submitClaim = () =>
		api(`/persons/${person}/expense-claims`, {
			method: 'POST',
			body: {
				legal_entity_id: items[0].legal_entity_id,
				kind: claim.kind,
				description: claim.description,
				amount_cents: toCents(claim.euros),
				incurred_on: claim.on
			} satisfies Schemas['ClaimInput']
		});
	let declareOpen = $state(false);
	let others = $state(0);
	const declare = () =>
		api(`/persons/${person}/compensation-declaration`, {
			method: 'PUT',
			body: {
				year: new Date().getFullYear(),
				other_entities_cents: toCents(others)
			} satisfies Schemas['DeclarationInput']
		});
	async function acknowledge(id: string) {
		await api(`/portal/engagements/${id}/acknowledgement`, { method: 'POST' });
		await load();
	}
</script>

{#if loadError}<ErrorAlert message={loadError} />{/if}
{#if items.length}
	<section class="flex flex-col gap-3">
		<h2 class="type-section">{m.staff_portal_title()}</h2>
		{#each items as e (e.id)}
			<Card.Root>
				<Card.Header>
					<Card.Title><h3>{e.role_label}</h3></Card.Title>
					<Card.Description>{e.section_name}</Card.Description>
				</Card.Header>
				{#if e.letter_document_id}
					<Card.Content class="flex flex-wrap items-center gap-2 text-sm">
						<Button
							size="sm"
							variant="outline"
							href={`/api/issued-documents/${e.letter_document_id}/pdf`}
							download
						>
							{m.staff_letter_open()}
						</Button>
						{#if e.letter_acknowledged_at}
							<Badge variant="secondary">{m.staff_letter_read()}</Badge>
						{:else}
							<Button size="sm" onclick={() => acknowledge(e.id)}>{m.staff_letter_ack()}</Button>
						{/if}
					</Card.Content>
				{/if}
			</Card.Root>
		{/each}
		<div class="flex flex-wrap gap-2">
			<Button
				variant="outline"
				onclick={() => (
					(claim = { kind: 'documented', description: '', euros: 0, on: '' }),
					(claimOpen = true)
				)}
			>
				{m.staff_claim_new()}
			</Button>
			{#if items.some((e) => e.classification === 'sport_work')}
				<Button variant="ghost" onclick={() => ((others = 0), (declareOpen = true))}
					>{m.staff_declare()}</Button
				>
			{/if}
		</div>
		<PayeeCard {person} />
	</section>
{/if}

<FormDialog
	bind:open={claimOpen}
	title={m.staff_claim_new()}
	description={m.staff_claim_hint()}
	onsubmit={submitClaim}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="cl-desc">{m.events_description()}</Field.FieldLabel>
			<Input id="cl-desc" required bind:value={claim.description} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="cl-kind">{m.economics_kind()}</Field.FieldLabel>
				<Choice
					id="cl-kind"
					items={[
						{ value: 'documented', label: m.staff_documented() },
						{ value: 'self_certified', label: m.staff_self_certified() }
					]}
					bind:value={claim.kind}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="cl-amount">{m.events_amount()} (€)</Field.FieldLabel>
				<Input
					id="cl-amount"
					type="number"
					min="0.01"
					step="0.01"
					required
					bind:value={claim.euros}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="cl-on">{m.economics_date()}</Field.FieldLabel>
				<DatePicker id="cl-on" required bind:value={claim.on} />
			</Field.Field>
		</div>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={declareOpen}
	title={m.staff_declare()}
	description={m.staff_declare_hint()}
	onsubmit={declare}
>
	<Field.Field>
		<Field.FieldLabel for="dc-others">{m.staff_declare_amount()}</Field.FieldLabel>
		<Input id="dc-others" type="number" min="0" step="0.01" bind:value={others} />
	</Field.Field>
</FormDialog>
